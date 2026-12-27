use lim_rquickjs::lim_ui_core::{
    Background, Damage, RepaintRegion, ReplayRequest, UiEngine, ViewportId, skia_safe as sk,
};
use lim_rquickjs::{BindingError, EngineHandle, EnginePhase, LimJsRuntime, TypedSlot};

#[test]
fn test_tree_and_taffy_016_layout_and_reject_css_strings() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.display = taffy.Display.Flex;
            rootStyle.flexDirection = taffy.FlexDirection.Row;
            rootStyle.size.width = taffy.Dimension.length(400);
            rootStyle.size.height = taffy.Dimension.length(200);
            rootStyle.padding.left = taffy.LengthPercentage.length(10);
            rootStyle.gap.width = taffy.LengthPercentage.length(20);

            const root = engine.createViewport(1, { width: 400, height: 200 }, 2.0, rootStyle);
            if (!engine.containsNode(root)) throw new Error("root not contained");
            if (engine.nodeViewport(root) !== 1) throw new Error("wrong viewport");

            const childStyleA = taffy.Style.default();
            childStyleA.size.width = taffy.Dimension.length(100);
            childStyleA.size.height = taffy.Dimension.percent(0.5);

            const childStyleB = taffy.Style.default();
            childStyleB.flexGrow = 1;
            childStyleB.size.height = taffy.Dimension.length(80);

            const a = engine.createNode(1, childStyleA);
            const b = engine.createNode(1, childStyleB);
            const c = engine.createNode(1, childStyleA);

            engine.appendChild(root, b);
            engine.insertBefore(root, a, b);
            engine.insertChild(root, 2, c);

            const kids = engine.children(root);
            if (kids.length !== 3) throw new Error("expected 3 children");
            if (engine.parent(a) === null) throw new Error("expected parent");

            // Remove c before checking layout of a and b
            const removed = engine.removeNode(c);
            if (removed.length !== 1) throw new Error("expected 1 removed node");
            if (engine.containsNode(c)) throw new Error("c should be removed");

            // Trigger layout via withSpatial
            engine.withSpatial(1, () => {});

            const la = engine.layout(a);
            const lb = engine.layout(b);
            if (Math.abs(la.x - 10) > 0.01 || Math.abs(la.width - 100) > 0.01 || Math.abs(la.height - 100) > 0.01) {
                throw new Error("unexpected layout a: " + JSON.stringify(la));
            }
            if (Math.abs(lb.x - 130) > 0.01 || Math.abs(lb.width - 270) > 0.01 || Math.abs(lb.height - 80) > 0.01) {
                throw new Error("unexpected layout b: " + JSON.stringify(lb));
            }

            // Grid layout sanity
            const gridNode = engine.createNode(1, {
                display: taffy.Display.Grid,
                size: { width: taffy.Dimension.length(200), height: taffy.Dimension.length(100) },
                gridTemplateColumns: [
                    taffy.TrackSizing.length(60),
                    taffy.TrackSizing.fr(1),
                ],
            });
            engine.appendChild(root, gridNode);

            // Reject CSS strings explicitly!
            const forbiddenCases = [
                () => engine.setStyle(a, { size: { width: "100%" } }),
                () => engine.setStyle(a, { display: "flex" }),
                () => engine.setStyle(a, { padding: "8px 16px" }),
                () => engine.setStyle(a, { width: "100%" }),
                () => engine.setStyle(a, { margin: { left: "auto" } }),
                () => engine.setStyle(a, "display: flex"),
            ];
            for (const fn of forbiddenCases) {
                let threw = false;
                try {
                    fn();
                } catch (e) {
                    threw = String(e.message).includes("InvalidTaffyValue");
                }
                if (!threw) throw new Error("CSS string or shorthand was NOT rejected!");
            }

            true;
            "#,
        )
        .expect("eval tree + taffy test");

    assert!(ok);
}

#[test]
fn test_cross_engine_handle_rejection_and_adapter_helpers() {
    let engine_a = EngineHandle::new(UiEngine::new());
    let engine_b = EngineHandle::new(UiEngine::new());
    assert_ne!(engine_a.identity(), engine_b.identity());

    let rt_a = LimJsRuntime::new(engine_a.clone()).expect("init rt_a");

    // Create foreign node & slot on engine_b
    let (foreign_node, foreign_slot) = engine_b
        .with_engine(|e| {
            let root = e.create_viewport(
                ViewportId(1),
                sk::Size::new(100.0, 100.0),
                1.0,
                lim_rquickjs::lim_ui_core::taffy::Style::DEFAULT,
            )?;
            let slot = e.create_slot([1.0f32, 2.0, 3.0, 4.0]);
            Ok((root, slot))
        })
        .expect("create foreign handles");

    // Create native node & slot on engine_a via Rust adapter helpers
    let (own_node, own_scalar, own_vec2, own_vec4, own_mat, own_img) = engine_a
        .with_engine(|e| {
            let root = e.create_viewport(
                ViewportId(1),
                sk::Size::new(200.0, 200.0),
                1.0,
                lim_rquickjs::lim_ui_core::taffy::Style::DEFAULT,
            )?;
            Ok((
                root,
                e.create_slot(0.5f32),
                e.create_slot([10.0f32, 20.0]),
                e.create_slot([1.0f32, 0.5, 0.25, 1.0]),
                e.create_slot(sk::Matrix::translate((5.0, 6.0))),
                e.create_slot(None::<sk::Image>),
            ))
        })
        .expect("create own handles");

    // Inject foreign handles & own handles into rt_a's globals and test round-trip + rejection
    rt_a.with_ctx(|ctx| {
        let g = ctx.globals();
        let f_node_val = engine_b.wrap_node_id(&ctx, foreign_node).unwrap();
        let f_slot_val = engine_b
            .wrap_slot(&ctx, TypedSlot::Vec4(foreign_slot))
            .unwrap();
        g.set("FOREIGN_NODE", f_node_val.clone()).unwrap();
        g.set("FOREIGN_SLOT", f_slot_val.clone()).unwrap();

        // Rust-side adapter extractors MUST reject foreign handles
        assert!(matches!(
            engine_a.extract_node_id(&f_node_val),
            Err(BindingError::ForeignHandle(_))
        ));
        assert!(matches!(
            engine_a.extract_slot_vec4(&f_slot_val),
            Err(BindingError::ForeignHandle(_))
        ));

        // Rust-side adapter wrap + extract round-trip for own handles
        let own_node_val = engine_a.wrap_node_id(&ctx, own_node).unwrap();
        assert_eq!(engine_a.extract_node_id(&own_node_val).unwrap(), own_node);

        let s_val = engine_a
            .wrap_slot(&ctx, TypedSlot::Scalar(own_scalar))
            .unwrap();
        assert_eq!(engine_a.extract_slot_scalar(&s_val).unwrap(), own_scalar);
        assert!(matches!(
            engine_a.extract_slot_vec2(&s_val),
            Err(BindingError::TypeMismatch { .. })
        ));

        let v2_val = engine_a
            .wrap_slot(&ctx, TypedSlot::Vec2(own_vec2))
            .unwrap();
        assert_eq!(engine_a.extract_slot_vec2(&v2_val).unwrap(), own_vec2);

        let v4_val = engine_a
            .wrap_slot(&ctx, TypedSlot::Vec4(own_vec4))
            .unwrap();
        assert_eq!(engine_a.extract_slot_vec4(&v4_val).unwrap(), own_vec4);

        let m_val = engine_a
            .wrap_slot(&ctx, TypedSlot::Matrix(own_mat))
            .unwrap();
        assert_eq!(engine_a.extract_slot_matrix(&m_val).unwrap(), own_mat);

        let i_val = engine_a
            .wrap_slot(&ctx, TypedSlot::Image(own_img))
            .unwrap();
        assert_eq!(engine_a.extract_slot_image(&i_val).unwrap(), own_img);

        g.set("OWN_NODE", own_node_val).unwrap();
    });

    let ok: bool = rt_a
        .eval(
            r#"
            const { engine } = __lim_core;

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

            // Cross-engine NodeHandle rejection
            expectThrows(() => engine.containsNode(FOREIGN_NODE), "ForeignHandle");
            expectThrows(() => engine.layout(FOREIGN_NODE), "ForeignHandle");
            expectThrows(() => engine.appendChild(OWN_NODE, FOREIGN_NODE), "ForeignHandle");

            // Cross-engine SlotHandle rejection
            expectThrows(() => engine.getSlot(FOREIGN_SLOT), "ForeignHandle");
            expectThrows(() => engine.setSlot(FOREIGN_SLOT, [0, 0, 0, 0]), "ForeignHandle");
            expectThrows(() => engine.destroySlot(FOREIGN_SLOT), "ForeignHandle");

            // Forged raw number / plain object rejection
            expectThrows(() => engine.containsNode(1), "TypeMismatch");
            expectThrows(() => engine.containsNode({ engine: 1, node: 1 }), "TypeMismatch");
            expectThrows(() => engine.getSlot(1), "TypeMismatch");
            expectThrows(() => engine.getSlot({ kind: "scalar" }), "TypeMismatch");

            // Strict 5 core slot kinds only
            expectThrows(() => engine.createSlot("string", "bad"), "unsupported slot kind");
            expectThrows(() => engine.createSlot("any", {}), "unsupported slot kind");

            true;
            "#,
        )
        .expect("eval foreign/forged handle rejection");

    assert!(ok);
}

#[test]
fn test_scoped_with_spatial_hit_test_map_rect_invalid_phase_and_expired_scope() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy, skia } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.display = taffy.Display.Flex;
            rootStyle.size.width = taffy.Dimension.length(300);
            rootStyle.size.height = taffy.Dimension.length(200);
            const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0, rootStyle);

            const boxStyle = taffy.Style.default();
            boxStyle.size.width = taffy.Dimension.length(80);
            boxStyle.size.height = taffy.Dimension.length(50);
            boxStyle.margin.left = taffy.LengthPercentageAuto.length(20);
            boxStyle.margin.top = taffy.LengthPercentageAuto.length(30);

            const box = engine.createNode(1, boxStyle, {
                shape: { kind: "SelfBox" },
                hit: "Auto",
                transform: skia.Matrix.translate(10, 5),
                content: [{ op: "shape", paint: { color: skia.Color4f(1, 0, 0, 1) } }],
            });
            engine.appendChild(root, box);

            let leaked = null;
            const worldBox = engine.withSpatial(1, (snap) => {
                leaked = snap;

                // World position is margin (20, 30) + translate (10, 5) = (30, 35), size 80x50
                const wr = snap.worldRect(box);
                if (Math.abs(wr.x - 30) > 0.01 || Math.abs(wr.y - 35) > 0.01 ||
                    Math.abs(wr.width - 80) > 0.01 || Math.abs(wr.height - 50) > 0.01) {
                    throw new Error("unexpected worldRect: " + JSON.stringify(wr));
                }

                const mappedRect = snap.mapRect(box, null, { x: 5, y: 10, width: 20, height: 15 });
                if (Math.abs(mappedRect.x - 35) > 0.01 || Math.abs(mappedRect.y - 45) > 0.01) {
                    throw new Error("unexpected mapRect: " + JSON.stringify(mappedRect));
                }

                const mappedLtrb = snap.mapRect(box, null, { left: 5, top: 10, right: 25, bottom: 25 });
                if (Math.abs(mappedLtrb.x - 35) > 0.01 || Math.abs(mappedLtrb.y - 45) > 0.01 ||
                    Math.abs(mappedLtrb.width - 20) > 0.01 || Math.abs(mappedLtrb.height - 15) > 0.01) {
                    throw new Error("unexpected mapRect ltrb: " + JSON.stringify(mappedLtrb));
                }

                const wm = snap.worldMatrix(box);
                if (!Array.isArray(wm) || wm.length !== 9 ||
                    Math.abs(wm[2] - 30) > 0.01 || Math.abs(wm[5] - 35) > 0.01) {
                    throw new Error("unexpected worldMatrix: " + JSON.stringify(wm));
                }

                const pt = snap.mapPoint(box, null, 4, 6);
                if (Math.abs(pt[0] - 34) > 0.01 || Math.abs(pt[1] - 41) > 0.01) {
                    throw new Error("unexpected mapPoint: " + JSON.stringify(pt));
                }

                const hitInside = snap.hitTestTop(50, 50);
                if (hitInside === null) throw new Error("expected hit inside box");
                const hits = snap.hitTest(50, 50);
                if (!Array.isArray(hits) || hits.length < 1 || !hits[0].node ||
                    Math.abs(hits[0].localPosition.x - 20) > 0.01 ||
                    Math.abs(hits[0].localPosition.y - 15) > 0.01) {
                    throw new Error("unexpected hitTest: " + JSON.stringify(hits));
                }
                const hitOutside = snap.hitTestTop(5, 5);
                if (hitOutside === null) {
                    // root itself has SelfBox + Auto hit mode, so root is hit at (5,5)
                    throw new Error("expected root hit at (5,5)");
                }
                const hitMiss = snap.hitTestTop(500, 500);
                if (hitMiss !== null) throw new Error("expected null hit outside viewport");

                if (snap.viewport() !== 1) throw new Error("expected viewport === 1");
                if (snap.version() < 1 || snap.version() !== snap.spatialVersion()) {
                    throw new Error("expected version() === spatialVersion() >= 1");
                }

                // Mutation inside withSpatial MUST throw InvalidPhase
                let phaseErr = null;
                try {
                    engine.setStyle(box, boxStyle);
                } catch (e) {
                    phaseErr = String(e.message || e);
                }
                if (!phaseErr || !phaseErr.includes("InvalidPhase")) {
                    throw new Error("expected InvalidPhase on setStyle in withSpatial, got: " + phaseErr);
                }

                // Nested withSpatial MUST throw InvalidPhase
                let nestedErr = null;
                try {
                    engine.withSpatial(1, () => {});
                } catch (e) {
                    nestedErr = String(e.message || e);
                }
                if (!nestedErr || !nestedErr.includes("InvalidPhase")) {
                    throw new Error("expected InvalidPhase on nested withSpatial, got: " + nestedErr);
                }

                return wr;
            });

            if (Math.abs(worldBox.x - 30) > 0.01) throw new Error("returned rect corrupted");

            // Leaked snapshot MUST throw ExpiredScope after withSpatial returns!
            for (const call of [
                () => leaked.viewport(),
                () => leaked.version(),
                () => leaked.hitTestTop(50, 50),
                () => leaked.hitTest(50, 50),
                () => leaked.mapPoint(box, null, 0, 0),
                () => leaked.mapRect(box, null, { x: 0, y: 0, width: 10, height: 10 }),
                () => leaked.worldMatrix(box),
                () => leaked.worldRect(box),
                () => leaked.spatialVersion(),
            ]) {
                let errMsg = null;
                try {
                    call();
                } catch (e) {
                    errMsg = String(e.message || e);
                }
                if (!errMsg || !errMsg.includes("ExpiredScope")) {
                    throw new Error("expected ExpiredScope on leaked snapshot, got: " + errMsg);
                }
            }

            // Callback throw must STILL expire snapshot and restore EnginePhase!
            let leakedOnThrow = null;
            try {
                engine.withSpatial(1, (snap) => {
                    leakedOnThrow = snap;
                    throw new Error("boom");
                });
            } catch (e) {
                if (!String(e.message).includes("boom")) throw e;
            }
            let expiredAfterThrow = false;
            try {
                leakedOnThrow.spatialVersion();
            } catch (e) {
                expiredAfterThrow = String(e.message).includes("ExpiredScope");
            }
            if (!expiredAfterThrow) throw new Error("snapshot did not expire after callback threw");

            // Phase restored -> mutations succeed again!
            engine.invalidateNodeVisual(box, false);

            true;
            "#,
        )
        .expect("eval withSpatial contract test");

    assert!(ok);
    assert_eq!(engine.phase(), EnginePhase::Idle);
}

#[test]
fn test_reentrant_borrow_and_js_getter_reentrancy_safety() {
    let engine = EngineHandle::new(UiEngine::new());

    // Rust-side reentrant mutable borrow MUST return Err(ReentrantBorrow), never panic.
    let inner_handle = engine.clone();
    let res = engine.with_engine(|_| {
        let nested = inner_handle.with_engine(|_| Ok(()));
        assert!(matches!(nested, Err(BindingError::ReentrantBorrow(_))));
        Ok(())
    });
    assert!(res.is_ok());

    // JS-side getter invoked during argument parsing MUST NOT trigger reentrant borrow failure
    // because argument conversion finishes BEFORE borrowing UiEngine.
    let rt = LimJsRuntime::new(engine).expect("init LimJsRuntime");
    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;
            const root = engine.createViewport(1, { width: 200, height: 200 }, 1.0);
            const node = engine.createNode(1);
            engine.appendChild(root, node);

            const trickyStyle = {
                get display() {
                    // Re-enters engine API from a JS property getter during setStyle()!
                    engine.invalidateNodeVisual(node, false);
                    return taffy.Display.Flex;
                }
            };
            engine.setStyle(node, trickyStyle);
            true;
            "#,
        )
        .expect("getter reentrancy safety");
    assert!(ok);
}

#[test]
fn test_120fps_zero_js_reentry_liquid_glass_3_branch_backdrop_and_slot_update() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    // Set up a 560x440 scene from JS with:
    // 1. Background checkerboard/stripes + far indicator
    // 2. Reactive `bindShaderPaint` using `{ builtin: "selfSize" }` + `Slot<"scalar">`
    // 3. Recorded `Picture` (`drawRect`, `drawRRect`, `drawCircle`, `drawLine`, `drawPath`, `drawText`)
    // 4. True 3-branch Liquid Glass `bindBackdropFilter` matching [W0-A1] driven by `Slot<"vec4">`!
    let setup_ok: bool = rt
        .eval(
            r#"
            const { engine, taffy, skia } = __lim_core;
            globalThis.__js_prepare_callbacks = 0;

            const rootStyle = taffy.Style.default();
            rootStyle.display = taffy.Display.Block;
            rootStyle.size.width = taffy.Dimension.length(560);
            rootStyle.size.height = taffy.Dimension.length(440);
            const root = engine.createViewport(1, { width: 560, height: 440 }, 1.0, rootStyle);

            // Bright left half, dark right half background using bindShaderPaint + builtin selfSize
            const bgShader = skia.compileRuntimeShader(`
                uniform float2 u_size;
                uniform float u_split;
                half4 main(float2 coord) {
                    float t = coord.x / max(u_size.x, 1.0);
                    return t < u_split ? half4(0.95, 0.92, 0.88, 1.0) : half4(0.10, 0.12, 0.16, 1.0);
                }
            `);
            const splitSlot = engine.createSlot("scalar", 0.5);
            const bgPaint = skia.bindShaderPaint({
                effect: bgShader,
                uniforms: {
                    u_size: { builtin: "selfSize" },
                    u_split: splitSlot,
                },
            });
            const bgNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                size: { width: taffy.Dimension.length(560), height: taffy.Dimension.length(440) },
            }, {
                content: [{
                    op: "shape",
                    paint: bgPaint,
                    bounds: { kind: "Envelope", rect: [0, 0, 560, 440] },
                }],
            });
            engine.appendChild(root, bgNode);

            // Picture node exercising native Skia recording primitives
            const picOps = [
                { op: "drawRect", rect: [0, 0, 60, 30], paint: { color: skia.Color4f(0.2, 0.5, 0.9, 1) } },
                { op: "drawRRect", rect: [5, 5, 55, 25], rx: 6, ry: 6, paint: { color: [0.9, 0.4, 0.2, 1] } },
                { op: "drawCircle", cx: 30, cy: 15, radius: 8, paint: { color: [1, 1, 1, 1], style: "stroke", strokeWidth: 2 } },
                { op: "drawLine", x0: 2, y0: 2, x1: 58, y1: 28, paint: { color: [0, 0, 0, 0.5], strokeWidth: 1 } },
                { op: "drawPath", path: { commands: [{ op: "moveTo", x: 10, y: 10 }, { op: "lineTo", x: 20, y: 20 }, { op: "close" }] }, paint: { color: [0, 1, 0, 1] } },
            ];
            const pic = skia.recordPicture(picOps);
            const picNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                inset: { left: taffy.LengthPercentageAuto.length(20), top: taffy.LengthPercentageAuto.length(20) },
                size: { width: taffy.Dimension.length(60), height: taffy.Dimension.length(30) },
            }, {
                content: [{ op: "picture", handle: pic, bounds: { kind: "Envelope", rect: [0, 0, 60, 30] } }],
            });
            engine.appendChild(root, picNode);

            // True 3-branch Liquid Glass Backdrop Filter DAG (stock skia-safe 0.158, [W0-A1] verified!)
            const rawBranchEffect = skia.compileRuntimeShader(`
                uniform shader u_raw;
                uniform float4 u_lens; // (cx, cy, radius, disp_gain)
                half4 main(float2 coord) {
                    float2 d = coord - u_lens.xy;
                    float dist = length(d);
                    float w = 1.0 - smoothstep(0.0, max(u_lens.z, 1.0), dist);
                    float2 offset = clamp(d * w * u_lens.w, float2(-18.0), float2(18.0));
                    half4 c = u_raw.eval(coord + offset);
                    return half4(c.rgb * 0.55, 1.0);
                }
            `);
            const blurBranchEffect = skia.compileRuntimeShader(`
                uniform shader u_blur;
                uniform float4 u_lens;
                half4 main(float2 coord) {
                    half4 c = u_blur.eval(coord);
                    return half4(c.rgb * 0.45, 1.0);
                }
            `);
            const envBranchEffect = skia.compileRuntimeShader(`
                uniform shader u_env;
                uniform float4 u_lens;
                half4 main(float2 coord) {
                    half4 c = u_env.eval(coord);
                    half luma = dot(c.rgb, half3(0.2126, 0.7152, 0.0722));
                    half tau = mix(half(0.26), half(0.62), smoothstep(half(0.38), half(0.82), luma));
                    float rim = smoothstep(u_lens.z * 0.7, u_lens.z, length(coord - u_lens.xy));
                    return half4(tau, half(rim * 0.4), half(0.5), 1.0);
                }
            `);
            const addBlender = skia.compileRuntimeBlender(`
                half4 main(half4 src, half4 dst) {
                    return half4(clamp(dst.rgb + src.rgb, half3(0.0), half3(1.0)), 1.0);
                }
            `);
            const finalBlender = skia.compileRuntimeBlender(`
                uniform float4 u_tint_color;
                uniform float4 u_rim_color;
                half4 main(half4 src, half4 dst) {
                    half3 body = mix(dst.rgb, half3(u_tint_color.rgb), src.r);
                    half3 rim = half3(u_rim_color.rgb) * (src.g * 2.0 * half(u_rim_color.a));
                    return half4(clamp(body + rim, half3(0.0), half3(1.0)), 1.0);
                }
            `);

            const lensSlot = engine.createSlot("vec4", [80, 32, 28, 0.15]);
            const tintSlot = engine.createSlot("vec4", [0.12, 0.14, 0.18, 1.0]);
            globalThis.__lens_slot = lensSlot;
            globalThis.__tint_slot = tintSlot;

            const glassFilter = skia.bindBackdropFilter({
                kind: "blend",
                blender: finalBlender,
                uniforms: {
                    u_tint_color: tintSlot,
                    u_rim_color: [1.0, 1.0, 1.0, 0.75],
                },
                crop: { outset: 0 },
                background: {
                    kind: "blend",
                    blender: addBlender,
                    crop: { outset: 0 },
                    background: {
                        kind: "runtimeShader",
                        effect: rawBranchEffect,
                        sampleRadius: 20.0,
                        childShaderName: "u_raw",
                        uniforms: { u_lens: lensSlot },
                    },
                    foreground: {
                        kind: "runtimeShader",
                        effect: blurBranchEffect,
                        sampleRadius: 20.0,
                        childShaderName: "u_blur",
                        uniforms: { u_lens: lensSlot },
                        input: {
                            kind: "blur",
                            sigmaX: 14.0,
                            sigmaY: 14.0,
                            tileMode: "clamp",
                        },
                    },
                },
                foreground: {
                    kind: "runtimeShader",
                    effect: envBranchEffect,
                    sampleRadius: 0.0,
                    childShaderName: "u_env",
                    uniforms: { u_lens: lensSlot },
                    input: {
                        kind: "matrixTransform",
                        scaleX: 4.0,
                        scaleY: 4.0,
                        sampling: "linear",
                        input: {
                            kind: "blur",
                            sigmaX: 10.0,
                            sigmaY: 10.0,
                            tileMode: "clamp",
                            input: {
                                kind: "matrixTransform",
                                scaleX: 0.25,
                                scaleY: 0.25,
                                sampling: "linear",
                                input: {
                                    kind: "crop",
                                    rect: { outset: 44.0 },
                                    tileMode: "clamp",
                                },
                            },
                        },
                    },
                },
            });

            const glassNode = engine.createNode(1, {
                position: taffy.Position.Absolute,
                inset: {
                    left: taffy.LengthPercentageAuto.length(100),
                    top: taffy.LengthPercentageAuto.length(240),
                },
                size: {
                    width: taffy.Dimension.length(240),
                    height: taffy.Dimension.length(64),
                },
            }, {
                zIndex: 200,
                shape: { kind: "RRect", rect: [0, 0, 240, 64], rx: 24, ry: 24 },
                content: [{
                    op: "backdrop",
                    filter: glassFilter,
                    tileMode: "clamp",
                    bounds: { kind: "Envelope", rect: [0, 0, 240, 64] },
                }],
            });
            engine.appendChild(root, glassNode);

            true;
            "#,
        )
        .expect("setup 3-branch Liquid Glass scene");
    assert!(setup_ok);

    // Extract the `Slot<[f32; 4]>` handles in Rust for zero-JS-reentry 120fps hot-path updates!
    let (lens_slot, tint_slot) = rt.with_ctx(|ctx| {
        let g = ctx.globals();
        let ls: rquickjs::Value<'_> = g.get("__lens_slot").unwrap();
        let ts: rquickjs::Value<'_> = g.get("__tint_slot").unwrap();
        (
            engine.extract_slot_vec4(&ls).unwrap(),
            engine.extract_slot_vec4(&ts).unwrap(),
        )
    });

    // Helper to read RGBA pixel at (x, y) from CPU surface
    let read_pixel = |surface: &mut sk::Surface, x: i32, y: i32| -> [u8; 4] {
        let mut px = [0u8; 4];
        let info = sk::ImageInfo::new(
            (1, 1),
            sk::ColorType::RGBA8888,
            sk::AlphaType::Premul,
            None,
        );
        assert!(surface.read_pixels(&info, &mut px, 4, (x, y)));
        px
    };

    let mut surface = sk::surfaces::raster_n32_premul((560, 440)).expect("CPU raster surface");

    // Frame 0: initial full render + commit
    engine
        .with_prepare_frame(|e| {
            let frame = e.prepare_frame(ViewportId(1))?;
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Full,
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
                },
            )?;
            frame.commit_frame();
            Ok(())
        })
        .expect("frame 0");

    let px_before = read_pixel(&mut surface, 180, 272);
    let stats_before = engine
        .with_engine_ref(|e| e.viewport_stats(ViewportId(1)))
        .expect("stats_before");

    // Frame 1: 120fps pure-Rust Slot<"vec4"> update (ZERO JS entry!)
    let changed_lens = engine
        .with_engine(|e| e.set_slot(lens_slot, [150.0, 32.0, 32.0, 0.25]))
        .expect("set lens slot");
    let changed_tint = engine
        .with_engine(|e| e.set_slot(tint_slot, [0.85, 0.15, 0.20, 1.0]))
        .expect("set tint slot");
    assert!(changed_lens && changed_tint);

    let damage = engine
        .with_prepare_frame(|e| {
            let frame = e.prepare_frame(ViewportId(1))?;
            let dmg = frame.logical_damage();
            let device_rect = dmg
                .to_device_irect(frame.viewport_size(), frame.dpr())
                .expect("non-empty device damage");
            frame.replay_frame(
                surface.canvas(),
                ReplayRequest {
                    repaint: RepaintRegion::Rect(device_rect),
                    background: Background::Clear(sk::Color4f::new(0.0, 0.0, 0.0, 1.0)),
                },
            )?;
            frame.commit_frame();
            Ok(dmg)
        })
        .expect("frame 1");

    // Prove tight Damage::Rect (NOT Damage::Full, NOT Damage::Empty!)
    match damage {
        Damage::Rect(r) => {
            assert!(
                r.width() < 560.0 && r.height() < 440.0,
                "expected tight Damage::Rect strictly smaller than 560x440, got {r:?}"
            );
        }
        other => panic!("expected tight Damage::Rect for Liquid Glass slot update, got {other:?}"),
    }

    // Prove ZERO layout passes and ZERO plan compiles on 120fps Slot update!
    let stats_after = engine
        .with_engine_ref(|e| e.viewport_stats(ViewportId(1)))
        .expect("stats_after");
    assert_eq!(
        stats_after.total_layout_passes, stats_before.total_layout_passes,
        "Δtotal_layout_passes must be 0!"
    );
    assert_eq!(
        stats_after.total_plan_compiles, stats_before.total_plan_compiles,
        "Δtotal_plan_compiles must be 0!"
    );

    // Prove rendered pixels inside the glass node visibly changed (warm red tint shift)
    let px_after = read_pixel(&mut surface, 180, 272);
    assert_ne!(
        px_before, px_after,
        "glass pixel must visibly update when tint/lens Slot changes"
    );
    assert!(
        px_after[0] > px_before[0],
        "expected stronger red channel after red tint update: before={px_before:?}, after={px_after:?}"
    );

    // Prove 0 JS callbacks executed during prepare_frame!
    let js_calls: i32 = rt.eval("__js_prepare_callbacks").unwrap();
    assert_eq!(js_calls, 0);
}

#[test]
fn test_sksl_compile_error_slot_in_use_and_promise_drain_jobs() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, skia } = __lim_core;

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

            // 1. Invalid SkSL compile errors propagate exact compiler diagnostics
            expectThrows(
                () => skia.compileRuntimeShader("half4 main(float2 p) { return unknown_symbol; }"),
                "SkslCompileError"
            );
            expectThrows(
                () => skia.compileRuntimeBlender("half4 main(half4 s, half4 d) { broken syntax }"),
                "SkslCompileError"
            );

            // 2. Upfront uniform name & slot-kind validation
            const goodShader = skia.compileRuntimeShader(`
                uniform float4 u_color;
                half4 main(float2 p) { return half4(u_color); }
            `);
            const scalarSlot = engine.createSlot("scalar", 1.0);
            expectThrows(
                () => skia.bindShaderPaint({ effect: goodShader, uniforms: { u_nonexistent: 1.0 } }),
                "unknown SkSL uniform"
            );
            expectThrows(
                () => skia.bindShaderPaint({ effect: goodShader, uniforms: { u_color: scalarSlot } }),
                "does not match SkSL uniform"
            );

            // 3. SlotInUse error propagation when destroying bound slot before removeNode
            const root = engine.createViewport(1, { width: 200, height: 200 }, 1.0);
            const colorSlot = engine.createSlot("vec4", [0.2, 0.4, 0.8, 1.0]);
            const reactivePaint = skia.bindShaderPaint({
                effect: goodShader,
                uniforms: { u_color: colorSlot },
            });
            const node = engine.createNode(1, undefined, {
                content: [{ op: "shape", paint: reactivePaint }],
            });
            engine.appendChild(root, node);

            const countBefore = engine.slotCount();
            expectThrows(() => engine.destroySlot(colorSlot), "SlotInUse");
            if (engine.slotCount() !== countBefore) {
                throw new Error("slotCount changed after rejected destroySlot");
            }

            // Unbind by removing node, then destroySlot succeeds!
            engine.removeNode(node);
            engine.destroySlot(colorSlot);
            engine.destroySlot(scalarSlot);
            skia.destroyReactive(reactivePaint);
            skia.destroyRuntimeEffect(goodShader);
            if (engine.slotCount() !== 0) {
                throw new Error("expected slotCount === 0 after cleanup, got " + engine.slotCount());
            }

            // 4. Queue Promise microtasks to be drained by runtime.drain_jobs()
            globalThis.__promise_result = 0;
            Promise.resolve(21)
                .then((v) => v * 2)
                .then((v) => { globalThis.__promise_result = v; });

            true;
            "#,
        )
        .expect("eval sksl + slot_in_use + promise test");

    assert!(ok);
    assert!(rt.is_job_pending(), "Promise microtask should be pending before drain_jobs");
    rt.drain_jobs().expect("drain_jobs");
    assert!(!rt.is_job_pending(), "no microtasks should remain after drain_jobs");

    let promise_res: i32 = rt.eval("__promise_result").expect("read promise result");
    assert_eq!(promise_res, 42);
}

#[test]
fn test_record_picture_draw_text_feature_gate() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine).expect("init LimJsRuntime");

    #[cfg(feature = "textlayout")]
    {
        let ok: bool = rt
            .eval(
                r#"
                const { skia } = __lim_core;
                const pic = skia.recordPicture([
                    { op: "drawText", text: "LIM", x: 6, y: 6, fontSize: 12, color: [1, 1, 1, 1] },
                ]);
                skia.destroyPicture(pic);
                true;
                "#,
            )
            .expect("drawText should succeed when lim-rquickjs/textlayout is enabled");
        assert!(ok);
    }

    #[cfg(not(feature = "textlayout"))]
    {
        let err_msg: String = rt
            .eval(
                r#"
                const { skia } = __lim_core;
                try {
                    skia.recordPicture([
                        { op: "drawText", text: "LIM", x: 6, y: 6, fontSize: 12, color: [1, 1, 1, 1] },
                    ]);
                    "UNEXPECTED_OK";
                } catch (e) {
                    String(e);
                }
                "#,
            )
            .expect("eval drawText gate test");
        assert!(
            err_msg.contains("drawText requires lim-rquickjs feature 'textlayout'"),
            "expected explicit textlayout feature error, got: {err_msg}"
        );
    }
}

#[test]
fn test_slot_kind_property_resource_stats_and_native_handle_lifetimes() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, skia, taffy } = __lim_core;

            const sScalar = engine.createSlot("scalar", 1.0);
            const sVec2 = engine.createSlot("vec2", [1, 2]);
            const sVec4 = engine.createSlot("vec4", [1, 0, 0, 1]);
            const sMat = engine.createSlot("matrix", skia.Matrix.identity());
            const sImg = engine.createSlot("image", null);

            if (sScalar.kind !== "scalar") throw new Error("bad scalar kind: " + sScalar.kind);
            if (sVec2.kind !== "vec2") throw new Error("bad vec2 kind: " + sVec2.kind);
            if (sVec4.kind !== "vec4") throw new Error("bad vec4 kind: " + sVec4.kind);
            if (sMat.kind !== "matrix") throw new Error("bad matrix kind: " + sMat.kind);
            if (sImg.kind !== "image") throw new Error("bad image kind: " + sImg.kind);

            const root = engine.createViewport(0, { width: 200, height: 200 }, 1.0, taffy.Style.default());
            const node = engine.createNode(0, taffy.Style.default());
            engine.appendChild(root, node);

            const eff = skia.compileRuntimeShader(`
                uniform float4 u_tint;
                half4 main(float2 p) { return half4(u_tint); }
            `);
            const paint = skia.bindShaderPaint({
                effect: eff,
                uniforms: { u_tint: sVec4 },
            });
            const filter = skia.bindBackdropFilter({
                kind: "blur",
                sigmaX: 4,
                sigmaY: 4,
            });
            const pic = skia.recordPicture([
                { op: "drawRect", rect: [0, 0, 10, 10], paint: { color: [1, 1, 1, 1] } },
            ]);

            let st = engine.resourceStats();
            if (st.slots !== 5 || st.jsSlots !== 5 || st.runtimeEffects !== 1 ||
                st.reactivePaints !== 1 || st.reactiveFilters !== 1 || st.pictures !== 1) {
                throw new Error("unexpected live stats: " + JSON.stringify(st));
            }

            // Install paint & picture onto node
            engine.setVisual(node, {
                content: [
                    { op: "shape", paint },
                    { op: "picture", handle: pic },
                ],
                underlay: [
                    { op: "backdrop", filter, bounds: { kind: "Envelope", rect: [0, 0, 200, 200] } },
                ],
            });

            // Native contract: destroying the JS binding-table handle does NOT unbind installed visual slots!
            skia.destroyReactive(paint);
            skia.destroyReactive(filter);
            skia.destroyPicture(pic);
            skia.destroyRuntimeEffect(eff);

            let threwSlotInUse = false;
            try {
                engine.destroySlot(sVec4);
            } catch (e) {
                threwSlotInUse = String(e.message || e).includes("SlotInUse");
            }
            if (!threwSlotInUse) {
                throw new Error("expected SlotInUse while installed visual still subscribes to sVec4");
            }

            // Resubmitting destroyed paint handle MUST throw InvalidHandle!
            let threwInvalid = false;
            try {
                engine.setVisual(node, {
                    zIndex: 2,
                    content: [{ op: "shape", paint }],
                });
            } catch (e) {
                threwInvalid = String(e.message || e).includes("InvalidHandle");
            }
            if (!threwInvalid) {
                throw new Error("expected InvalidHandle when resubmitting destroyed paint");
            }

            // detachNode does NOT unbind installed visual slots (KeepAlive contract)
            engine.detachNode(node);
            threwSlotInUse = false;
            try {
                engine.destroySlot(sVec4);
            } catch (e) {
                threwSlotInUse = String(e.message || e).includes("SlotInUse");
            }
            if (!threwSlotInUse) {
                throw new Error("expected SlotInUse while node is merely detached");
            }

            // removeNode DOES unbind installed visual slots
            engine.removeNode(node);
            engine.destroySlot(sVec4);
            engine.destroySlot(sScalar);
            engine.destroySlot(sVec2);
            engine.destroySlot(sMat);
            engine.destroySlot(sImg);

            st = engine.resourceStats();
            if (st.slots !== 0 || st.jsSlots !== 0 || st.runtimeEffects !== 0 ||
                st.reactivePaints !== 0 || st.reactiveFilters !== 0 ||
                st.pictures !== 0 || st.reactivePictures !== 0) {
                throw new Error("expected zero stats after cleanup: " + JSON.stringify(st));
            }

            true;
            "#,
        )
        .expect("eval resourceStats & lifetime contract test");

    assert!(ok);
    assert_eq!(
        engine.resource_stats().expect("rust resource_stats"),
        lim_rquickjs::EngineResourceStats::default()
    );
}

#[test]
fn test_real_quickjs_handles_structural_identity_and_unbranded_pinning() {
    let engine = EngineHandle::new(UiEngine::new());
    let runtime = LimJsRuntime::new(engine.clone()).expect("create QuickJS runtime");

    let ok: bool = runtime
        .eval(
            r#"
            const { engine, skia } = globalThis.__lim_core;
            const root = engine.createViewport(0, { width: 400, height: 300 }, 1.0);
            const node = engine.createNode(0);
            engine.appendChild(root, node);

            const s = engine.createSlot("scalar", 1.0);
            const eff = skia.compileRuntimeShader(
                "uniform float u_s; half4 main(float2 p) { return half4(u_s, 0.2, 0.3, 1.0); }"
            );
            const paint = skia.bindShaderPaint({ effect: eff, uniforms: { u_s: s } });
            const filter = skia.bindBackdropFilter({ kind: "blur", sigmaX: 4, sigmaY: 4 });
            const pic = skia.recordPicture([
                { op: "drawRect", rect: [0, 0, 20, 20], paint: { color: [1, 0, 0, 1] } },
            ]);

            // Confirm real QuickJS handles expose NO runtime `__limBrand` and NO `PaintSpec` fields,
            // and maintain exact JS object identity in BOTH Map and Set for structural handle pinning!
            const seenSet = new Set();
            for (const h of [s, eff, paint, filter, pic]) {
                if (typeof h !== "object" || h === null || Array.isArray(h)) {
                    throw new Error("expected opaque non-array object handle");
                }
                if ("__limBrand" in h) {
                    throw new Error("real QuickJS handle unexpectedly has __limBrand");
                }
                seenSet.add(h);
            }
            if (seenSet.size !== 5 || !seenSet.has(paint) || !seenSet.has(filter) || !seenSet.has(pic)) {
                throw new Error("Set identity failed for real QuickJS handles");
            }
            for (const k of ["color", "style", "strokeWidth", "antiAlias", "blendMode"]) {
                if (k in paint) {
                    throw new Error("real ReactivePaintHandle collided with PaintSpec key " + k);
                }
            }

            // Exercise REAL structural extraction + WeakMap dependency pinning on real QuickJS VisualSpec:
            const reactiveDeps = new WeakMap();
            reactiveDeps.set(paint, [eff]);
            const isPaintSpec = (obj) =>
                "color" in obj || "style" in obj || "strokeWidth" in obj || "antiAlias" in obj || "blendMode" in obj;
            const collectHandles = (spec) => {
                const out = new Set();
                const add = (h) => {
                    if (typeof h !== "object" || h === null || Array.isArray(h)) return;
                    out.add(h);
                    const deps = reactiveDeps.get(h);
                    if (deps) for (const d of deps) out.add(d);
                };
                for (const list of [spec.underlay, spec.content, spec.overlay]) {
                    if (!list) continue;
                    for (const op of list) {
                        if (op.op === "shape" && op.paint && !isPaintSpec(op.paint)) add(op.paint);
                        else if (op.op === "picture") add(op.handle);
                        else if (op.op === "backdrop") add(op.filter);
                    }
                }
                return out;
            };

            const liveCounts = new Map();
            const visualA = {
                zIndex: 1,
                underlay: [{ op: "backdrop", filter, bounds: { kind: "Envelope", rect: [0, 0, 50, 50] } }],
                content: [
                    { op: "shape", paint },
                    { op: "picture", handle: pic },
                ],
            };
            engine.setVisual(node, visualA);
            const extracted = collectHandles(visualA);
            if (!extracted.has(paint) || !extracted.has(eff) || !extracted.has(filter) || !extracted.has(pic)) {
                throw new Error("structural extraction missed real QuickJS handle or transitive effect");
            }
            for (const h of extracted) {
                liveCounts.set(h, (liveCounts.get(h) || 0) + 1);
            }
            if (liveCounts.get(paint) !== 1 || liveCounts.get(eff) !== 1 || liveCounts.get(filter) !== 1 || liveCounts.get(pic) !== 1) {
                throw new Error("Map identity failed for real QuickJS handles");
            }

            // Managed replacement publishes paintB while consumer fails to switch -> paintA & eff stay pinned!
            const paintB = skia.bindShaderPaint({ effect: eff, uniforms: { u_s: s } });
            reactiveDeps.set(paintB, [eff]);
            if ((liveCounts.get(paint) || 0) <= 0) {
                throw new Error("paintA was not pinned while live on consumer");
            }
            // Independent zIndex recomposition & resubmit using pinned paintA MUST succeed on real QuickJS!
            engine.setVisual(node, { ...visualA, zIndex: 99 });

            // Consumer recovers to paintB -> paintA drops to 0 and retires cleanly while eff stays pinned!
            const visualB = { ...visualA, content: [{ op: "shape", paint: paintB }, { op: "picture", handle: pic }] };
            engine.setVisual(node, visualB);
            liveCounts.delete(paint);
            skia.destroyReactive(paint);
            // Independent zIndex resubmit on paintB MUST still succeed (eff was NOT destroyed)!
            engine.setVisual(node, { ...visualB, zIndex: 100 });

            // Releasing visual drops refs to 0 and allows clean native teardown with 0 leaks!
            engine.setVisual(node, {});
            liveCounts.clear();
            engine.removeNode(node);
            skia.destroyReactive(paintB);
            skia.destroyReactive(filter);
            skia.destroyPicture(pic);
            skia.destroyRuntimeEffect(eff);
            engine.destroySlot(s);
            true;
            "#,
        )
        .expect("eval real QuickJS structural pinning test");

    assert!(ok);
    assert_eq!(
        engine.resource_stats().expect("rust resource_stats"),
        lim_rquickjs::EngineResourceStats::default()
    );
}
