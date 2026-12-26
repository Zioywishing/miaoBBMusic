use std::cell::Cell;
use std::rc::Rc;

use skia_safe::{
    self as sk, AlphaType, BlendMode, Color, Color4f, ColorType, Data, FilterMode, Image,
    ImageInfo, MipmapMode, Paint, PaintCap, PaintJoin, PaintStyle, PathBuilder, PathEffect,
    PathFillType, PictureRecorder, Point, RRect, Rect, RuntimeEffect, SamplingOptions, Size,
    Surface, TileMode, Vector, color_filters, image_filters, images, surfaces,
};
use taffy::prelude::*;
use lim_ui_core::*;

fn fixed_box(w: f32, h: f32) -> Style {
    Style {
        size: taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}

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

fn read_all_pixels(surface: &mut Surface) -> Vec<u8> {
    let w = surface.width();
    let h = surface.height();
    let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Premul, None);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    assert!(surface.read_pixels(&info, &mut buf, (w * 4) as usize, (0, 0)));
    buf
}

fn read_pixel(surface: &mut Surface, x: i32, y: i32) -> [u8; 4] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut px = [0u8; 4];
    assert!(surface.read_pixels(&info, &mut px, 4, (x, y)));
    px
}

fn assert_surfaces_identical(a: &mut Surface, b: &mut Surface, label: &str) {
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    let pa = read_all_pixels(a);
    let pb = read_all_pixels(b);
    if pa != pb {
        let w = a.width() as usize;
        for idx in (0..pa.len()).step_by(4) {
            if pa[idx..idx + 4] != pb[idx..idx + 4] {
                let px_i = idx / 4;
                let x = px_i % w;
                let y = px_i / w;
                panic!(
                    "[{label}] pixel mismatch at ({x}, {y}): partial={:?}, full={:?}",
                    &pa[idx..idx + 4],
                    &pb[idx..idx + 4]
                );
            }
        }
    }
}

fn make_solid_image(w: u32, h: u32, rgba: [u8; 4]) -> Image {
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        bytes.extend_from_slice(&rgba);
    }
    let info = ImageInfo::new(
        (w as i32, h as i32),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    );
    images::raster_from_data(&info, Data::new_copy(&bytes), (w * 4) as usize)
        .expect("raster_from_data")
}

fn full_repaint_clean(engine: &mut UiEngine, vp: ViewportId, w: i32, h: i32) -> Surface {
    let mut clean = new_surface(w, h);
    let frame = engine.prepare_frame(vp).expect("prepare clean");
    frame
        .replay_frame(
            clean.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
            },
        )
        .expect("replay clean");
    frame.abort_frame();
    clean
}

// ============================================================================
// Oracle 1: Native Taffy 0.16 Layout Diff (Scheme A — Zero GuardedStyle!)
// ============================================================================

#[test]
fn test_oracle_taffy_native_layout_diff() {
    let vp = ViewportId(1);
    let vp_size = Size::new(400.0, 300.0);

    let root_style = Style {
        display: Display::Flex,
        flex_direction: FlexDirection::Column,
        margin: taffy::Rect {
            left: length(30.0),
            top: length(20.0),
            right: zero(),
            bottom: zero(),
        },
        padding: taffy::Rect {
            left: length(15.0),
            top: length(10.0),
            right: zero(),
            bottom: zero(),
        },
        size: taffy::Size {
            width: length(320.0),
            height: length(240.0),
        },
        ..Default::default()
    };

    // Static middle container MUST NOT hijack Absolute children in Scheme A!
    let static_mid_style = Style {
        position: Position::Static,
        margin: taffy::Rect {
            left: length(40.0),
            top: length(25.0),
            right: zero(),
            bottom: zero(),
        },
        size: taffy::Size {
            width: length(180.0),
            height: length(100.0),
        },
        ..Default::default()
    };
    let abs_in_static_style = Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(5.0),
            top: length(7.0),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(30.0),
            height: length(20.0),
        },
        ..Default::default()
    };
    let fixed_deep_style = Style {
        position: Position::Fixed,
        inset: taffy::Rect {
            left: length(12.0),
            top: length(18.0),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(40.0),
            height: length(24.0),
        },
        ..Default::default()
    };

    // Grid container with explicit tracks & grid-area-positioned Absolute child!
    let grid_style = Style {
        display: Display::Grid,
        position: Position::Relative,
        grid_template_columns: vec![length(60.0), length(100.0)],
        grid_template_rows: vec![length(40.0), length(50.0)],
        size: taffy::Size {
            width: length(160.0),
            height: length(90.0),
        },
        ..Default::default()
    };
    let grid_oof_style = Style {
        position: Position::Absolute,
        grid_column: Line {
            start: line(2),
            end: line(3),
        },
        grid_row: Line {
            start: line(2),
            end: line(3),
        },
        inset: taffy::Rect {
            left: length(4.0),
            top: length(6.0),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(20.0),
            height: length(20.0),
        },
        ..Default::default()
    };

    // Build identical tree in UiEngine
    let mut engine = UiEngine::new();
    let root = engine
        .create_viewport(vp, vp_size, 1.0, root_style.clone())
        .unwrap();
    let static_mid = engine
        .create_node(vp, static_mid_style.clone(), VisualSpec::default())
        .unwrap();
    let abs_in_static = engine
        .create_node(vp, abs_in_static_style.clone(), VisualSpec::default())
        .unwrap();
    let fixed_deep = engine
        .create_node(vp, fixed_deep_style.clone(), VisualSpec::default())
        .unwrap();
    let grid = engine
        .create_node(vp, grid_style.clone(), VisualSpec::default())
        .unwrap();
    let grid_oof = engine
        .create_node(vp, grid_oof_style.clone(), VisualSpec::default())
        .unwrap();

    engine.append_child(static_mid, abs_in_static).unwrap();
    engine.append_child(static_mid, fixed_deep).unwrap();
    engine.append_child(grid, grid_oof).unwrap();
    engine.append_child(root, static_mid).unwrap();
    engine.append_child(root, grid).unwrap();

    // Build identical tree in raw taffy::TaffyTree (rounding disabled to match default unrounded f32)
    let mut taffy_tree: taffy::TaffyTree<()> = taffy::TaffyTree::new();
    taffy_tree.disable_rounding();
    let t_abs = taffy_tree.new_leaf(abs_in_static_style).unwrap();
    let t_fix = taffy_tree.new_leaf(fixed_deep_style).unwrap();
    let t_mid = taffy_tree
        .new_with_children(static_mid_style, &[t_abs, t_fix])
        .unwrap();
    let t_goof = taffy_tree.new_leaf(grid_oof_style).unwrap();
    let t_grid = taffy_tree
        .new_with_children(grid_style, &[t_goof])
        .unwrap();
    let t_root = taffy_tree
        .new_with_children(root_style, &[t_mid, t_grid])
        .unwrap();
    taffy_tree
        .compute_layout(
            t_root,
            taffy::Size {
                width: AvailableSpace::Definite(vp_size.width),
                height: AvailableSpace::Definite(vp_size.height),
            },
        )
        .unwrap();

    // Synchronize layout & spatial state first, then verify layout vs raw TaffyTree!
    {
        let _ = engine.spatial_snapshot(vp).unwrap();
    }
    let pairs = [
        ("root", root, t_root),
        ("static_mid", static_mid, t_mid),
        ("abs_in_static", abs_in_static, t_abs),
        ("fixed_deep", fixed_deep, t_fix),
        ("grid", grid, t_grid),
        ("grid_oof", grid_oof, t_goof),
    ];
    for (name, eng_id, taffy_id) in pairs {
        let el = engine.layout(eng_id).unwrap();
        let tl = taffy_tree.layout(taffy_id).unwrap();
        assert!(
            (el.location.x - tl.location.x).abs() < 1e-4
                && (el.location.y - tl.location.y).abs() < 1e-4
                && (el.size.width - tl.size.width).abs() < 1e-4
                && (el.size.height - tl.size.height).abs() < 1e-4,
            "layout mismatch on {name}: engine={el:?}, taffy={tl:?}"
        );
    }

    // 3. `grid_oof` used Grid detailed track info: column 2 starts at x=60, row 2 starts at y=40 (+ inset 4, 6)!
    let grid_oof_layout = engine.layout(grid_oof).unwrap();
    assert!((grid_oof_layout.location.x - 64.0).abs() < 1e-4);
    assert!((grid_oof_layout.location.y - 46.0).abs() < 1e-4);

    // Verify Scheme A world coordinates:
    let snap = engine.spatial_snapshot(vp).unwrap();
    // 1. `fixed_deep` is positioned at exact viewport (12, 18) with NO double-offset despite root margin (30, 20)!
    assert_eq!(
        snap.map_point(Some(fixed_deep), None, Point::new(0.0, 0.0))
            .unwrap(),
        Point::new(12.0, 18.0)
    );
    // 2. `abs_in_static` bypassed Static `static_mid` and resolved against ICB at (5, 7)!
    assert_eq!(
        snap.map_point(Some(abs_in_static), None, Point::new(0.0, 0.0))
            .unwrap(),
        Point::new(5.0, 7.0)
    );

    // 4. Verify `Fixed` visually escapes clipped ancestor `static_mid`!
    engine
        .set_visual(
            static_mid,
            VisualSpec {
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let snap2 = engine.spatial_snapshot(vp).unwrap();
    assert_eq!(snap2.visual_parent(fixed_deep).unwrap(), None);
    assert_eq!(
        snap2.hit_test_top(Point::new(20.0, 25.0)).map(|h| h.node),
        Some(fixed_deep)
    );
}

// ============================================================================
// Native Taffy `calc()` Resolver + Explicit Missing Resolver Error + Parent Resize Bounds
// ============================================================================

#[test]
fn test_native_calc_resolver_and_indirect_child_resize_bounds() {
    struct HalfPlus20;
    impl CalcResolver for HalfPlus20 {
        fn resolve(&self, _handle: taffy::CalcHandle, basis: f32) -> f32 {
            basis * 0.5 + 20.0
        }
    }

    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(
            vp,
            Size::new(200.0, 100.0),
            1.0,
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                size: taffy::Size {
                    width: length(200.0),
                    height: length(100.0),
                },
                ..Default::default()
            },
        )
        .unwrap();

    let marker = 1usize;
    let calc_dim = Dimension::calc(taffy::CalcHandle::from_ptr(
        &marker as *const usize as *const (),
    ));
    let calc_node = engine
        .create_node(
            vp,
            Style {
                size: taffy::Size {
                    width: calc_dim,
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, calc_node).unwrap();

    // Without CalcResolver -> MUST explicitly fail with `MissingCalcResolver` (never silently 0!)
    assert_eq!(
        engine.prepare_frame(vp).err(),
        Some(EngineError::MissingCalcResolver)
    );

    // Install CalcResolver -> 200 * 0.5 + 20 = 120px!
    engine.set_calc_resolver(Some(Box::new(HalfPlus20)));
    let frame = engine.prepare_frame(vp).unwrap();
    frame.commit_frame();
    assert!((engine.layout(calc_node).unwrap().size.width - 120.0).abs() < 1e-4);

    // Verify B09 fix: resize parent `container` (100 -> 200) -> 100%-width child updates BOTH
    // `taffy::Layout`, `ComputedBounds`, AND `SelfSize` reactive binding!
    let container = engine
        .create_node(vp, fixed_box(100.0, 50.0), VisualSpec::default())
        .unwrap();
    let observed_w = Rc::new(Cell::new(0.0f32));
    let obs_clone = Rc::clone(&observed_w);
    let pct_child = engine
        .create_node(
            vp,
            Style {
                size: taffy::Size {
                    width: percent(1.0),
                    height: length(50.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::SelfSize], move |ctx| {
                        obs_clone.set(ctx.self_size().width);
                        Ok(solid_paint(0.0, 1.0, 0.0, 1.0))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(container, pct_child).unwrap();
    engine.append_child(root, container).unwrap();

    let mut surface = new_surface(200, 100);
    let f1 = engine.prepare_frame(vp).unwrap();
    f1.replay_frame(
        surface.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
        },
    )
    .unwrap();
    f1.commit_frame();
    assert!((observed_w.get() - 100.0).abs() < 1e-4);

    // Grow parent ONLY (`pct_child` style untouched!)
    engine.set_style(container, fixed_box(200.0, 50.0)).unwrap();
    let f2 = engine.prepare_frame(vp).unwrap();
    assert!((observed_w.get() - 200.0).abs() < 1e-4);
    // `calc_node` is 40px tall at y=0..40, so `container`/`pct_child` sits at y=40..90!
    assert_eq!(
        f2.spatial().hit_test_top(Point::new(180.0, 65.0)).map(|h| h.node),
        Some(pct_child)
    );
    f2.commit_frame();
}

// ============================================================================
// Structural, Lifecycle, Typed Slot & Cycle Invariant Guards
// ============================================================================

#[test]
fn test_structural_lifecycle_slot_and_cycle_invariants() {
    let mut engine = UiEngine::new();
    let vp1 = ViewportId(1);
    let vp2 = ViewportId(2);
    let root1 = engine
        .create_viewport(vp1, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    let root2 = engine
        .create_viewport(vp2, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();

    // Duplicate viewport rejected
    assert_eq!(
        engine.create_viewport(vp1, Size::new(100.0, 100.0), 1.0, Style::default()),
        Err(EngineError::ViewportAlreadyExists(vp1))
    );
    // Cannot remove active viewport root
    assert_eq!(
        engine.remove_node(root1),
        Err(EngineError::CannotRemoveViewportRoot {
            viewport: vp1,
            root: root1
        })
    );
    // Cannot steal another viewport's root
    assert_eq!(
        engine.set_viewport_root(vp1, root2),
        Err(EngineError::CannotStealViewportRoot {
            from: vp2,
            to: vp1,
            node: root2
        })
    );

    // Structural cycle rejected immediately (B01 fix — no infinite loop!)
    let a = engine
        .create_node(vp1, fixed_box(50.0, 50.0), VisualSpec::default())
        .unwrap();
    let b = engine
        .create_node(vp1, fixed_box(50.0, 50.0), VisualSpec::default())
        .unwrap();
    let c = engine
        .create_node(vp1, fixed_box(50.0, 50.0), VisualSpec::default())
        .unwrap();
    engine.append_child(root1, a).unwrap();
    engine.append_child(a, b).unwrap();
    engine.append_child(b, c).unwrap();
    assert_eq!(
        engine.append_child(c, a),
        Err(EngineError::StructuralCycle {
            parent: c,
            child: a
        })
    );

    // Out-of-bounds index rejected (G10 fix — no silent clamp!)
    assert_eq!(
        engine.insert_child(root1, 5, c),
        Err(EngineError::IndexOutOfBounds {
            parent: root1,
            index: 5,
            len: 1
        })
    );

    // Cross-viewport parenting rejected (B03 fix)
    let foreign_node = engine
        .create_node(vp2, fixed_box(10.0, 10.0), VisualSpec::default())
        .unwrap();
    assert!(matches!(
        engine.append_child(root1, foreign_node),
        Err(EngineError::CrossViewportParenting { .. })
    ));
    // Explicit cross-viewport migration succeeds cleanly
    engine.move_subtree_to_viewport(foreign_node, vp1).unwrap();
    engine.append_child(root1, foreign_node).unwrap();
    assert_eq!(engine.node_viewport(foreign_node).unwrap(), vp1);

    // Typed Slot<T>: foreign engine rejection, SlotInUse, undeclared dependency rejection
    let mut other_engine = UiEngine::new();
    let foreign_slot = other_engine.create_slot(1.0f32);
    assert_eq!(
        engine.get_slot(foreign_slot),
        Err(EngineError::ForeignSlot)
    );

    let local_slot = engine.create_slot(0.5f32);
    let undeclared_slot = engine.create_slot(0.25f32);
    engine
        .set_visual(
            c,
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Slot(local_slot))),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(engine.destroy_slot(local_slot), Err(EngineError::SlotInUse));

    // Undeclared slot read inside Reactive fails explicitly
    engine
        .set_visual(
            b,
            VisualSpec {
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(local_slot)], move |ctx| {
                        let _ = ctx.read(undeclared_slot)?;
                        Ok(solid_paint(1.0, 0.0, 0.0, 1.0))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    assert!(matches!(
        engine.prepare_frame(vp1),
        Err(EngineError::ResolveFailed(_))
    ));
    engine.set_visual(b, VisualSpec::default()).unwrap();

    // Visual portal cycle rejected (B25 fix)
    engine
        .set_visual(
            a,
            VisualSpec {
                portal: Some(Portal {
                    target: b,
                    anchor: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();
    engine
        .set_visual(
            b,
            VisualSpec {
                portal: Some(Portal {
                    target: a,
                    anchor: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(matches!(
        engine.prepare_frame(vp1),
        Err(EngineError::VisualCycle { .. })
    ));

    // Portal anchor coordinate cycle rejected (B24 fix)
    engine
        .set_visual(
            a,
            VisualSpec {
                portal: Some(Portal {
                    target: root1,
                    anchor: Some(b),
                }),
                ..Default::default()
            },
        )
        .unwrap();
    engine
        .set_visual(
            b,
            VisualSpec {
                portal: Some(Portal {
                    target: root1,
                    anchor: Some(a),
                }),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(matches!(
        engine.prepare_frame(vp1),
        Err(EngineError::CoordinateDependencyCycle { .. })
    ));

    // Destroy viewport cleanly removes root & all descendants
    let removed = engine.destroy_viewport(vp2).unwrap();
    assert_eq!(removed, vec![root2]);
    assert!(!engine.contains_node(root2));
    assert_eq!(
        engine.spatial_snapshot(vp2).err(),
        Some(EngineError::InvalidViewport(vp2))
    );
}

// ============================================================================
// Oracle 2: Continuous Multi-Frame Partial vs Full Repaint Pixel Diff
//           (Covers ghost-free motion, alpha=0, ancestor Blur SaveLayer, scaled asymmetric
//            Backdrop, multi-hop Portal anchor scroll, Abort + buffer_age=2 swapchain!)
// ============================================================================

#[test]
fn test_oracle_partial_vs_full_repaint_pixel_diff() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let logical_w = 240.0f32;
    let logical_h = 200.0f32;
    let dpr = 1.5f32; // Non-integer DPR!
    let phys_w = (logical_w * dpr).ceil() as i32; // 360
    let phys_h = (logical_h * dpr).ceil() as i32; // 300

    let root = engine
        .create_viewport(
            vp,
            Size::new(logical_w, logical_h),
            dpr,
            Style {
                position: Position::Relative,
                size: taffy::Size {
                    width: length(logical_w),
                    height: length(logical_h),
                },
                ..Default::default()
            },
        )
        .unwrap();

    // 1. Movable solid red square (tests ghost-free old-pixel restoration!)
    let mover_xform = engine.create_slot(sk::Matrix::new_identity());
    let mover = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(10.0),
                    top: length(10.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(30.0),
                    height: length(30.0),
                },
                ..Default::default()
            },
            VisualSpec {
                transform: Prop::Slot(mover_xform),
                underlay: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    // 2. Semi-transparent dynamic alpha node (tests alpha accumulation & alpha=0 skip + restore!)
    let fade_alpha = engine.create_slot(1.0f32);
    let fader = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(10.0),
                    top: length(55.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(30.0),
                    height: length(30.0),
                },
                ..Default::default()
            },
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Slot(fade_alpha))),
                underlay: vec![solid_shape(0.0, 0.8, 0.2, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    // 3. Ancestor SaveLayer with Gaussian Blur + dynamic-color child (B17 fix!)
    let blur_child_color = engine.create_slot([1.0f32, 0.0, 0.0, 1.0]);
    let mut blur_layer_paint = Paint::default();
    blur_layer_paint.set_image_filter(image_filters::blur((6.0, 6.0), None, None, None));
    let blur_parent = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(140.0),
                    top: length(15.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(60.0),
                    height: length(60.0),
                },
                ..Default::default()
            },
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(blur_layer_paint)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let blur_child = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(20.0),
                    top: length(20.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(20.0),
                    height: length(20.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(blur_child_color)], move |ctx| {
                        let c = *ctx.read(blur_child_color)?;
                        Ok(solid_paint(c[0], c[1], c[2], c[3]))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(blur_parent, blur_child).unwrap();

    // 4. Multi-hop Portal Anchor chain inside Scroller (B27 + old-pixel restoration fix!)
    let scroll_slot = engine.create_slot([0.0f32, 0.0]);
    let scroller = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(10.0),
                    top: length(100.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(60.0),
                    height: length(80.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: ClipScope::Children,
                scroll: Some(scroll_slot),
                underlay: vec![solid_shape(0.15, 0.15, 0.2, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let anchor_btn = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(5.0),
                    top: length(40.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(30.0),
                    height: length(20.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(0.4, 0.4, 0.9, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let portal1 = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(35.0),
                    top: length(0.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(25.0),
                    height: length(20.0),
                },
                ..Default::default()
            },
            VisualSpec {
                portal: Some(Portal {
                    target: root,
                    anchor: Some(anchor_btn),
                }),
                underlay: vec![solid_shape(1.0, 0.5, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let portal2 = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(30.0),
                    top: length(0.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(20.0),
                    height: length(20.0),
                },
                ..Default::default()
            },
            VisualSpec {
                portal: Some(Portal {
                    target: root,
                    anchor: Some(portal1), // 2-hop anchor chain!
                }),
                underlay: vec![solid_shape(0.9, 0.2, 0.9, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(anchor_btn, portal1).unwrap();
    engine.append_child(portal1, portal2).unwrap();
    engine.append_child(scroller, anchor_btn).unwrap();

    // 5. Asymmetric Offset + Blur Backdrop with dynamic background dot nearby (B18, B19, B20 fix!)
    let dot_color = engine.create_slot([1.0f32, 1.0, 0.0, 1.0]);
    let bg_strip = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(110.0),
                    top: length(110.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(120.0),
                    height: length(70.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(0.2, 0.2, 0.7, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let dot = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(122.0),
                    top: length(130.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(10.0),
                    height: length(14.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(dot_color)], move |ctx| {
                        let c = *ctx.read(dot_color)?;
                        Ok(solid_paint(c[0], c[1], c[2], c[3]))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    // Asymmetric backdrop: shifts source +12px right then blurs sigma=3!
    // Output at [140..210] samples input from [119..198], hitting `dot` at [122..132]!
    let offset_blur = image_filters::compose(
        image_filters::blur((3.0, 3.0), TileMode::Clamp, None, None).unwrap(),
        image_filters::offset((12.0, 0.0), None, None).unwrap(),
    )
    .unwrap();
    let glass = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(140.0),
                    top: length(120.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(70.0),
                    height: length(50.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![
                    DrawOp::Backdrop {
                        filter: Reactive::Static(offset_blur),
                        tile_mode: TileMode::Clamp,
                        bounds: BoundsPolicy::Auto,
                    },
                    solid_shape(1.0, 1.0, 1.0, 0.15),
                ],
                ..Default::default()
            },
        )
        .unwrap();
    // Unrelated foreground node overlapping the glass's left sample margin (B20 foreground-leak trap!)
    let fg_bar = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(134.0),
                    top: length(125.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(4.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(0.0, 1.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    engine.append_child(root, mover).unwrap();
    engine.append_child(root, fader).unwrap();
    engine.append_child(root, blur_parent).unwrap();
    engine.append_child(root, scroller).unwrap();
    engine.append_child(root, bg_strip).unwrap();
    engine.append_child(root, dot).unwrap();
    engine.append_child(root, glass).unwrap();
    engine.append_child(root, fg_bar).unwrap();

    // Retained double-buffered swapchain simulation (`buf0`, `buf1`) + damage history!
    let mut retained = new_surface(phys_w, phys_h);
    let mut backbuf1 = new_surface(phys_w, phys_h);

    let step_and_assert =
        |engine: &mut UiEngine, retained: &mut Surface, label: &str| -> Option<sk::IRect> {
            let frame = engine.prepare_frame(vp).unwrap();
            let dmg = frame.logical_damage();
            let dev_dmg = dmg.to_device_irect(frame.viewport_size(), frame.dpr());
            if let Some(ir) = dev_dmg {
                frame
                    .replay_frame(
                        retained.canvas(),
                        ReplayRequest {
                            repaint: RepaintRegion::Rect(ir),
                            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
                        },
                    )
                    .unwrap();
            }
            frame.commit_frame();

            let mut expected = full_repaint_clean(engine, vp, phys_w, phys_h);
            assert_surfaces_identical(retained, &mut expected, label);
            dev_dmg
        };

    // Frame 1: Initial full paint (also paint backbuf1 cleanly)
    let _ = step_and_assert(&mut engine, &mut retained, "frame1_init");
    {
        let f = engine.prepare_frame(vp).unwrap();
        assert_eq!(f.logical_damage(), Damage::Empty);
        // Host can STILL force full replay to a fresh backbuffer even when logical_damage == Empty!
        f.replay_frame(
            backbuf1.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
            },
        )
        .unwrap();
        f.commit_frame();
    }

    // Frame 2: Move `mover` right by +50px -> ZERO ghost trail at old position, zero layout/compile!
    engine
        .set_slot(mover_xform, sk::Matrix::translate((50.0, 0.0)))
        .unwrap();
    let d2 = step_and_assert(&mut engine, &mut retained, "frame2_move_ghost_free");
    assert!(d2.is_some());

    // Frame 3: Fade `fader` to 0.4, then 0.0 (alpha=0 skip!), then 0.7 -> ZERO accumulation/ghosts!
    engine.set_slot(fade_alpha, 0.4).unwrap();
    let d3 = step_and_assert(&mut engine, &mut retained, "frame3a_fade_0.4");
    engine.set_slot(fade_alpha, 0.0).unwrap();
    let d4 = step_and_assert(&mut engine, &mut retained, "frame3b_fade_0.0");
    engine.set_slot(fade_alpha, 0.7).unwrap();
    let d5 = step_and_assert(&mut engine, &mut retained, "frame3c_fade_0.7");

    // Frame 4: Change child color inside ancestor Gaussian Blur `SaveLayer`!
    engine
        .set_slot(blur_child_color, [0.0, 1.0, 0.0, 1.0])
        .unwrap();
    let d6 = step_and_assert(&mut engine, &mut retained, "frame4_ancestor_blur_child");

    // Frame 5: Scroll `scroller` -> BOTH `portal1` AND 2-hop `portal2` move cleanly with ZERO ghosts!
    engine.set_slot(scroll_slot, [0.0, 25.0]).unwrap();
    let d7 = step_and_assert(&mut engine, &mut retained, "frame5_two_hop_portal_scroll");

    // Frame 6: Mutate `dot` next to asymmetric Offset+Blur `Backdrop` with foreground bar in margin!
    engine.set_slot(dot_color, [1.0, 0.0, 0.2, 1.0]).unwrap();
    let d8 = step_and_assert(&mut engine, &mut retained, "frame6_asymmetric_backdrop_seam");

    // Frame 7: Prepare -> ABORT -> second mutation -> Prepare -> Commit!
    // Uncommitted change from aborted frame MUST survive into next Prepare!
    engine
        .set_slot(mover_xform, sk::Matrix::translate((50.0, 30.0)))
        .unwrap();
    {
        let aborted = engine.prepare_frame(vp).unwrap();
        assert!(aborted.logical_damage() != Damage::Empty);
        aborted.abort_frame();
    }
    engine
        .set_slot(blur_child_color, [0.0, 0.4, 1.0, 1.0])
        .unwrap();
    let d9 = step_and_assert(&mut engine, &mut retained, "frame7_abort_accumulated_damage");

    // Multi-buffer swapchain catch-up: `backbuf1` missed frames 2..=7; union all historical damages
    // and replay ONCE onto `backbuf1` -> MUST match clean full repaint bit-for-bit!
    let mut union_dmg: Option<sk::IRect> = None;
    for d in [d2, d3, d4, d5, d6, d7, d8, d9].into_iter().flatten() {
        union_dmg = Some(match union_dmg {
            None => d,
            Some(prev) => sk::IRect::join(&prev, &d),
        });
    }
    {
        let f = engine.prepare_frame(vp).unwrap();
        f.replay_frame(
            backbuf1.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Rect(union_dmg.unwrap()),
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
            },
        )
        .unwrap();
        f.commit_frame();
    }
    let mut clean_final = full_repaint_clean(&mut engine, vp, phys_w, phys_h);
    assert_surfaces_identical(&mut backbuf1, &mut clean_final, "backbuf1_buffer_age_catchup");

    // Confirm ZERO extra layout passes or plan compiles across ALL 7 dynamic Slot frames!
    let stats = engine.viewport_stats(vp).unwrap();
    assert_eq!(stats.total_layout_passes, 1);
    assert_eq!(stats.total_plan_compiles, 1);
}

// ============================================================================
// Oracle 3: Optimized vs Unoptimized Plan Pixel Diff
//           (Verifies opacity peephole including StrokeAndFill, alpha=0 skip safety vs Clear/Src,
//            recursive clip downgrade safety for grandson dynamic escape, unclipped SaveLayer &
//            unclipped Picture, and offscreen blur halo NOT culled!)
// ============================================================================

#[test]
fn test_oracle_optimized_vs_unoptimized_pixel_diff() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(vp, Size::new(220.0, 160.0), 1.0, fixed_box(220.0, 160.0))
        .unwrap();

    // Background checkerboard-ish base
    let bg = engine
        .create_node(
            vp,
            fixed_box(220.0, 160.0),
            VisualSpec {
                underlay: vec![solid_shape(0.1, 0.1, 0.15, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, bg).unwrap();

    // 1. Single-op StrokeAndFill with alpha-only SaveLayer (verifies Astra's Skia StrokeAndFill proof!)
    let mut saf_paint = solid_paint(1.0, 0.3, 0.1, 1.0);
    saf_paint.set_style(PaintStyle::StrokeAndFill);
    saf_paint.set_stroke_width(8.0);
    let saf_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(15.0),
                    top: length(15.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Static(0.5))),
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::Static(saf_paint),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();

    // 2. Static alpha == 0.0 alpha-only subtree (SHOULD skip!)
    let zero_alpha_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(70.0),
                    top: length(15.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(30.0),
                    height: length(30.0),
                },
                ..Default::default()
            },
            VisualSpec {
                layer: Some(SaveLayerSpec::alpha_only(Prop::Static(0.0))),
                underlay: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    // 3. Static alpha == 0.0 with `BlendMode::Src` (MUST NOT skip — clears destination!)
    let mut src_zero_paint = Paint::default();
    src_zero_paint.set_blend_mode(BlendMode::Src);
    let src_zero_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(110.0),
                    top: length(15.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(25.0),
                    height: length(25.0),
                },
                ..Default::default()
            },
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    opacity: Prop::Static(0.0),
                    paint: Some(Reactive::Static(src_zero_paint)),
                    ..Default::default()
                }),
                underlay: vec![solid_shape(1.0, 1.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    // 4. Static contained child under ClipScope::Children -> clip OMITTED!
    let clip_ok_parent = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(10.0),
                    top: length(75.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(50.0),
                    height: length(50.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let clip_ok_child = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(10.0),
                    top: length(10.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(20.0),
                    height: length(20.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(0.0, 1.0, 0.5, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(clip_ok_parent, clip_ok_child).unwrap();

    // 5. Grandson with unbounded dynamic transform under ClipScope::Children -> MUST NOT omit clip (B13 fix!)
    let grandson_xform = engine.create_slot(sk::Matrix::new_identity());
    let clip_dyn_parent = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(75.0),
                    top: length(75.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let clip_dyn_mid = engine
        .create_node(vp, fixed_box(30.0, 30.0), VisualSpec::default())
        .unwrap();
    let clip_dyn_grandson = engine
        .create_node(
            vp,
            fixed_box(20.0, 20.0),
            VisualSpec {
                transform: Prop::Slot(grandson_xform),
                underlay: vec![solid_shape(1.0, 1.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(clip_dyn_mid, clip_dyn_grandson).unwrap();
    engine.append_child(clip_dyn_parent, clip_dyn_mid).unwrap();

    // 6. Offscreen child inside Blur SaveLayer (halo MUST enter viewport, NOT culled!) + truly offscreen node (IS culled!)
    let mut blur_p = Paint::default();
    blur_p.set_image_filter(image_filters::blur((10.0, 10.0), None, None, None));
    let offscreen_blur_parent = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(140.0),
                    top: length(155.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(blur_p)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let offscreen_blur_child = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(0.0),
                    top: length(12.0), // world y = 167..197 (strictly below 160px viewport!)
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(30.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    engine
        .append_child(offscreen_blur_parent, offscreen_blur_child)
        .unwrap();

    let far_offscreen = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(500.0),
                    top: length(500.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(20.0),
                    height: length(20.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![solid_shape(1.0, 1.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    // 7. Unclipped DrawOp::Picture drawing outside a tight cull_rect (verifies NO forced clip babysit!)
    let pic = {
        let mut rec = PictureRecorder::new();
        let c = rec.begin_recording(Rect::from_wh(10.0, 10.0), false);
        c.draw_rect(Rect::from_xywh(0.0, 0.0, 24.0, 18.0), &solid_paint(0.5, 0.8, 1.0, 1.0));
        rec.finish_recording_as_picture(None).unwrap()
    };
    let pic_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(150.0),
                    top: length(75.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(10.0),
                    height: length(10.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![DrawOp::Picture {
                    picture: Reactive::Static(pic),
                    matrix: None,
                    paint: None,
                    bounds: BoundsPolicy::Envelope(Rect::from_wh(24.0, 18.0)),
                }],
                ..Default::default()
            },
        )
        .unwrap();

    engine.append_child(root, saf_node).unwrap();
    engine.append_child(root, zero_alpha_node).unwrap();
    engine.append_child(root, src_zero_node).unwrap();
    engine.append_child(root, clip_ok_parent).unwrap();
    engine.append_child(root, clip_dyn_parent).unwrap();
    engine.append_child(root, offscreen_blur_parent).unwrap();
    engine.append_child(root, far_offscreen).unwrap();
    engine.append_child(root, pic_node).unwrap();

    // Shift grandson outside parent AFTER initial compilation to verify B13 clip wasn't omitted!
    let init = engine.prepare_frame(vp).unwrap();
    init.commit_frame();
    engine
        .set_slot(grandson_xform, sk::Matrix::translate((35.0, 0.0)))
        .unwrap();

    // Render WITH ALL optimizations enabled
    engine.set_compiler_options(CompilerOptions::default());
    let mut surf_opt = new_surface(220, 160);
    let f_opt = engine.prepare_frame(vp).unwrap();
    let paint_stats_opt = f_opt
        .replay_frame(
            surf_opt.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
            },
        )
        .unwrap();
    f_opt.commit_frame();
    let compile_stats_opt = engine.viewport_stats(vp).unwrap().compile_stats;

    assert!(compile_stats_opt.folded_save_layers >= 1, "StrokeAndFill alpha should fold");
    assert!(compile_stats_opt.static_zero_alpha_skips >= 1, "static alpha=0 should skip");
    assert!(compile_stats_opt.omitted_clips >= 1, "static contained clip should omit");
    assert!(paint_stats_opt.culled_subtrees >= 1, "far_offscreen should cull");

    // Verify offscreen blur child halo bled upward into visible row y=156!
    let halo_px = read_pixel(&mut surf_opt, 160, 156);
    assert!(halo_px[0] > 40, "offscreen blur halo must bleed into viewport: {halo_px:?}");
    // Verify unclipped Picture painted beyond its 10x10 cull_rect at (170, 88)!
    assert_eq!(read_pixel(&mut surf_opt, 170, 88), [128, 204, 255, 255]);
    // Verify `BlendMode::Src` alpha=0 actually cleared destination to transparent!
    assert_eq!(read_pixel(&mut surf_opt, 120, 25), [0, 0, 0, 0]);
    // Verify grandson outside clip_dyn_parent [75..115] at x=120 was clipped!
    assert_ne!(read_pixel(&mut surf_opt, 120, 85), [255, 255, 0, 255]);

    // Render WITH ALL optimizations DISABLED and assert 100% pixel-for-pixel equivalence!
    engine.set_compiler_options(CompilerOptions {
        enable_opacity_peephole: false,
        enable_zero_alpha_skip: false,
        enable_clip_downgrade: false,
        enable_viewport_culling: false,
    });
    let mut surf_unopt = new_surface(220, 160);
    let f_unopt = engine.prepare_frame(vp).unwrap();
    f_unopt
        .replay_frame(
            surf_unopt.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
            },
        )
        .unwrap();
    f_unopt.commit_frame();

    assert_surfaces_identical(&mut surf_opt, &mut surf_unopt, "optimized_vs_unoptimized");
}

// ============================================================================
// Oracle 4: GroupGuard vs Brute-Force Spatial Hit Diff
//           (Asymmetric Skia RRect B28, Elliptical RRect, Inverse-fill Path, Portal z_index B23,
//            Dynamic Grandson Escape, Unclipped Scroll, 2000-row GroupGuard O(1) Skip!)
// ============================================================================

#[test]
fn test_oracle_group_guard_vs_brute_force_hit_diff() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(vp, Size::new(300.0, 200.0), 1.0, fixed_box(300.0, 200.0))
        .unwrap();

    // 1. Asymmetric Skia RRect (100x100 with ONLY top-left radius = 80, others 0 -> B28!)
    let asym_rr = RRect::new_rect_radii(
        Rect::from_wh(100.0, 100.0),
        &[
            Vector::new(80.0, 80.0),
            Vector::new(0.0, 0.0),
            Vector::new(0.0, 0.0),
            Vector::new(0.0, 0.0),
        ],
    );
    let asym_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(0.0),
                    top: length(0.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(100.0),
                    height: length(100.0),
                },
                ..Default::default()
            },
            VisualSpec {
                shape: Reactive::Static(NodeShape::RRect(asym_rr)),
                ..Default::default()
            },
        )
        .unwrap();

    // 2. Elliptical RRect (rx=40, ry=15)
    let ellip_rr = RRect::new_rect_radii(
        Rect::from_wh(80.0, 60.0),
        &[Vector::new(40.0, 15.0); 4],
    );
    let ellip_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(110.0),
                    top: length(10.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(80.0),
                    height: length(60.0),
                },
                ..Default::default()
            },
            VisualSpec {
                shape: Reactive::Static(NodeShape::RRect(ellip_rr)),
                ..Default::default()
            },
        )
        .unwrap();

    // 3. Inverse-fill Path (hits OUTSIDE hole [15..45, 15..45]!)
    let inv_path = {
        let mut pb = PathBuilder::new_with_fill_type(PathFillType::InverseWinding);
        pb.add_rect(Rect::from_ltrb(15.0, 15.0, 45.0, 45.0), None, 0);
        pb.detach()
    };
    let inv_clip_parent = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(200.0),
                    top: length(10.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(60.0),
                    height: length(60.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: ClipScope::Children,
                hit: HitMode::PassThroughSelf,
                shape: Reactive::Static(NodeShape::Path(inv_path)),
                ..Default::default()
            },
        )
        .unwrap();
    let inv_child = engine
        .create_node(vp, fixed_box(60.0, 60.0), VisualSpec::default())
        .unwrap();
    engine.append_child(inv_clip_parent, inv_child).unwrap();

    // 4. Portal z_index competition (B23 fix!):
    //    `normal_high` (z_index = 10) MUST sit ABOVE `portal_low` (z_index = -5) under `z_host`!
    let z_host = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(10.0),
                    top: length(110.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(80.0),
                    height: length(70.0),
                },
                ..Default::default()
            },
            VisualSpec {
                hit: HitMode::PassThroughSelf,
                ..Default::default()
            },
        )
        .unwrap();
    let normal_high = engine
        .create_node(
            vp,
            fixed_box(60.0, 50.0),
            VisualSpec {
                z_index: 10,
                ..Default::default()
            },
        )
        .unwrap();
    let portal_low = engine
        .create_node(
            vp,
            fixed_box(60.0, 50.0),
            VisualSpec {
                z_index: -5,
                portal: Some(Portal {
                    target: z_host,
                    anchor: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(z_host, normal_high).unwrap();
    engine.append_child(asym_node, portal_low).unwrap();

    // 5. Unclipped container with dynamic transform grandson escaping right into x=240
    let unclipped_parent = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(110.0),
                    top: length(110.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec::default(),
        )
        .unwrap();
    let esc_slot = engine.create_slot(sk::Matrix::translate((120.0, 0.0)));
    let esc_child = engine
        .create_node(
            vp,
            fixed_box(30.0, 30.0),
            VisualSpec {
                transform: Prop::Slot(esc_slot),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(unclipped_parent, esc_child).unwrap();

    engine.append_child(root, asym_node).unwrap();
    engine.append_child(root, ellip_node).unwrap();
    engine.append_child(root, inv_clip_parent).unwrap();
    engine.append_child(root, z_host).unwrap();
    engine.append_child(root, unclipped_parent).unwrap();

    let snap = engine.spatial_snapshot(vp).unwrap();

    // Verify B28 directly: (16, 16) is OUTSIDE radius-80 top-left arc -> must NOT hit `asym_node`!
    assert_eq!(snap.hit_test_top(Point::new(16.0, 16.0)).map(|h| h.node), Some(root));
    assert_eq!(snap.hit_test_top(Point::new(50.0, 50.0)).map(|h| h.node), Some(asym_node));

    // Verify B23 directly: at (30, 130) inside `z_host`, `normal_high` (z=10) beats `portal_low` (z=-5)!
    let z_hits = snap.hit_test(Point::new(30.0, 130.0));
    let pos_high = z_hits.iter().position(|h| h.node == normal_high).unwrap();
    let pos_low = z_hits.iter().position(|h| h.node == portal_low).unwrap();
    assert!(pos_high < pos_low, "z=10 normal child must precede z=-5 portal: {z_hits:?}");

    // Verify inverse-fill Path clip: center hole (230, 40) skips `inv_child`, outer rim (205, 15) hits `inv_child`!
    assert_ne!(snap.hit_test_top(Point::new(230.0, 40.0)).map(|h| h.node), Some(inv_child));
    assert_eq!(snap.hit_test_top(Point::new(205.0, 15.0)).map(|h| h.node), Some(inv_child));

    // Verify escaped dynamic child at (240, 125) IS hit (not skipped by ancestor GroupGuard)!
    assert_eq!(snap.hit_test_top(Point::new(240.0, 125.0)).map(|h| h.node), Some(esc_child));

    // Differential sweep across 30x20 grid: GroupGuard == Brute-Force at EVERY single point!
    for gx in 0..30 {
        for gy in 0..20 {
            let pt = Point::new(gx as f32 * 10.0 + 3.0, gy as f32 * 10.0 + 3.0);
            let (guarded, _) = snap.hit_test_with_stats(pt, false, true);
            let (brute, _) = snap.hit_test_with_stats(pt, false, false);
            assert_eq!(guarded, brute, "GroupGuard diverged from brute-force at {pt:?}");
        }
    }

    // Verify O(1) GroupGuard skip on a 2000-row clipped list when clicking in the margin!
    let mut big = UiEngine::new();
    let bvp = ViewportId(9);
    let broot = big
        .create_viewport(bvp, Size::new(600.0, 400.0), 1.0, fixed_box(600.0, 400.0))
        .unwrap();
    let list = big
        .create_node(
            bvp,
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                size: taffy::Size {
                    width: length(200.0),
                    height: length(300.0),
                },
                ..Default::default()
            },
            VisualSpec {
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    for _ in 0..2000 {
        let row = big
            .create_node(
                bvp,
                Style {
                    size: taffy::Size {
                        width: length(200.0),
                        height: length(30.0),
                    },
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                VisualSpec::default(),
            )
            .unwrap();
        big.append_child(list, row).unwrap();
    }
    big.append_child(broot, list).unwrap();
    let bsnap = big.spatial_snapshot(bvp).unwrap();
    let (hits, stats) = bsnap.hit_test_with_stats(Point::new(500.0, 200.0), false, true);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].node, broot);
    assert_eq!(stats.skipped_groups, 1);
    assert!(stats.visited_ops <= 3, "expected O(1) skip, got {stats:?}");
}

// ============================================================================
// Native Skia Capabilities, Persistent Cache Across Recompile & GPU Context Lost (B43)
// ============================================================================

#[test]
fn test_native_skia_reactive_cache_persistence_and_gpu_context_lost() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(
            vp,
            Size::new(200.0, 100.0),
            1.0,
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                size: taffy::Size {
                    width: length(200.0),
                    height: length(100.0),
                },
                ..Default::default()
            },
        )
        .unwrap();

    // 1. Native SkSL RuntimeEffect + Reactive<Paint> with SelfSize & Slot + persistent cache check!
    let sksl = r#"
        uniform float2 u_size;
        uniform float u_blue;
        half4 main(float2 coord) {
            return half4(clamp(coord.x / u_size.x, 0.0, 1.0), 0.0, u_blue, 1.0);
        }
    "#;
    let effect = RuntimeEffect::make_for_shader(sksl, None).expect("sksl");
    let blue_slot = engine.create_slot(1.0f32);
    let resolve_calls = Rc::new(Cell::new(0usize));
    let calls_clone = Rc::clone(&resolve_calls);

    let shader_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(0.0),
                    top: length(0.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(100.0),
                    height: length(50.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic(
                        [
                            Dependency::from(blue_slot),
                            Dependency::SelfSize,
                            Dependency::GpuGeneration,
                        ],
                        move |ctx| {
                            calls_clone.set(calls_clone.get() + 1);
                            let sz = ctx.self_size();
                            let blue = *ctx.read(blue_slot)?;
                            let _gen = ctx.gpu_generation();
                            let mut builder = sk::runtime_effect::RuntimeShaderBuilder::new(effect.clone());
                            builder
                                .set_uniform_float("u_size", &[sz.width, sz.height])
                                .map_err(|e| ResolveError::message(format!("{e:?}")))?;
                            builder
                                .set_uniform_float("u_blue", &[blue])
                                .map_err(|e| ResolveError::message(format!("{e:?}")))?;
                            let shader = builder
                                .make_shader(&sk::Matrix::new_identity())
                                .ok_or(ResolveError::InvalidSkiaObject("RuntimeShader"))?;
                            let mut p = Paint::default();
                            p.set_shader(shader);
                            Ok(p)
                        },
                    ),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();

    // 2. Native Paint features previously stripped by PaintSpec: PathEffect::dash, Cap::Round, Join::Miter, ColorFilter!
    let mut dashed_paint = solid_paint(0.0, 1.0, 0.0, 1.0);
    dashed_paint.set_style(PaintStyle::Stroke);
    dashed_paint.set_stroke_width(4.0);
    dashed_paint.set_stroke_cap(PaintCap::Round);
    dashed_paint.set_stroke_join(PaintJoin::Miter);
    dashed_paint.set_path_effect(PathEffect::dash(&[6.0, 4.0], 0.0));
    dashed_paint.set_color_filter(color_filters::blend(Color::from_argb(255, 128, 255, 255), BlendMode::Modulate));
    let dashed_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(110.0),
                    top: length(10.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(30.0),
                },
                ..Default::default()
            },
            VisualSpec {
                underlay: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::Static(dashed_paint),
                    bounds: BoundsPolicy::Envelope(Rect::from_ltrb(-10.0, -10.0, 50.0, 40.0)),
                }],
                ..Default::default()
            },
        )
        .unwrap();

    // 3. CPU Raster Image Slot + Native SamplingOptions (Nearest) + GPU context lost preserves CPU image (B43 fix!)
    let img_slot = engine.create_slot(Some(make_solid_image(2, 2, [0, 200, 255, 255])));
    let img_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(0.0),
                    top: length(55.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(40.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
            VisualSpec {
                content: vec![DrawOp::Image {
                    image: ImageSource::Slot(img_slot),
                    src: None,
                    dst: None,
                    sampling: SamplingOptions::new(FilterMode::Nearest, MipmapMode::None),
                    paint: None,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();

    // 4. Dynamic NodeShape RRect updates `spatial_version` (B32 fix!)
    let radius_slot = engine.create_slot(40.0f32);
    let dyn_rrect_node = engine
        .create_node(
            vp,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(110.0),
                    top: length(55.0),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(80.0),
                    height: length(40.0),
                },
                ..Default::default()
            },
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
                underlay: vec![solid_shape(1.0, 0.2, 0.5, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();

    engine.append_child(root, shader_node).unwrap();
    engine.append_child(root, dashed_node).unwrap();
    engine.append_child(root, img_node).unwrap();
    engine.append_child(root, dyn_rrect_node).unwrap();

    let mut surface = new_surface(200, 100);
    let f1 = engine.prepare_frame(vp).unwrap();
    f1.replay_frame(
        surface.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
        },
    )
    .unwrap();
    f1.commit_frame();
    assert_eq!(resolve_calls.get(), 1);
    let px_sh = read_pixel(&mut surface, 50, 25);
    assert!((px_sh[0] as i32 - 128).abs() <= 4 && px_sh[2] >= 250, "px_sh={px_sh:?}");
    assert_eq!(read_pixel(&mut surface, 20, 75), [0, 200, 255, 255]);

    // Trigger UNRELATED RenderPlan recompile (changing `dashed_node.z_index`):
    // `shader_node`'s cached RuntimeShader Paint MUST persist with ZERO re-resolution!
    engine
        .set_visual(
            dashed_node,
            VisualSpec {
                z_index: 5,
                ..Default::default()
            },
        )
        .unwrap();
    let f2 = engine.prepare_frame(vp).unwrap();
    f2.commit_frame();
    assert_eq!(resolve_calls.get(), 1, "cache must survive unrelated RenderPlan recompile");

    // Verify `spatial_version` does NOT bump on pure color/shader slot, DOES bump on dynamic RRect slot (B32)!
    let v_before = engine.spatial_version(vp).unwrap();
    engine.set_slot(blue_slot, 0.0).unwrap();
    assert_eq!(engine.spatial_version(vp).unwrap(), v_before);
    engine.set_slot(radius_slot, 0.0).unwrap();
    assert!(engine.spatial_version(vp).unwrap() > v_before);

    // GPU context lost: CPU raster `img_slot` MUST survive (B43 fix!), while `GpuGeneration` binding
    // rebuilds and `spatial_version` advances (P1-12)!
    let calls_before_gpu = resolve_calls.get();
    let v_before_gpu = engine.spatial_version(vp).unwrap();
    engine.on_gpu_context_lost();
    assert!(engine.spatial_version(vp).unwrap() > v_before_gpu);
    assert!(
        engine.get_slot(img_slot).unwrap().is_some(),
        "CPU raster image must NOT be destroyed by on_gpu_context_lost"
    );
    let f3 = engine.prepare_frame(vp).unwrap();
    f3.replay_frame(
        surface.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 0.0)),
        },
    )
    .unwrap();
    f3.commit_frame();
    assert!(resolve_calls.get() > calls_before_gpu);
    assert_eq!(read_pixel(&mut surface, 20, 75), [0, 200, 255, 255]);
}

// ============================================================================
// Astra Audit Counterexample Regressions (P0-01..P0-07 & P1-01..P1-12)
// ============================================================================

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

fn damage_to_repaint(dmg: Damage, vp_size: Size, dpr: f32) -> RepaintRegion<'static> {
    match dmg {
        Damage::Full => RepaintRegion::Full,
        Damage::Empty => RepaintRegion::Rect(sk::IRect::new_empty()),
        Damage::Rect(_) => match dmg.to_device_irect(vp_size, dpr) {
            Some(r) => RepaintRegion::Rect(r),
            None => RepaintRegion::Rect(sk::IRect::new_empty()),
        },
    }
}

#[test]
fn test_regression_p0_01_02_and_p1_layout_state_invariants() {
    // --- P0-01: `set_visual` strong exception safety on foreign slot preserves SaveLayer & plan ---
    let mut foreign = UiEngine::new();
    let foreign_slot = foreign.create_slot(1.0_f32);

    let mut engine = UiEngine::new();
    let vp = ViewportId(1);
    let root = engine
        .create_viewport(vp, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let layer_node = engine
        .create_node(
            vp,
            fixed_box(50.0, 50.0),
            VisualSpec {
                content: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                layer: Some(SaveLayerSpec {
                    opacity: Prop::Static(0.5),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, layer_node).unwrap();
    let f1 = engine.prepare_frame(vp).unwrap();
    let mut surf = new_surface(100, 100);
    f1.replay_frame(
        surf.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1.commit_frame();

    // Attempt atomic replacement with foreign slot -> fails, old SaveLayer & RenderPlan remain intact!
    let bad_vis = VisualSpec {
        content: vec![DrawOp::Shape {
            geometry: None,
            paint: Reactive::dynamic([Dependency::from(foreign_slot)], move |ctx| {
                let _ = ctx.read(foreign_slot)?;
                Ok(Paint::new(Color4f::new(1.0, 1.0, 1.0, 1.0), None))
            }),
            bounds: BoundsPolicy::Auto,
        }],
        layer: None,
        ..Default::default()
    };
    assert!(matches!(
        engine.set_visual(layer_node, bad_vis),
        Err(EngineError::ForeignSlot)
    ));
    let f2 = engine.prepare_frame(vp).unwrap();
    f2.replay_frame(
        surf.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f2.commit_frame();

    // --- P0-02: Hidden subtree clears `hoisted_children` so `round_pixels` never visits deleted OOF ---
    engine.set_viewport_round_pixels(vp, true).unwrap();
    let h = engine
        .create_node(vp, fixed_box(80.0, 80.0), VisualSpec::default())
        .unwrap();
    let mut c_style = fixed_box(60.0, 60.0);
    c_style.position = Position::Relative;
    let c = engine.create_node(vp, c_style, VisualSpec::default()).unwrap();
    let mut x_style = fixed_box(20.0, 20.0);
    x_style.position = Position::Absolute;
    x_style.inset.left = LengthPercentageAuto::length(5.0);
    let x = engine.create_node(vp, x_style, VisualSpec::default()).unwrap();
    engine.append_child(root, h).unwrap();
    engine.append_child(h, c).unwrap();
    engine.append_child(c, x).unwrap();
    engine.prepare_frame(vp).unwrap().commit_frame();

    // Hide `h` AND remove `x` in the same frame -> `round_layout` must NOT panic on deleted `x`!
    let mut hidden_h = fixed_box(80.0, 80.0);
    hidden_h.display = Display::None;
    engine.set_style(h, hidden_h).unwrap();
    engine.remove_node(x).unwrap();
    engine.prepare_frame(vp).unwrap().commit_frame();

    // --- P1-01 & P1-12: Missing CalcResolver must fail on retry too, and set_calc_resolver bumps version ---
    let mut calc_eng = UiEngine::new();
    let cvp = ViewportId(2);
    let croot = calc_eng
        .create_viewport(cvp, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    let calc_node = calc_eng
        .create_node(
            cvp,
            Style {
                size: taffy::Size {
                    width: Dimension::calc(taffy::CalcHandle::from_bits(8)),
                    height: Dimension::length(20.0),
                },
                ..Default::default()
            },
            VisualSpec::default(),
        )
        .unwrap();
    calc_eng.append_child(croot, calc_node).unwrap();
    assert!(matches!(
        calc_eng.prepare_frame(cvp),
        Err(EngineError::MissingCalcResolver)
    ));
    // Retry WITHOUT installing a resolver MUST STILL fail (cache was rolled back)!
    assert!(matches!(
        calc_eng.prepare_frame(cvp),
        Err(EngineError::MissingCalcResolver)
    ));

    struct FixedCalc;
    impl CalcResolver for FixedCalc {
        fn resolve(&self, _handle: taffy::CalcHandle, _basis: f32) -> f32 {
            75.0
        }
    }
    let v_before_calc = calc_eng.spatial_version(cvp).unwrap();
    calc_eng.set_calc_resolver(Some(Box::new(FixedCalc)));
    assert!(calc_eng.spatial_version(cvp).unwrap() > v_before_calc);
    calc_eng.prepare_frame(cvp).unwrap().commit_frame();
    assert!((calc_eng.layout(calc_node).unwrap().size.width - 75.0).abs() < 1e-4);

    // --- P1-02: Grid -> Flex clears stale `detailed_grid_info` ---
    let mut g_eng = UiEngine::new();
    let gvp = ViewportId(3);
    let groot = g_eng
        .create_viewport(gvp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let grid_box = g_eng
        .create_node(
            gvp,
            Style {
                display: Display::Grid,
                position: Position::Relative,
                size: taffy::Size {
                    width: Dimension::length(200.0),
                    height: Dimension::length(100.0),
                },
                grid_template_columns: vec![length(80.0), length(120.0)],
                ..Default::default()
            },
            VisualSpec::default(),
        )
        .unwrap();
    let abs_grid_child = g_eng
        .create_node(
            gvp,
            Style {
                position: Position::Absolute,
                grid_column: taffy::Line {
                    start: taffy::GridPlacement::Line(2.into()),
                    end: taffy::GridPlacement::Line(3.into()),
                },
                inset: taffy::Rect {
                    left: LengthPercentageAuto::length(0.0),
                    top: LengthPercentageAuto::length(0.0),
                    right: LengthPercentageAuto::auto(),
                    bottom: LengthPercentageAuto::auto(),
                },
                size: taffy::Size {
                    width: Dimension::length(20.0),
                    height: Dimension::length(20.0),
                },
                ..Default::default()
            },
            VisualSpec::default(),
        )
        .unwrap();
    g_eng.append_child(groot, grid_box).unwrap();
    g_eng.append_child(grid_box, abs_grid_child).unwrap();
    g_eng.prepare_frame(gvp).unwrap().commit_frame();
    assert!((g_eng.layout(abs_grid_child).unwrap().location.x - 80.0).abs() < 1e-4);

    // Switch `grid_box` from Grid to Flex: `abs_grid_child` MUST now position at x=0 (NOT stale x=80)!
    let mut flex_style = fixed_box(200.0, 100.0);
    flex_style.display = Display::Flex;
    flex_style.position = Position::Relative;
    g_eng.set_style(grid_box, flex_style).unwrap();
    g_eng.prepare_frame(gvp).unwrap().commit_frame();
    assert!((g_eng.layout(abs_grid_child).unwrap().location.x - 0.0).abs() < 1e-4);

    // --- P1-03: Toggling `round_pixels` on -> off updates deep cached grandchildren ---
    let mut r_eng = UiEngine::new();
    let rvp = ViewportId(4);
    let rroot = r_eng
        .create_viewport(rvp, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let mid = r_eng
        .create_node(rvp, fixed_box(100.0, 100.0), VisualSpec::default())
        .unwrap();
    let frac = r_eng
        .create_node(rvp, fixed_box(33.33, 20.0), VisualSpec::default())
        .unwrap();
    r_eng.append_child(rroot, mid).unwrap();
    r_eng.append_child(mid, frac).unwrap();
    r_eng.set_viewport_round_pixels(rvp, true).unwrap();
    r_eng.prepare_frame(rvp).unwrap().commit_frame();
    assert!((r_eng.layout(frac).unwrap().size.width - 33.0).abs() < 1e-4);

    r_eng.set_viewport_round_pixels(rvp, false).unwrap();
    r_eng.prepare_frame(rvp).unwrap().commit_frame();
    assert!((r_eng.layout(frac).unwrap().size.width - 33.33).abs() < 1e-3);
}

#[test]
fn test_regression_p0_03_nested_clip_dynamic_and_scroll_escape() {
    let mut engine = UiEngine::new();
    let vp = ViewportId(10);
    let root = engine
        .create_viewport(vp, Size::new(120.0, 60.0), 1.0, fixed_box(120.0, 60.0))
        .unwrap();

    // P0-03a: Narrow outer clip A (width 50) -> wide inner clip B (width 100) -> dynamic child C!
    let x_slot = engine.create_slot(10.0_f32);
    let a = engine
        .create_node(
            vp,
            fixed_box(50.0, 30.0),
            VisualSpec {
                clip: ClipScope::Children,
                underlay: vec![solid_shape(0.08, 0.08, 0.08, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let b = engine
        .create_node(
            vp,
            fixed_box(100.0, 30.0),
            VisualSpec {
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let c = engine
        .create_node(
            vp,
            fixed_box(100.0, 30.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: Some(Reactive::dynamic([Dependency::from(x_slot)], move |ctx| {
                        let x = *ctx.read(x_slot)?;
                        Ok(NodeShape::Rect(Rect::from_xywh(x, 0.0, 10.0, 30.0)))
                    })),
                    paint: Reactive::Static(Paint::new(Color4f::new(1.0, 0.0, 0.0, 1.0), None)),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    engine.append_child(root, a).unwrap();
    engine.append_child(a, b).unwrap();
    engine.append_child(b, c).unwrap();

    // Frame 1 compiles while C is at [10, 20]. Frame 2 moves C to [60, 70] (inside B, OUTSIDE A!).
    engine.prepare_frame(vp).unwrap().commit_frame();
    engine.set_slot(x_slot, 60.0).unwrap();

    let mut opt_surf = new_surface(120, 60);
    let f_opt = engine.prepare_frame(vp).unwrap();
    f_opt
        .replay_frame(
            opt_surf.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
            },
        )
        .unwrap();
    f_opt.commit_frame();

    // Must be clipped by A at x=65 (black background, NOT leaked red!) and match unoptimized oracle!
    assert_eq!(read_pixel(&mut opt_surf, 65, 15), [0, 0, 0, 255]);

    engine.set_compiler_options(CompilerOptions {
        enable_opacity_peephole: false,
        enable_zero_alpha_skip: false,
        enable_clip_downgrade: false,
        enable_viewport_culling: false,
    });
    let mut unopt_surf = new_surface(120, 60);
    let f_unopt = engine.prepare_frame(vp).unwrap();
    f_unopt
        .replay_frame(
            unopt_surf.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
            },
        )
        .unwrap();
    f_unopt.commit_frame();
    assert_surfaces_identical(&mut opt_surf, &mut unopt_surf, "P0-03 nested clip escape");
}

#[test]
fn test_regression_p0_04_05_06_07_backdrop_filters_and_overlapping_replay() {
    // --- P0-04: Empty SaveLayerSpec::backdrop with zero DrawOps & zero children must NOT be culled ---
    let mut eng4 = UiEngine::new();
    let vp4 = ViewportId(11);
    let root4 = eng4
        .create_viewport(vp4, Size::new(100.0, 60.0), 1.0, fixed_box(100.0, 60.0))
        .unwrap();
    let left_bg = eng4
        .create_node(
            vp4,
            abs_box(0.0, 0.0, 50.0, 60.0),
            VisualSpec {
                content: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let right_bg = eng4
        .create_node(
            vp4,
            abs_box(50.0, 0.0, 50.0, 60.0),
            VisualSpec {
                content: vec![solid_shape(0.0, 0.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let clip_card = eng4
        .create_node(
            vp4,
            abs_box(25.0, 10.0, 50.0, 40.0),
            VisualSpec {
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let empty_glass = eng4
        .create_node(
            vp4,
            fixed_box(50.0, 40.0),
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    backdrop: Some(Reactive::Static(
                        image_filters::blur((4.0, 4.0), None, None, None).unwrap(),
                    )),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    eng4.append_child(root4, left_bg).unwrap();
    eng4.append_child(root4, right_bg).unwrap();
    eng4.append_child(root4, clip_card).unwrap();
    eng4.append_child(clip_card, empty_glass).unwrap();

    let mut s_opt = new_surface(100, 60);
    let f = eng4.prepare_frame(vp4).unwrap();
    f.replay_frame(
        s_opt.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f.commit_frame();

    // Seam pixel (50, 30) inside glass MUST be blurred purple (both R and B > 40), not raw blue!
    let seam = read_pixel(&mut s_opt, 50, 30);
    assert!(seam[0] > 40 && seam[2] > 40, "empty backdrop layer was culled! seam={seam:?}");

    // --- P0-07a: Localized 10x10 partial replay inside backdrop blur MUST match full repaint ---
    let mut s_partial_patch = new_surface(100, 60);
    let f_full = eng4.prepare_frame(vp4).unwrap();
    f_full
        .replay_frame(
            s_partial_patch.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Full,
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
            },
        )
        .unwrap();
    f_full
        .replay_frame(
            s_partial_patch.canvas(),
            ReplayRequest {
                repaint: RepaintRegion::Rect(sk::IRect::from_ltrb(45, 25, 55, 35)),
                background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
            },
        )
        .unwrap();
    f_full.commit_frame();
    assert_surfaces_identical(&mut s_partial_patch, &mut s_opt, "P0-07 partial backdrop patch");

    // --- P0-05: Offscreen child at x=[-20,-10] shifted into viewport by ancestor SaveLayer(+30) ---
    let mut eng5 = UiEngine::new();
    let vp5 = ViewportId(12);
    let vp5_sz = Size::new(100.0, 40.0);
    let root5 = eng5
        .create_viewport(vp5, vp5_sz, 1.0, fixed_box(100.0, 40.0))
        .unwrap();
    let color_slot = eng5.create_slot([1.0_f32, 0.0, 0.0, 1.0]);
    let mut offset_paint = Paint::default();
    offset_paint.set_image_filter(image_filters::offset((30.0, 0.0), None, None));
    let filter_parent = eng5
        .create_node(
            vp5,
            fixed_box(100.0, 40.0),
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(offset_paint)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let offscreen_child = eng5
        .create_node(
            vp5,
            abs_box(-20.0, 10.0, 10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(color_slot)], move |ctx| {
                        let c = *ctx.read(color_slot)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng5.append_child(root5, filter_parent).unwrap();
    eng5.append_child(filter_parent, offscreen_child).unwrap();

    let mut s5_ret = new_surface(100, 40);
    let mut s5_ref = new_surface(100, 40);
    let f5a = eng5.prepare_frame(vp5).unwrap();
    f5a.replay_frame(
        s5_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f5a.commit_frame();
    assert_eq!(read_pixel(&mut s5_ret, 15, 15), [255, 0, 0, 255]);

    eng5.set_slot(color_slot, [0.0, 1.0, 0.0, 1.0]).unwrap();
    let f5b = eng5.prepare_frame(vp5).unwrap();
    let dmg5 = f5b.logical_damage();
    assert!(
        !matches!(dmg5, Damage::Empty),
        "P0-05 offscreen child shifted onscreen produced Empty damage!"
    );
    f5b.replay_frame(
        s5_ret.canvas(),
        ReplayRequest {
            repaint: damage_to_repaint(dmg5, vp5_sz, 1.0),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f5b.replay_frame(
        s5_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f5b.commit_frame();
    assert_eq!(read_pixel(&mut s5_ret, 15, 15), [0, 255, 0, 255]);
    assert_surfaces_identical(&mut s5_ret, &mut s5_ref, "P0-05 offscreen ancestor filter");

    // --- P0-06 ①②: Backdrop inside ancestor SaveLayer(Offset +100) + Envelope != sample_input ---
    let mut eng6 = UiEngine::new();
    let vp6 = ViewportId(13);
    let vp6_sz = Size::new(180.0, 40.0);
    let root6 = eng6
        .create_viewport(vp6, vp6_sz, 1.0, fixed_box(180.0, 40.0))
        .unwrap();
    let a_color = eng6.create_slot([1.0_f32, 0.0, 0.0, 1.0]);
    let mut g_paint = Paint::default();
    g_paint.set_image_filter(image_filters::offset((100.0, 0.0), None, None));
    let g_layer = eng6
        .create_node(
            vp6,
            fixed_box(180.0, 40.0),
            VisualSpec {
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(g_paint)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let node_a = eng6
        .create_node(
            vp6,
            abs_box(0.0, 10.0, 10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(a_color)], move |ctx| {
                        let c = *ctx.read(a_color)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let node_b = eng6
        .create_node(
            vp6,
            abs_box(30.0, 10.0, 10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(
                        image_filters::offset((30.0, 0.0), None, None).unwrap(),
                    ),
                    tile_mode: TileMode::Clamp,
                    // Explicit OUTPUT Envelope [0..10] — must NOT suppress reverse sample [-30..-20]!
                    bounds: BoundsPolicy::Envelope(Rect::from_wh(10.0, 10.0)),
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng6.append_child(root6, g_layer).unwrap();
    eng6.append_child(g_layer, node_a).unwrap();
    eng6.append_child(g_layer, node_b).unwrap();

    let mut s6_ret = new_surface(180, 40);
    let mut s6_ref = new_surface(180, 40);
    let f6a = eng6.prepare_frame(vp6).unwrap();
    f6a.replay_frame(
        s6_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f6a.commit_frame();
    assert_eq!(read_pixel(&mut s6_ret, 135, 15), [255, 0, 0, 255]);

    eng6.set_slot(a_color, [0.0, 0.0, 1.0, 1.0]).unwrap();
    let f6b = eng6.prepare_frame(vp6).unwrap();
    let dmg6 = f6b.logical_damage();
    f6b.replay_frame(
        s6_ret.canvas(),
        ReplayRequest {
            repaint: damage_to_repaint(dmg6, vp6_sz, 1.0),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f6b.replay_frame(
        s6_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f6b.commit_frame();
    assert_eq!(read_pixel(&mut s6_ret, 135, 15), [0, 0, 255, 255]);
    assert_surfaces_identical(&mut s6_ret, &mut s6_ref, "P0-06 backdrop inside ancestor SaveLayer");

    // --- P0-06 ③: 12 reverse-order overlapping Backdrops (>9 old limit!) MUST converge bit-for-bit ---
    let mut eng_chain = UiEngine::new();
    let vpc = ViewportId(14);
    let vpc_sz = Size::new(200.0, 30.0);
    let rootc = eng_chain
        .create_viewport(vpc, vpc_sz, 1.0, fixed_box(200.0, 30.0))
        .unwrap();
    let src_col = eng_chain.create_slot([1.0_f32, 0.0, 0.0, 1.0]);
    let src_node = eng_chain
        .create_node(
            vpc,
            abs_box(0.0, 5.0, 10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(src_col)], move |ctx| {
                        let c = *ctx.read(src_col)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng_chain.append_child(rootc, src_node).unwrap();
    for k in (1..=12).rev() {
        let bd = eng_chain
            .create_node(
                vpc,
                abs_box(k as f32 * 10.0, 5.0, 10.0, 10.0),
                VisualSpec {
                    z_index: k,
                    content: vec![DrawOp::Backdrop {
                        filter: Reactive::Static(
                            image_filters::offset((10.0, 0.0), None, None).unwrap(),
                        ),
                        tile_mode: TileMode::Clamp,
                        bounds: BoundsPolicy::Auto,
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        eng_chain.append_child(rootc, bd).unwrap();
    }
    let mut sc_ret = new_surface(200, 30);
    let mut sc_ref = new_surface(200, 30);
    let fc1 = eng_chain.prepare_frame(vpc).unwrap();
    fc1.replay_frame(
        sc_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    fc1.commit_frame();

    eng_chain.set_slot(src_col, [0.0, 1.0, 0.0, 1.0]).unwrap();
    let fc2 = eng_chain.prepare_frame(vpc).unwrap();
    let dmgc = fc2.logical_damage();
    fc2.replay_frame(
        sc_ret.canvas(),
        ReplayRequest {
            repaint: damage_to_repaint(dmgc, vpc_sz, 1.0),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    fc2.replay_frame(
        sc_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    fc2.commit_frame();
    assert_eq!(read_pixel(&mut sc_ret, 125, 10), [0, 255, 0, 255]);
    assert_surfaces_identical(&mut sc_ret, &mut sc_ref, "P0-06 12-stage backdrop chain");

    // --- P0-07b: Overlapping `RepaintRegion::Rects` with `Background::Restored` must NOT double-blend ---
    let mut eng7 = UiEngine::new();
    let vp7 = ViewportId(15);
    let root7 = eng7
        .create_viewport(vp7, Size::new(80.0, 80.0), 1.0, fixed_box(80.0, 80.0))
        .unwrap();
    let semi = eng7
        .create_node(
            vp7,
            fixed_box(80.0, 80.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::Static(Paint::new(Color4f::new(1.0, 0.0, 0.0, 0.5), None)),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng7.append_child(root7, semi).unwrap();
    let mut s7_overlap = new_surface(80, 80);
    let mut s7_ref = new_surface(80, 80);
    s7_overlap.canvas().clear(Color::BLACK);
    let f7 = eng7.prepare_frame(vp7).unwrap();
    let overlapping = [
        sk::IRect::from_ltrb(0, 0, 60, 60),
        sk::IRect::from_ltrb(20, 20, 80, 80),
    ];
    f7.replay_frame(
        s7_overlap.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Rects(&overlapping),
            background: Background::Restored,
        },
    )
    .unwrap();
    f7.replay_frame(
        s7_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f7.commit_frame();
    assert_eq!(
        read_pixel(&mut s7_overlap, 40, 40),
        read_pixel(&mut s7_ref, 40, 40),
        "Overlapping RepaintRegion::Rects double-blended translucent pixel!"
    );
}

#[test]
fn test_regression_p1_05_06_07_08_multivp_unmounted_mirror_and_perspective() {
    // --- P1-05 & P1-06: Unmounted node not evaluated at 0-size; migrated node not evaluated by old viewport ---
    let mut engine = UiEngine::new();
    let vp_a = ViewportId(20);
    let vp_b = ViewportId(21);
    let root_a = engine
        .create_viewport(vp_a, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();
    let _root_b = engine
        .create_viewport(vp_b, Size::new(100.0, 100.0), 1.0, fixed_box(100.0, 100.0))
        .unwrap();

    // Unmounted node in `vp_b` whose resolver fails if width == 0.0!
    let detached = engine
        .create_node(
            vp_b,
            fixed_box(40.0, 40.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::SelfSize], |ctx| {
                        if ctx.self_size().width <= 0.0 {
                            return Err(ResolveError::message("zero size!"));
                        }
                        Ok(Paint::new(Color4f::new(0.0, 1.0, 0.0, 1.0), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();

    // P1-06: Prepare `vp_b` while `detached` is unmounted MUST succeed (never evaluated at 0-size)!
    engine.prepare_frame(vp_b).unwrap().commit_frame();

    // P1-05: Migrate `failing` from `vp_b` -> `vp_a`, then prepare `vp_b`:
    let failing = engine
        .create_node(
            vp_b,
            fixed_box(10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([], |_ctx| {
                        Err(ResolveError::message("boom in vp_a"))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    engine.move_subtree_to_viewport(failing, vp_a).unwrap();
    engine.append_child(root_a, failing).unwrap();
    // `vp_b` must NOT evaluate `failing` now that it moved to `vp_a`!
    engine.prepare_frame(vp_b).unwrap().commit_frame();
    // `vp_a` MUST fail with `boom in vp_a`!
    assert!(matches!(
        engine.prepare_frame(vp_a),
        Err(EngineError::ResolveFailed(_))
    ));
    engine.remove_node(failing).unwrap();

    // Now mount `detached` in `vp_a` -> lays out to 40x40 BEFORE evaluating its `SelfSize` resolver!
    engine.move_subtree_to_viewport(detached, vp_a).unwrap();
    engine.append_child(root_a, detached).unwrap();
    engine.prepare_frame(vp_a).unwrap().commit_frame();

    // --- P1-07: Mirrored rect at huge coordinate (32768.0) where 1e-3 epsilon loses precision ---
    let mut eng_m = UiEngine::new();
    let vpm = ViewportId(22);
    let rootm = eng_m
        .create_viewport(vpm, Size::new(40000.0, 100.0), 1.0, fixed_box(40000.0, 100.0))
        .unwrap();
    let mut mirror = sk::Matrix::scale((-1.0, 1.0));
    mirror.post_translate((32768.0, 0.0));
    let mirrored = eng_m
        .create_node(
            vpm,
            fixed_box(100.0, 50.0),
            VisualSpec {
                transform: Prop::Static(mirror),
                ..Default::default()
            },
        )
        .unwrap();
    eng_m.append_child(rootm, mirrored).unwrap();
    let snap_m = eng_m.spatial_snapshot(vpm).unwrap();
    // World x=32768.0 maps to local x=0.0 (inside half-open [0, 100)), while world AABB right == 32768.0!
    let pt = Point::new(32768.0, 10.0);
    let (guarded, _) = snap_m.hit_test_with_stats(pt, false, true);
    let (brute, _) = snap_m.hit_test_with_stats(pt, false, false);
    assert_eq!(guarded, brute);
    assert!(
        guarded.iter().any(|h| h.node == mirrored),
        "P1-07 mirrored boundary at x=32768.0 falsely skipped!"
    );

    // --- P1-08: Perspective singularity `w == 0` cleanly rejected during hit test ---
    let mut eng_p = UiEngine::new();
    let vpp = ViewportId(23);
    let rootp = eng_p
        .create_viewport(vpp, Size::new(200.0, 200.0), 1.0, fixed_box(200.0, 200.0))
        .unwrap();
    // Matrix with persp_0 = -0.01 -> w = 1 - 0.01*x == 0 at x = 100.0!
    let persp = sk::Matrix::new_all(1.0, 0.0, 0.0, 0.0, 1.0, 0.0, -0.01, 0.0, 1.0);
    let p_node = eng_p
        .create_node(
            vpp,
            fixed_box(150.0, 100.0),
            VisualSpec {
                transform: Prop::Static(persp),
                ..Default::default()
            },
        )
        .unwrap();
    eng_p.append_child(rootp, p_node).unwrap();
    let snap_p = eng_p.spatial_snapshot(vpp).unwrap();
    assert!(matches!(
        snap_p.map_point(Some(p_node), None, Point::new(100.0, 10.0)),
        Err(SpatialError::UnmappedPerspective)
    ));
    let _ = snap_p.hit_test(Point::new(100.0, 10.0));
}

#[test]
fn test_regression_round2_self_layer_backdrop_replay_aa_closure_and_restore_clip() {
    // --- Round2 P0-1: Backdrop in node G's OWN overlay passes through G's OWN SaveLayer(+100) ---
    let mut eng1 = UiEngine::new();
    let vp1 = ViewportId(30);
    let sz1 = Size::new(180.0, 40.0);
    let root1 = eng1
        .create_viewport(vp1, sz1, 1.0, fixed_box(180.0, 40.0))
        .unwrap();
    let a_col = eng1.create_slot([1.0_f32, 0.0, 0.0, 1.0]);
    let mut g_paint = Paint::default();
    g_paint.set_image_filter(image_filters::offset((100.0, 0.0), None, None));
    let g = eng1
        .create_node(
            vp1,
            fixed_box(180.0, 40.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::Rect(Rect::from_xywh(30.0, 10.0, 10.0, 10.0))),
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(g_paint)),
                    ..Default::default()
                }),
                overlay: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(
                        image_filters::offset((30.0, 0.0), None, None).unwrap(),
                    ),
                    tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let child_a = eng1
        .create_node(
            vp1,
            abs_box(0.0, 10.0, 10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(a_col)], move |ctx| {
                        let c = *ctx.read(a_col)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng1.append_child(root1, g).unwrap();
    eng1.append_child(g, child_a).unwrap();

    let mut s1_ret = new_surface(180, 40);
    let mut s1_ref = new_surface(180, 40);
    let f1a = eng1.prepare_frame(vp1).unwrap();
    f1a.replay_frame(
        s1_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1a.commit_frame();
    assert_eq!(read_pixel(&mut s1_ret, 135, 15), [255, 0, 0, 255]);

    eng1.set_slot(a_col, [0.0, 1.0, 0.0, 1.0]).unwrap();
    let f1b = eng1.prepare_frame(vp1).unwrap();
    let dmg1 = f1b.logical_damage();
    f1b.replay_frame(
        s1_ret.canvas(),
        ReplayRequest {
            repaint: damage_to_repaint(dmg1, sz1, 1.0),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1b.replay_frame(
        s1_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1b.commit_frame();
    assert_eq!(read_pixel(&mut s1_ret, 135, 15), [0, 255, 0, 255]);
    assert_surfaces_identical(&mut s1_ret, &mut s1_ref, "Round2 P0-1 self-layer overlay backdrop");

    // --- Round2 P0-2: Replay AA padding expands into adjacent Backdrop B2 -> must restore B2's input ---
    let mut eng2 = UiEngine::new();
    let vp2 = ViewportId(31);
    let root2 = eng2
        .create_viewport(vp2, Size::new(100.0, 20.0), 1.0, fixed_box(100.0, 20.0))
        .unwrap();
    // Background sources: [10..20] RED, [80..90] BLUE (before B1/B2).
    let src1 = eng2
        .create_node(
            vp2,
            abs_box(10.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 1,
                content: vec![solid_shape(1.0, 0.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let src2 = eng2
        .create_node(
            vp2,
            abs_box(80.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 1,
                content: vec![solid_shape(0.0, 0.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    // B1 at [20..30] samples [10..20] (+10); B2 at [30..40] samples [80..90] (-50).
    let b1 = eng2
        .create_node(
            vp2,
            abs_box(20.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 2,
                content: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(
                        image_filters::offset((10.0, 0.0), None, None).unwrap(),
                    ),
                    tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let b2 = eng2
        .create_node(
            vp2,
            abs_box(30.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 2,
                content: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(
                        image_filters::offset((-50.0, 0.0), None, None).unwrap(),
                    ),
                    tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    // Foreground GREEN cover over [80..90] painted AFTER B2: if [80..90] is NOT restored before B2
    // re-executes on column x=30, B2 would sample GREEN instead of BLUE!
    let fg_cover = eng2
        .create_node(
            vp2,
            abs_box(80.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 3,
                content: vec![solid_shape(0.0, 1.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    for n in [src1, src2, b1, b2, fg_cover] {
        eng2.append_child(root2, n).unwrap();
    }

    let mut s2_ret = new_surface(100, 20);
    let mut s2_ref = new_surface(100, 20);
    let f2 = eng2.prepare_frame(vp2).unwrap();
    f2.replay_frame(
        s2_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f2.replay_frame(
        s2_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    // Replay ONLY [25..26] on retained surface -> AA padding touches B2 at x=30 -> closure MUST restore [80..90]!
    f2.replay_frame(
        s2_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Rect(sk::IRect::from_ltrb(25, 0, 26, 20)),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f2.commit_frame();
    assert_eq!(read_pixel(&mut s2_ret, 30, 10), [0, 0, 255, 255]);
    assert_surfaces_identical(&mut s2_ret, &mut s2_ref, "Round2 P0-2 AA closure adjacent backdrop");

    // --- Round2 P1-6: `Background::Restore` callback stays strictly per-rect clipped on multi-rect ---
    let mut eng_r = UiEngine::new();
    let vpr = ViewportId(32);
    let _rootr = eng_r
        .create_viewport(vpr, Size::new(80.0, 20.0), 1.0, fixed_box(80.0, 20.0))
        .unwrap();
    let mut sr = new_surface(80, 20);
    let fr = eng_r.prepare_frame(vpr).unwrap();
    let rects = [
        sk::IRect::from_ltrb(0, 0, 20, 20),
        sk::IRect::from_ltrb(40, 0, 60, 20),
    ];
    let restore_cb = |canvas: &sk::Canvas, r: sk::IRect| {
        // Fill the ENTIRE active clip with rect-specific color; if per-rect clip were missing,
        // the second call would overwrite the first rect with BLUE!
        if r.left == 0 {
            canvas.clear(Color::RED);
        } else {
            canvas.clear(Color::BLUE);
        }
    };
    fr.replay_frame(
        sr.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Rects(&rects),
            background: Background::Restore(&restore_cb),
        },
    )
    .unwrap();
    fr.commit_frame();
    assert_eq!(read_pixel(&mut sr, 10, 10), [255, 0, 0, 255]);
    assert_eq!(read_pixel(&mut sr, 50, 10), [0, 0, 255, 255]);
}

#[test]
fn test_regression_round2_layout_rollback_detached_round_vp_reuse_and_degenerate_guard() {
    // --- Round2 P1-1: Failed layout rolls back A's geometry so retry still invalidates SelfSize! ---
    struct ToggleFailLayout(Rc<Cell<bool>>);
    impl CustomLayout for ToggleFailLayout {
        fn layout(
            &mut self,
            _ctx: &mut LayoutContext<'_, '_>,
            _input: taffy::LayoutInput,
        ) -> Result<taffy::LayoutOutput, EngineError> {
            if self.0.get() {
                Err(EngineError::InvalidParameter("simulated custom layout error"))
            } else {
                Ok(taffy::LayoutOutput::from_outer_size(taffy::Size {
                    width: 10.0,
                    height: 10.0,
                }))
            }
        }
    }

    let mut eng = UiEngine::new();
    let vp = ViewportId(40);
    let root = eng
        .create_viewport(vp, Size::new(100.0, 40.0), 1.0, fixed_box(100.0, 40.0))
        .unwrap();
    let observed_w = Rc::new(Cell::new(0.0_f32));
    let obs_clone = observed_w.clone();
    let node_a = eng
        .create_node(
            vp,
            fixed_box(20.0, 20.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::SelfSize], move |ctx| {
                        let w = ctx.self_size().width;
                        obs_clone.set(w);
                        Ok(Paint::new(Color4f::new(1.0, 0.0, 0.0, 1.0), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let fail_flag = Rc::new(Cell::new(false));
    let node_b = eng
        .create_node(vp, Style::default(), VisualSpec::default())
        .unwrap();
    eng.set_custom_layout(node_b, Some(Box::new(ToggleFailLayout(fail_flag.clone()))))
        .unwrap();
    eng.append_child(root, node_a).unwrap();
    eng.append_child(root, node_b).unwrap();

    eng.prepare_frame(vp).unwrap().commit_frame();
    assert!((observed_w.get() - 20.0).abs() < 1e-4);

    // Frame 2: Resize `node_a` 20 -> 40 while `node_b` fails layout -> `node_a` rolls back to 20!
    eng.set_style(node_a, fixed_box(40.0, 20.0)).unwrap();
    fail_flag.set(true);
    eng.invalidate_node_layout(node_b).unwrap();
    assert!(eng.prepare_frame(vp).is_err());

    // Frame 3: `node_b` recovers -> `node_a` MUST detect 20 -> 40 and re-evaluate its SelfSize cache!
    fail_flag.set(false);
    eng.invalidate_node_layout(node_b).unwrap();
    eng.prepare_frame(vp).unwrap().commit_frame();
    assert!(
        (observed_w.get() - 40.0).abs() < 1e-4,
        "SelfSize cache stayed stale at {} after failed layout rollback!",
        observed_w.get()
    );

    // --- Round2 P1-2: `round_pixels` toggle invalidates detached subtree caches too ---
    let mut eng_r = UiEngine::new();
    let vpr = ViewportId(41);
    let rootr = eng_r
        .create_viewport(vpr, Size::new(200.0, 100.0), 1.0, fixed_box(200.0, 100.0))
        .unwrap();
    let container = eng_r
        .create_node(vpr, fixed_box(100.0, 50.0), VisualSpec::default())
        .unwrap();
    let grand = eng_r
        .create_node(vpr, fixed_box(33.33, 20.0), VisualSpec::default())
        .unwrap();
    eng_r.append_child(rootr, container).unwrap();
    eng_r.append_child(container, grand).unwrap();
    eng_r.set_viewport_round_pixels(vpr, true).unwrap();
    eng_r.prepare_frame(vpr).unwrap().commit_frame();
    assert!((eng_r.layout(grand).unwrap().size.width - 33.0).abs() < 1e-4);

    eng_r.detach_node(container).unwrap();
    eng_r.set_viewport_round_pixels(vpr, false).unwrap();
    eng_r.append_child(rootr, container).unwrap();
    eng_r.prepare_frame(vpr).unwrap().commit_frame();
    assert!(
        (eng_r.layout(grand).unwrap().size.width - 33.33).abs() < 1e-3,
        "Detached subtree retained rounded layout after round_pixels disabled!"
    );

    // --- Round2 P1-3: Destroying a viewport also destroys detached nodes & cleanly allows ID reuse ---
    let mut eng_v = UiEngine::new();
    let vpa = ViewportId(42);
    let vpb = ViewportId(43);
    let _ra = eng_v
        .create_viewport(vpa, Size::new(50.0, 50.0), 1.0, fixed_box(50.0, 50.0))
        .unwrap();
    let rb = eng_v
        .create_viewport(vpb, Size::new(50.0, 50.0), 1.0, fixed_box(50.0, 50.0))
        .unwrap();
    let slot = eng_v.create_slot(1.0_f32);
    let orphan = eng_v
        .create_node(
            vpb,
            fixed_box(20.0, 20.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(slot)], move |ctx| {
                        let v = *ctx.read(slot)?;
                        Ok(Paint::new(Color4f::new(v, 0.0, 0.0, 1.0), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    // Drain via `vpa` so `orphan` is queued into `vpb`!
    eng_v.prepare_frame(vpa).unwrap().commit_frame();
    let removed = eng_v.destroy_viewport(vpb).unwrap();
    assert!(removed.contains(&rb));
    assert!(removed.contains(&orphan));
    // Reusing `vpb` works cleanly with zero stale state!
    let rb2 = eng_v
        .create_viewport(vpb, Size::new(50.0, 50.0), 1.0, fixed_box(50.0, 50.0))
        .unwrap();
    let evals = Rc::new(Cell::new(0usize));
    let evals_c = evals.clone();
    let fresh = eng_v
        .create_node(
            vpb,
            fixed_box(20.0, 20.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(slot)], move |ctx| {
                        let v = *ctx.read(slot)?;
                        evals_c.set(evals_c.get() + 1);
                        Ok(Paint::new(Color4f::new(v, 0.0, 0.0, 1.0), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng_v.append_child(rb2, fresh).unwrap();
    eng_v.prepare_frame(vpb).unwrap().commit_frame();
    assert_eq!(evals.get(), 1);

    // --- Round2 P1-5: Degenerate closed-boundary GroupGuard hit (parent clip [50,100], mirrored group [40,50]) ---
    let mut eng_g = UiEngine::new();
    let vpg = ViewportId(44);
    let rootg = eng_g
        .create_viewport(vpg, Size::new(120.0, 60.0), 1.0, fixed_box(120.0, 60.0))
        .unwrap();
    let clip_parent = eng_g
        .create_node(
            vpg,
            abs_box(50.0, 0.0, 50.0, 60.0),
            VisualSpec {
                clip: ClipScope::Children,
                hit: HitMode::PassThroughSelf,
                ..Default::default()
            },
        )
        .unwrap();
    // Inside `clip_parent` (origin at x=50): mirrored group has local translate(0, 0) + scale(-1, 1),
    // so local [0, 10] maps to world [40, 50] — touching parent clip [50, 100] strictly at x=50!
    let mirrored_group = eng_g
        .create_node(
            vpg,
            abs_box(0.0, 0.0, 10.0, 40.0),
            VisualSpec {
                transform: Prop::Static(sk::Matrix::scale((-1.0, 1.0))),
                hit: HitMode::PassThroughSelf,
                ..Default::default()
            },
        )
        .unwrap();
    let hit_child_1 = eng_g
        .create_node(vpg, abs_box(0.0, 0.0, 10.0, 40.0), VisualSpec::default())
        .unwrap();
    let hit_child_2 = eng_g
        .create_node(vpg, abs_box(0.0, 0.0, 10.0, 40.0), VisualSpec::default())
        .unwrap();
    eng_g.append_child(rootg, clip_parent).unwrap();
    eng_g.append_child(clip_parent, mirrored_group).unwrap();
    eng_g.append_child(mirrored_group, hit_child_1).unwrap();
    eng_g.append_child(mirrored_group, hit_child_2).unwrap();

    let snap_g = eng_g.spatial_snapshot(vpg).unwrap();
    let pt = Point::new(50.0, 10.0);
    let (guarded, _) = snap_g.hit_test_with_stats(pt, false, true);
    let (brute, _) = snap_g.hit_test_with_stats(pt, false, false);
    assert_eq!(guarded, brute, "Round2 P1-5 GroupGuard falsely skipped degenerate boundary x=50!");
    assert!(guarded.iter().any(|h| h.node == hit_child_1));
    assert!(guarded.iter().any(|h| h.node == hit_child_2));
}

#[test]
fn test_regression_round3_clipped_self_layer_backdrop_and_prepare_device_rounding() {
    // --- Round3 P0-1: Clipped parent P [100..150] -> G SaveLayer(+100) with overlay Backdrop [30..40] ---
    let mut eng1 = UiEngine::new();
    let vp1 = ViewportId(50);
    let sz1 = Size::new(180.0, 40.0);
    let root1 = eng1
        .create_viewport(vp1, sz1, 1.0, fixed_box(180.0, 40.0))
        .unwrap();
    let a_col = eng1.create_slot([1.0_f32, 0.0, 0.0, 1.0]);
    let clip_p = eng1
        .create_node(
            vp1,
            fixed_box(180.0, 40.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::Rect(Rect::from_ltrb(100.0, 0.0, 150.0, 40.0))),
                clip: ClipScope::Children,
                ..Default::default()
            },
        )
        .unwrap();
    let mut g_paint = Paint::default();
    g_paint.set_image_filter(image_filters::offset((100.0, 0.0), None, None));
    let g = eng1
        .create_node(
            vp1,
            fixed_box(180.0, 40.0),
            VisualSpec {
                shape: Reactive::Static(NodeShape::Rect(Rect::from_xywh(30.0, 10.0, 10.0, 10.0))),
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(g_paint)),
                    ..Default::default()
                }),
                overlay: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(
                        image_filters::offset((30.0, 0.0), None, None).unwrap(),
                    ),
                    tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let child_a = eng1
        .create_node(
            vp1,
            abs_box(0.0, 10.0, 10.0, 10.0),
            VisualSpec {
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(a_col)], move |ctx| {
                        let c = *ctx.read(a_col)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    eng1.append_child(root1, clip_p).unwrap();
    eng1.append_child(clip_p, g).unwrap();
    eng1.append_child(g, child_a).unwrap();

    let mut s1_ret = new_surface(180, 40);
    let mut s1_ref = new_surface(180, 40);
    let f1a = eng1.prepare_frame(vp1).unwrap();
    f1a.replay_frame(
        s1_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1a.commit_frame();
    assert_eq!(read_pixel(&mut s1_ret, 135, 15), [255, 0, 0, 255]);

    eng1.set_slot(a_col, [0.0, 1.0, 0.0, 1.0]).unwrap();
    let f1b = eng1.prepare_frame(vp1).unwrap();
    let dmg1 = f1b.logical_damage();
    assert!(!matches!(dmg1, Damage::Empty));
    f1b.replay_frame(
        s1_ret.canvas(),
        ReplayRequest {
            repaint: damage_to_repaint(dmg1, sz1, 1.0),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1b.replay_frame(
        s1_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f1b.commit_frame();
    assert_eq!(read_pixel(&mut s1_ret, 135, 15), [0, 255, 0, 255]);
    assert_surfaces_identical(
        &mut s1_ret,
        &mut s1_ref,
        "Round3 P0-1 clipped parent + self-layer overlay backdrop",
    );

    // --- Round3 P0-2: Prepare device-pixel rounding closure (for `Background::Restored` hosts!) ---
    // DPR=1: Backdrop starts at x=20.4 sampling [80..90] (BLUE behind GREEN foreground cover).
    // Later foreground changes at [0..19.25]. AA pad reaches 20.25 (<20.4), but `to_device_irect`
    // rounds out to 21 (>20.4)! Prepare MUST close over the rounded device rect so `Restored`
    // hosts clearing ONLY `dmg.to_device_irect()` restore [80..90] cleanly!
    let mut eng2 = UiEngine::new();
    let vp2 = ViewportId(51);
    let sz2 = Size::new(100.0, 20.0);
    let root2 = eng2
        .create_viewport(vp2, sz2, 1.0, fixed_box(100.0, 20.0))
        .unwrap();
    let fg_col = eng2.create_slot([1.0_f32, 0.0, 0.0, 1.0]);

    let bg_blue = eng2
        .create_node(
            vp2,
            abs_box(80.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 1,
                content: vec![solid_shape(0.0, 0.0, 1.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let bd = eng2
        .create_node(
            vp2,
            abs_box(20.4, 0.0, 9.6, 20.0),
            VisualSpec {
                z_index: 2,
                content: vec![DrawOp::Backdrop {
                    filter: Reactive::Static(
                        image_filters::offset((-60.0, 0.0), None, None).unwrap(),
                    ),
                    tile_mode: TileMode::Clamp,
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let fg_cover = eng2
        .create_node(
            vp2,
            abs_box(80.0, 0.0, 10.0, 20.0),
            VisualSpec {
                z_index: 3,
                content: vec![solid_shape(0.0, 1.0, 0.0, 1.0)],
                ..Default::default()
            },
        )
        .unwrap();
    let fg_left = eng2
        .create_node(
            vp2,
            abs_box(0.0, 0.0, 19.25, 20.0),
            VisualSpec {
                z_index: 4,
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(fg_col)], move |ctx| {
                        let c = *ctx.read(fg_col)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    for n in [bg_blue, bd, fg_cover, fg_left] {
        eng2.append_child(root2, n).unwrap();
    }

    let mut s2_ret = new_surface(100, 20);
    let mut s2_ref = new_surface(100, 20);
    let f2a = eng2.prepare_frame(vp2).unwrap();
    f2a.replay_frame(
        s2_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f2a.commit_frame();

    eng2.set_slot(fg_col, [1.0, 1.0, 0.0, 1.0]).unwrap();
    let f2b = eng2.prepare_frame(vp2).unwrap();
    let dmg2 = f2b.logical_damage();
    let dev_r = dmg2.to_device_irect(sz2, 1.0).expect("non-empty damage");
    // Host manually clears ONLY `dev_r` and replays with `Background::Restored` (NO Replay expansion!):
    {
        let c = s2_ret.canvas();
        c.save();
        c.clip_irect(dev_r, sk::ClipOp::Intersect);
        c.clear(Color::BLACK);
        c.restore();
    }
    f2b.replay_frame(
        s2_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Rect(dev_r),
            background: Background::Restored,
        },
    )
    .unwrap();
    f2b.replay_frame(
        s2_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f2b.commit_frame();
    assert_surfaces_identical(
        &mut s2_ret,
        &mut s2_ref,
        "Round3 P0-2 Prepare device-pixel rounding closure with Background::Restored",
    );

    // --- Round4 P0: INIT_WITH_PREVIOUS + SaveLayer(Offset +100, crop [110..120]) + Envelope([110..120]) ---
    // Background A at [10..20] changes color: layer's OUTPUT Envelope [110..120] must be
    // Reverse-mapped through Offset(+100) to recover inside-layer input [10..20]!
    let mut eng3 = UiEngine::new();
    let vp3 = ViewportId(52);
    let sz3 = Size::new(150.0, 30.0);
    let root3 = eng3
        .create_viewport(vp3, sz3, 1.0, fixed_box(150.0, 30.0))
        .unwrap();
    let bg_col = eng3.create_slot([1.0_f32, 0.0, 0.0, 1.0]);
    let bg_a = eng3
        .create_node(
            vp3,
            abs_box(10.0, 5.0, 10.0, 10.0),
            VisualSpec {
                z_index: 1,
                content: vec![DrawOp::Shape {
                    geometry: None,
                    paint: Reactive::dynamic([Dependency::from(bg_col)], move |ctx| {
                        let c = *ctx.read(bg_col)?;
                        Ok(Paint::new(Color4f::new(c[0], c[1], c[2], c[3]), None))
                    }),
                    bounds: BoundsPolicy::Auto,
                }],
                ..Default::default()
            },
        )
        .unwrap();
    let mut shift_paint = Paint::default();
    let crop = sk::image_filters::CropRect::from(Rect::from_ltrb(110.0, 5.0, 120.0, 15.0));
    shift_paint.set_image_filter(image_filters::offset((100.0, 0.0), None, crop));
    let init_prev_g = eng3
        .create_node(
            vp3,
            fixed_box(150.0, 30.0),
            VisualSpec {
                z_index: 2,
                layer: Some(SaveLayerSpec {
                    paint: Some(Reactive::Static(shift_paint)),
                    flags: sk::canvas::SaveLayerFlags::INIT_WITH_PREVIOUS,
                    bounds: BoundsPolicy::Envelope(Rect::from_ltrb(110.0, 5.0, 120.0, 15.0)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    eng3.append_child(root3, bg_a).unwrap();
    eng3.append_child(root3, init_prev_g).unwrap();

    let mut s3_ret = new_surface(150, 30);
    let mut s3_ref = new_surface(150, 30);
    let f3a = eng3.prepare_frame(vp3).unwrap();
    f3a.replay_frame(
        s3_ret.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f3a.commit_frame();
    assert_eq!(read_pixel(&mut s3_ret, 115, 10), [255, 0, 0, 255]);

    eng3.set_slot(bg_col, [0.0, 0.0, 1.0, 1.0]).unwrap();
    let f3b = eng3.prepare_frame(vp3).unwrap();
    let dmg3 = f3b.logical_damage();
    f3b.replay_frame(
        s3_ret.canvas(),
        ReplayRequest {
            repaint: damage_to_repaint(dmg3, sz3, 1.0),
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f3b.replay_frame(
        s3_ref.canvas(),
        ReplayRequest {
            repaint: RepaintRegion::Full,
            background: Background::Clear(Color4f::new(0.0, 0.0, 0.0, 1.0)),
        },
    )
    .unwrap();
    f3b.commit_frame();
    assert_eq!(read_pixel(&mut s3_ret, 115, 10), [0, 0, 255, 255]);
    assert_surfaces_identical(
        &mut s3_ret,
        &mut s3_ref,
        "Round4 P0 INIT_WITH_PREVIOUS + SaveLayer Offset + output Envelope",
    );
}
