use lim_rquickjs::lim_ui_core::{
    Background, RepaintRegion, ReplayRequest, UiEngine, ViewportId, skia_safe as sk, taffy,
};
use lim_rquickjs::{EngineHandle, LimJsRuntime};

fn read_pixel_unpremul(surface: &mut sk::Surface, x: i32, y: i32) -> [u8; 4] {
    let mut px = [0u8; 4];
    let info = sk::ImageInfo::new(
        (1, 1),
        sk::ColorType::RGBA8888,
        sk::AlphaType::Unpremul,
        None,
    );
    assert!(surface.read_pixels(&info, &mut px, 4, (x, y)));
    px
}

fn render_viewport(engine: &EngineHandle, vp: ViewportId, w: i32, h: i32) -> sk::Surface {
    let mut surface = sk::surfaces::raster_n32_premul((w, h)).expect("CPU raster surface");
    engine
        .with_prepare_frame(|e| {
            let frame = e.prepare_frame(vp)?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 0.0)),
                },
            )?;
            frame.commit_frame();
            Ok(())
        })
        .expect("render viewport");
    surface
}

#[test]
fn test_js_self_rrect_parsing_validation_render_and_hit() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            function expectThrows(fn, needle) {
                let errMsg = null;
                try {
                    fn();
                } catch (e) {
                    errMsg = String(e.message || e);
                }
                if (!errMsg || !errMsg.includes(needle)) {
                    throw new Error(`expected error containing "${needle}", got: ${errMsg}`);
                }
            }

            const root = engine.createViewport(1, { width: 220, height: 120 }, 1.0, {
                size: { width: taffy.Dimension.length(220), height: taffy.Dimension.length(120) },
            });

            // Uniform SelfRRect with clip + content fill
            const uniformNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                inset: { left: taffy.LengthPercentageAuto.length(0), top: taffy.LengthPercentageAuto.length(0) },
                size: { width: taffy.Dimension.length(100), height: taffy.Dimension.length(60) },
            }, {
                shape: { kind: "SelfRRect", radius: 20 },
                clip: "ContentAndChildren",
                content: [{ op: "shape", paint: { color: [0.0, 0.8, 0.2, 1.0] } }],
            });
            engine.appendChild(root, uniformNode);

            // Complex 4-corner radii + inset SelfRRect
            const complexNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                inset: { left: taffy.LengthPercentageAuto.length(110), top: taffy.LengthPercentageAuto.length(0) },
                size: { width: taffy.Dimension.length(100), height: taffy.Dimension.length(80) },
            }, {
                shape: {
                    kind: "SelfRRect",
                    radii: [24, 24, 0, 0, 16, 16, 0, 0],
                    inset: 4,
                },
                content: [{ op: "shape", paint: { color: [0.2, 0.4, 1.0, 1.0] } }],
                overlay: [{
                    op: "shape",
                    geometry: { kind: "SelfRRect", rx: 12, ry: 8, inset: 0.5 },
                    paint: { color: [1.0, 1.0, 1.0, 1.0], style: "stroke", strokeWidth: 1 },
                }],
            });
            engine.appendChild(root, complexNode);

            // Validation errors: negative values, NaN, Infinity, bad radii length
            const invalidShapes = [
                { kind: "SelfRRect", radius: -1 },
                { kind: "SelfRRect", radius: Number.NaN },
                { kind: "SelfRRect", radius: Number.POSITIVE_INFINITY },
                { kind: "SelfRRect", rx: -2, ry: 4 },
                { kind: "SelfRRect", rx: 4, ry: -2 },
                { kind: "SelfRRect", inset: -0.5 },
                { kind: "SelfRRect", inset: Number.NaN },
                { kind: "SelfRRect", radii: [4, 4, 4, 4] },
                { kind: "SelfRRect", radii: [4, 4, -1, 4, 4, 4, 4, 4] },
                { kind: "SelfRRect", radii: [4, 4, Number.NaN, 4, 4, 4, 4, 4] },
            ];
            for (const shape of invalidShapes) {
                expectThrows(() => engine.createNode(1, {}, { shape }), "InvalidSpec");
            }

            // Hit test check via withSpatial
            engine.withSpatial(1, (snap) => {
                const hitCenter = snap.hitTestTop(50, 30);
                if (!hitCenter || !engine.sameNode(hitCenter, uniformNode)) {
                    throw new Error("expected center of uniform SelfRRect to hit");
                }
                const hitCorner = snap.hitTestTop(2, 2);
                if (hitCorner && engine.sameNode(hitCorner, uniformNode)) {
                    throw new Error("expected rounded corner (2, 2) to miss uniform SelfRRect");
                }
                const hitInsetMargin = snap.hitTestTop(112, 40);
                if (hitInsetMargin && engine.sameNode(hitInsetMargin, complexNode)) {
                    throw new Error("expected inset margin (112, 40) to miss complex SelfRRect");
                }
                const hitSharpTR = snap.hitTestTop(204, 6);
                if (!hitSharpTR || !engine.sameNode(hitSharpTR, complexNode)) {
                    throw new Error("expected sharp inset TR corner to hit complex SelfRRect");
                }
            });

            true;
            "#,
        )
        .expect("eval SelfRRect test");
    assert!(ok);

    let mut surface = render_viewport(&engine, ViewportId(1), 220, 120);
    assert!(read_pixel_unpremul(&mut surface, 50, 30)[1] > 180);
    assert_eq!(read_pixel_unpremul(&mut surface, 2, 2)[3], 0);
    assert!(read_pixel_unpremul(&mut surface, 160, 40)[2] > 200);
    assert_eq!(read_pixel_unpremul(&mut surface, 112, 40)[3], 0);
}

#[test]
fn test_js_svg_path_spec_transform_fill_type_and_validation() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy, skia } = __lim_core;

            function expectThrows(fn, needle) {
                let errMsg = null;
                try {
                    fn();
                } catch (e) {
                    errMsg = String(e.message || e);
                }
                if (!errMsg || !errMsg.includes(needle)) {
                    throw new Error(`expected error containing "${needle}", got: ${errMsg}`);
                }
            }

            const root = engine.createViewport(1, { width: 200, height: 120 }, 1.0, {
                size: { width: taffy.Dimension.length(200), height: taffy.Dimension.length(120) },
            });

            // 1. Inline SVG path with scale(2, 2) + translate(10, 10): [0..20]^2 -> [10..50]^2
            const svgScaleTranslate = [2, 0, 10, 0, 2, 10, 0, 0, 1];
            const transformedNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                size: { width: taffy.Dimension.length(200), height: taffy.Dimension.length(120) },
            }, {
                shape: {
                    kind: "Path",
                    svg: "M 0 0 L 20 0 L 20 20 L 0 20 Z",
                    matrix: svgScaleTranslate,
                },
                content: [{ op: "shape", paint: { color: [1.0, 0.1, 0.1, 1.0] } }],
            });
            engine.appendChild(root, transformedNode);

            // 2. Wrapped SVG path with fillType: "evenOdd" (concentric nested squares -> hollow center)
            const hollowSvg = "M 80 10 L 140 10 L 140 70 L 80 70 Z M 95 25 L 125 25 L 125 55 L 95 55 Z";
            const evenOddNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                size: { width: taffy.Dimension.length(200), height: taffy.Dimension.length(120) },
            }, {
                shape: {
                    kind: "Path",
                    path: {
                        svg: hollowSvg,
                        fillType: "evenOdd",
                    },
                },
                content: [{ op: "shape", paint: { color: [0.1, 0.9, 0.2, 1.0] } }],
            });
            engine.appendChild(root, evenOddNode);

            // 3. SVG path inside skia.recordPicture drawPath + legacy commands compatibility
            const pic = skia.recordPicture([
                {
                    op: "drawPath",
                    path: { svg: "M 160 10 L 190 10 L 190 40 L 160 40 Z" },
                    paint: { color: [0.2, 0.3, 1.0, 1.0] },
                },
                {
                    op: "drawPath",
                    path: {
                        commands: [
                            { op: "moveTo", x: 160, y: 60 },
                            { op: "lineTo", x: 190, y: 60 },
                            { op: "lineTo", x: 190, y: 90 },
                            { op: "lineTo", x: 160, y: 90 },
                            { op: "close" },
                        ],
                    },
                    paint: { color: [1.0, 1.0, 0.0, 1.0] },
                },
            ]);
            const picNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                size: { width: taffy.Dimension.length(200), height: taffy.Dimension.length(120) },
            }, {
                hit: "PassThroughSelf",
                content: [{ op: "picture", handle: pic, bounds: { kind: "Envelope", rect: [0, 0, 200, 120] } }],
            });
            engine.appendChild(root, picNode);

            // 4. Validation rejections
            const oversizedSvg = "M 0 0 " + "L 1 1 ".repeat(12000); // > 65_536 bytes
            const tooManyVerbsSvg = "M0 0" + "h1 ".repeat(16400);   // <= 64 KiB, > 16_384 verbs
            const badPaths = [
                { kind: "Path", svg: "" },
                { kind: "Path", svg: "   \t\n  " },
                { kind: "Path", svg: "NOT_A_VALID_SVG_PATH" },
                { kind: "Path", svg: "M 0 0 L NaN 10" },
                { kind: "Path", svg: "M 0 0 L Infinity 10" },
                { kind: "Path", svg: "M 0 0\u0000L 10 10" },
                { kind: "Path", svg: oversizedSvg },
                { kind: "Path", svg: tooManyVerbsSvg },
                {
                    kind: "Path",
                    svg: "M 0 0 L 10 10",
                    commands: [{ op: "moveTo", x: 0, y: 0 }],
                },
            ];
            for (const shape of badPaths) {
                expectThrows(() => engine.createNode(1, {}, { shape }), "InvalidSpec");
            }

            // Spatial hit verification for transformed SVG path and evenOdd hole
            engine.withSpatial(1, (snap) => {
                const hitTransformed = snap.hitTestTop(30, 30);
                if (!hitTransformed || !engine.sameNode(hitTransformed, transformedNode)) {
                    throw new Error("expected transformed SVG path to hit at (30, 30)");
                }
                const missOrigin = snap.hitTestTop(5, 5);
                if (missOrigin && engine.sameNode(missOrigin, transformedNode)) {
                    throw new Error("expected transformed SVG path to miss at (5, 5)");
                }
                const hitRing = snap.hitTestTop(85, 40);
                if (!hitRing || !engine.sameNode(hitRing, evenOddNode)) {
                    throw new Error("expected evenOdd ring to hit at (85, 40)");
                }
                const holeHit = snap.hitTestTop(110, 40);
                if (holeHit && engine.sameNode(holeHit, evenOddNode)) {
                    throw new Error("expected evenOdd center hole to miss at (110, 40)");
                }
            });

            true;
            "#,
        )
        .expect("eval SVG PathSpec test");
    assert!(ok);

    let mut surface = render_viewport(&engine, ViewportId(1), 200, 120);
    // Transformed SVG square [10..50]^2
    assert!(read_pixel_unpremul(&mut surface, 30, 30)[0] > 200);
    assert_eq!(read_pixel_unpremul(&mut surface, 5, 5)[3], 0);
    // EvenOdd hollow square: ring green, center transparent
    assert!(read_pixel_unpremul(&mut surface, 85, 40)[1] > 200);
    assert_eq!(read_pixel_unpremul(&mut surface, 110, 40)[3], 0);
    // Picture SVG path & legacy commands path
    assert!(read_pixel_unpremul(&mut surface, 175, 25)[2] > 200);
    assert!(read_pixel_unpremul(&mut surface, 175, 75)[0] > 200);
    assert!(read_pixel_unpremul(&mut surface, 175, 75)[1] > 200);
}

#[test]
fn test_js_paint_linear_gradient_render_and_validation() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            function expectThrows(fn, needle) {
                let errMsg = null;
                try {
                    fn();
                } catch (e) {
                    errMsg = String(e.message || e);
                }
                if (!errMsg || !errMsg.includes(needle)) {
                    throw new Error(`expected error containing "${needle}", got: ${errMsg}`);
                }
            }

            const root = engine.createViewport(1, { width: 100, height: 80 }, 1.0, {
                size: { width: taffy.Dimension.length(100), height: taffy.Dimension.length(80) },
            });

            // Top band [0..40]: Red -> Blue horizontal linear gradient
            const bandA = engine.createNode(1, {
                position: taffy.Position.Absolute,
                inset: { left: taffy.LengthPercentageAuto.length(0), top: taffy.LengthPercentageAuto.length(0) },
                size: { width: taffy.Dimension.length(100), height: taffy.Dimension.length(40) },
            }, {
                content: [{
                    op: "shape",
                    paint: {
                        gradient: {
                            kind: "linear",
                            start: [0, 0],
                            end: [100, 0],
                            colors: [[1, 0, 0, 1], [0, 0, 1, 1]],
                            tileMode: "clamp",
                        },
                    },
                }],
            });
            engine.appendChild(root, bandA);

            // Bottom band [40..80]: 3-stop gradient with explicit positions [0, 0.25, 1]
            const bandB = engine.createNode(1, {
                position: taffy.Position.Absolute,
                inset: { left: taffy.LengthPercentageAuto.length(0), top: taffy.LengthPercentageAuto.length(40) },
                size: { width: taffy.Dimension.length(100), height: taffy.Dimension.length(40) },
            }, {
                content: [{
                    op: "shape",
                    paint: {
                        gradient: {
                            kind: "linear",
                            start: [0, 0],
                            end: [100, 0],
                            colors: [[1, 0, 0, 1], [0, 1, 0, 1], [0, 0, 1, 1]],
                            positions: [0, 0.25, 1],
                        },
                    },
                }],
            });
            engine.appendChild(root, bandB);

            // Invalid gradient specs MUST be rejected
            const tooManyColors = Array.from({ length: 65 }, () => [1, 1, 1, 1]);
            const invalidGradients = [
                { kind: "radial", start: [0, 0], end: [10, 0], colors: [[1, 0, 0, 1], [0, 0, 1, 1]] },
                { kind: "linear", start: [Number.NaN, 0], end: [10, 0], colors: [[1, 0, 0, 1], [0, 0, 1, 1]] },
                { kind: "linear", start: [0, 0], end: [10, Number.POSITIVE_INFINITY], colors: [[1, 0, 0, 1], [0, 0, 1, 1]] },
                { kind: "linear", start: [0, 0], end: [10, 0], colors: [[1, 0, 0, 1]] },
                { kind: "linear", start: [0, 0], end: [10, 0], colors: tooManyColors },
                {
                    kind: "linear",
                    start: [0, 0],
                    end: [10, 0],
                    colors: [[1, 0, 0, 1], [0, 0, 1, 1]],
                    positions: [0, 0.5, 1],
                },
                {
                    kind: "linear",
                    start: [0, 0],
                    end: [10, 0],
                    colors: [[1, 0, 0, 1], [0, 1, 0, 1], [0, 0, 1, 1]],
                    positions: [0, 0.8, 0.4],
                },
                {
                    kind: "linear",
                    start: [0, 0],
                    end: [10, 0],
                    colors: [[1, 0, 0, 1], [0, 0, 1, 1]],
                    positions: [-0.1, 1.0],
                },
                {
                    kind: "linear",
                    start: [0, 0],
                    end: [10, 0],
                    colors: [[1, 0, 0, 1], [0, 0, 1, 1]],
                    positions: [0.0, 1.1],
                },
            ];
            for (const gradient of invalidGradients) {
                expectThrows(
                    () => engine.createNode(1, {}, { content: [{ op: "shape", paint: { gradient } }] }),
                    "InvalidSpec",
                );
            }

            true;
            "#,
        )
        .expect("eval LinearGradient test");
    assert!(ok);

    let mut surface = render_viewport(&engine, ViewportId(1), 100, 80);

    // Top band: left is red, mid is purple, right is blue.
    let left = read_pixel_unpremul(&mut surface, 5, 20);
    let mid = read_pixel_unpremul(&mut surface, 50, 20);
    let right = read_pixel_unpremul(&mut surface, 95, 20);
    assert!(left[0] > 210 && left[2] < 40 && left[3] == 255, "left={left:?}");
    assert!(
        (91..170).contains(&mid[0]) && (91..170).contains(&mid[2]) && mid[3] == 255,
        "mid={mid:?}"
    );
    assert!(right[2] > 210 && right[0] < 40 && right[3] == 255, "right={right:?}");

    // Bottom band: stop at x = 25 is green.
    let stop_green = read_pixel_unpremul(&mut surface, 25, 60);
    assert!(
        stop_green[1] > 220 && stop_green[0] < 40 && stop_green[2] < 40,
        "stop_green={stop_green:?}"
    );
}

#[test]
fn test_taffy_enum_abi_and_parse_all_display_and_position_variants() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            function assertObjEq(name, actual, expected) {
                const aKeys = Object.keys(actual).sort();
                const eKeys = Object.keys(expected).sort();
                if (JSON.stringify(aKeys) !== JSON.stringify(eKeys)) {
                    throw new Error(`${name} keys mismatch: actual=${JSON.stringify(aKeys)} expected=${JSON.stringify(eKeys)}`);
                }
                for (const k of eKeys) {
                    if (actual[k] !== expected[k]) {
                        throw new Error(`${name}.${k} mismatch: actual=${actual[k]} expected=${expected[k]}`);
                    }
                }
            }

            assertObjEq("Display", taffy.Display, {
                Block: 0,
                FlowRoot: 1,
                Flex: 2,
                Grid: 3,
                None: 4,
            });
            assertObjEq("Position", taffy.Position, {
                Static: 0,
                Relative: 1,
                Absolute: 2,
                Fixed: 3,
                Sticky: 4,
            });
            assertObjEq("BoxSizing", taffy.BoxSizing, {
                BorderBox: 0,
                ContentBox: 1,
            });
            assertObjEq("Direction", taffy.Direction, {
                Ltr: 0,
                Rtl: 1,
            });
            assertObjEq("Overflow", taffy.Overflow, {
                Visible: 0,
                Clip: 1,
                Hidden: 2,
                Scroll: 3,
            });
            assertObjEq("FlexDirection", taffy.FlexDirection, {
                Row: 0,
                Column: 1,
                RowReverse: 2,
                ColumnReverse: 3,
            });
            assertObjEq("FlexWrap", taffy.FlexWrap, {
                NoWrap: 0,
                Wrap: 1,
                WrapReverse: 2,
                Balance: 3,
                BalanceReverse: 4,
            });
            assertObjEq("AlignItems", taffy.AlignItems, {
                Normal: 0,
                Start: 1,
                End: 2,
                FlexStart: 3,
                FlexEnd: 4,
                SelfStart: 5,
                SelfEnd: 6,
                Center: 7,
                Baseline: 8,
                Stretch: 9,
            });
            const expectedAlignContent = {
                Normal: 0,
                Start: 1,
                End: 2,
                FlexStart: 3,
                FlexEnd: 4,
                Center: 5,
                Stretch: 6,
                SpaceBetween: 7,
                SpaceEvenly: 8,
                SpaceAround: 9,
            };
            assertObjEq("AlignContent", taffy.AlignContent, expectedAlignContent);
            assertObjEq("JustifyContent", taffy.JustifyContent, expectedAlignContent);
            assertObjEq("GridAutoFlow", taffy.GridAutoFlow, {
                Row: 0,
                Column: 1,
                RowDense: 2,
                ColumnDense: 3,
            });

            // Default style preserves Block + Relative compatibility with taffy::Style::DEFAULT.
            const def = taffy.Style.default();
            if (def.display !== taffy.Display.Block || def.position !== taffy.Position.Relative) {
                throw new Error("unexpected Style.default(): " + JSON.stringify({ display: def.display, position: def.position }));
            }

            engine.createViewport(1, { width: 100, height: 100 }, 1.0);
            globalThis.__n_block_static = engine.createNode(1, { display: taffy.Display.Block, position: taffy.Position.Static });
            globalThis.__n_flow_rel = engine.createNode(1, { display: taffy.Display.FlowRoot, position: taffy.Position.Relative });
            globalThis.__n_flex_abs = engine.createNode(1, { display: taffy.Display.Flex, position: taffy.Position.Absolute });
            globalThis.__n_grid_fixed = engine.createNode(1, { display: taffy.Display.Grid, position: taffy.Position.Fixed });
            globalThis.__n_none_sticky = engine.createNode(1, { display: taffy.Display.None, position: taffy.Position.Sticky });

            true;
            "#,
        )
        .expect("eval Taffy ABI test");
    assert!(ok);

    let pairs = [
        ("__n_block_static", taffy::Display::Block, taffy::Position::Static),
        ("__n_flow_rel", taffy::Display::FlowRoot, taffy::Position::Relative),
        ("__n_flex_abs", taffy::Display::Flex, taffy::Position::Absolute),
        ("__n_grid_fixed", taffy::Display::Grid, taffy::Position::Fixed),
        ("__n_none_sticky", taffy::Display::None, taffy::Position::Sticky),
    ];

    for (global_name, expected_display, expected_position) in pairs {
        let node_id = rt.with_ctx(|ctx| {
            let val: rquickjs::Value<'_> = ctx.globals().get(global_name).unwrap();
            engine.extract_node_id(&val).unwrap()
        });
        let (actual_display, actual_position) = engine
            .with_engine_ref(|e| {
                let st = e.style(node_id)?;
                Ok((st.display, st.position))
            })
            .expect("read node style");
        assert_eq!(actual_display, expected_display, "Display mismatch for {global_name}");
        assert_eq!(actual_position, expected_position, "Position mismatch for {global_name}");
    }
}
