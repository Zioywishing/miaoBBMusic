use std::cell::RefCell;
use std::rc::Rc;

use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId};
use lim_rquickjs::{EngineHandle, LimJsRuntime};
use lim_text_rquickjs::TextAdapterStore;

#[test]
fn text_adapter_bind_update_destroy_and_errors() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.display = taffy.Display.Flex;
            rootStyle.flexDirection = taffy.FlexDirection.Column;
            rootStyle.size.width = taffy.Dimension.length(300);
            rootStyle.size.height = taffy.Dimension.length(200);
            const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0, rootStyle);

            const node = engine.createNode(1, taffy.Style.default());
            engine.appendChild(root, node);
            const revSlot = engine.createSlot('scalar', 0);

            const bound = __lim_text.bindParagraph(
                node,
                {
                    text: "Hello VERRE 液态玻璃排版测试",
                    fontSize: 20,
                    color: [1, 1, 1, 1],
                    lineHeight: 1.4,
                    weight: 600,
                    letterSpacing: 0.5,
                    maxLines: 3,
                    align: 'center',
                    maxWidth: 240,
                },
                revSlot
            );
            if (typeof bound.id !== 'number' || bound.id < 1) {
                throw new Error("expected positive paragraph id");
            }
            if (!(bound.width > 0 && bound.height > 0)) {
                throw new Error("expected positive measured dimensions");
            }
            if (engine.getSlot(revSlot) !== 1) {
                throw new Error("expected initial revision 1 in slot");
            }

            // Use returned PictureHandle in a VisualSpec DrawOp::Picture!
            engine.setVisual(node, {
                content: [{ op: 'picture', handle: bound.picture }],
            });

            engine.withSpatial(1, () => {});
            const layout1 = engine.layout(node);
            if (!(layout1.width > 0 && layout1.height > 0)) {
                throw new Error("expected non-zero Taffy custom layout size");
            }

            // Update paragraph text -> increments revision slot and returns fresh PictureHandle.
            const updated = __lim_text.updateParagraph(
                bound.id,
                node,
                {
                    text: "Updated multi-line paragraph with significantly longer content for wrapping validation.",
                    fontSize: 20,
                    color: [0.8, 0.9, 1.0, 1.0],
                    maxWidth: 160,
                    align: 'left',
                },
                revSlot
            );
            if (engine.getSlot(revSlot) !== 2) {
                throw new Error("expected revision 2 in slot after updateParagraph");
            }
            if (!(updated.width > 0 && updated.height > bound.height)) {
                throw new Error("expected taller wrapped height after update");
            }
            engine.setVisual(node, {
                content: [{ op: 'picture', handle: updated.picture }],
            });

            // Reject invalid font bytes explicitly
            let badFontThrew = false;
            try {
                __lim_text.registerFontData(new Uint8Array([1, 2, 3, 4]));
            } catch (e) {
                badFontThrew = String(e.message).includes("TextError");
            }
            if (!badFontThrew) throw new Error("expected invalid font bytes to throw");

            // Reject invalid align explicitly
            let badAlignThrew = false;
            try {
                __lim_text.bindParagraph(node, {
                    text: "bad",
                    fontSize: 16,
                    color: [1, 1, 1, 1],
                    align: 'justify',
                });
            } catch (e) {
                badAlignThrew = String(e.message).includes("InvalidSpec");
            }
            if (!badAlignThrew) throw new Error("expected invalid align to throw");

            // Destroy paragraph and clear CustomLayout cleanly
            __lim_text.destroyParagraph(bound.id, node);

            // Updating destroyed paragraph must throw explicitly
            let staleUpdateThrew = false;
            try {
                __lim_text.updateParagraph(bound.id, node, {
                    text: "stale",
                    fontSize: 16,
                    color: [1, 1, 1, 1],
                });
            } catch (e) {
                staleUpdateThrew = String(e.message).includes("InvalidHandle");
            }
            if (!staleUpdateThrew) throw new Error("expected destroyed paragraph update to throw");

            true;
            "#,
        )
        .expect("eval text adapter test");

    assert!(ok);
    assert!(store.borrow().is_empty());

    // Confirm engine can still prepare_frame cleanly after destroyParagraph cleared custom layout
    engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            Ok(())
        })
        .expect("prepare_frame after destroy");
}

#[test]
fn text_adapter_rust_font_registration_rejects_invalid_bytes() {
    let mut store = TextAdapterStore::new();
    assert!(store.register_font_bytes(&[]).is_err());
    assert!(store.register_font_bytes(&[0u8; 16]).is_err());
}

#[test]
fn text_adapter_editing_geometry_and_single_line_end_to_end() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            // Narrow 100px viewport to verify singleLine: true NEVER wraps even when container is narrow!
            const rootStyle = taffy.Style.default();
            rootStyle.display = taffy.Display.Flex;
            rootStyle.flexDirection = taffy.FlexDirection.Column;
            rootStyle.size.width = taffy.Dimension.length(100);
            rootStyle.size.height = taffy.Dimension.length(200);
            const root = engine.createViewport(1, { width: 100, height: 200 }, 1.0, rootStyle);

            const node = engine.createNode(1, taffy.Style.default());
            engine.appendChild(root, node);

            // 1. Mixed ASCII + CJK + 4-byte Emoji ("A棱😀B", JS string length === 5 UTF-16 code units!)
            const mixedText = "A棱😀B";
            if (mixedText.length !== 5) throw new Error("JS string UTF-16 length sanity check");

            const mixed = __lim_text.bindParagraph(node, {
                text: mixedText,
                fontSize: 22,
                color: [1, 1, 1, 1],
                singleLine: true,
                maxWidth: 40, // must be overridden to unbounded by singleLine: true
            });

            const wMixed = __lim_text.measureWidth(mixed.id);
            if (!(wMixed > 0)) throw new Error("measureWidth must be > 0");

            const c0 = __lim_text.caretRect(mixed.id, 0);
            const c1 = __lim_text.caretRect(mixed.id, 1);
            const c2 = __lim_text.caretRect(mixed.id, 2);
            const c3 = __lim_text.caretRect(mixed.id, 3); // mid-surrogate clamps to 2
            const c4 = __lim_text.caretRect(mixed.id, 4);
            const c5 = __lim_text.caretRect(mixed.id, 5);

            if (c0.length !== 4 || c0[2] !== 2 || !(c0[3] > 0)) {
                throw new Error("caretRect must return [x, y, 2, h>0]");
            }
            if (c2[0] !== c3[0]) {
                throw new Error("mid-surrogate caretRect must snap cleanly");
            }
            if (!(c0[0] < c1[0] && c1[0] < c2[0] && c2[0] < c4[0] && c4[0] < c5[0])) {
                throw new Error("caretRect X must increase across ASCII/CJK/Emoji");
            }

            if (__lim_text.hitTest(mixed.id, -5, 5) !== 0) {
                throw new Error("hitTest left edge must return 0");
            }
            if (__lim_text.hitTest(mixed.id, wMixed + 100, 5) !== 5) {
                throw new Error("hitTest right edge must return UTF-16 len 5");
            }

            const selEmoji = __lim_text.selectionRects(mixed.id, 2, 4);
            if (selEmoji.length !== 1 || !(selEmoji[0][2] > selEmoji[0][0])) {
                throw new Error("selectionRects for emoji must return valid non-empty rect");
            }
            if (__lim_text.selectionRects(mixed.id, 2, 2).length !== 0) {
                throw new Error("empty selectionRects must return []");
            }

            // 2. Single-line long ASCII ("Limestone Stairwell") stays on one line even after Taffy layout at 100px!
            const singleLineHeight = mixed.height;
            __lim_text.updateParagraph(mixed.id, node, {
                text: "Limestone Stairwell",
                fontSize: 22,
                color: [1, 1, 1, 1],
                singleLine: true,
            });
            engine.withSpatial(1, () => {});
            const wAscii = __lim_text.measureWidth(mixed.id);
            if (!(wAscii > 100)) {
                throw new Error("singleLine text wider than 100px container must not wrap/truncate");
            }
            const endCaret = __lim_text.caretRect(mixed.id, 19);
            if (!(endCaret[0] > 100 && endCaret[1] < singleLineHeight)) {
                throw new Error("singleLine end caret must remain on line 0 past container width");
            }

            const wb1 = __lim_text.wordBoundary(mixed.id, 2);
            const wb2 = __lim_text.wordBoundary(mixed.id, 15);
            if (wb1[0] !== 0 || wb1[1] !== 9) {
                throw new Error("wordBoundary('Limestone') expected [0, 9], got " + JSON.stringify(wb1));
            }
            if (wb2[0] !== 10 || wb2[1] !== 19) {
                throw new Error("wordBoundary('Stairwell') expected [10, 19], got " + JSON.stringify(wb2));
            }

            // 3. CJK ("镜鉴棱镜")
            __lim_text.updateParagraph(mixed.id, node, {
                text: "镜鉴棱镜",
                fontSize: 22,
                color: [1, 1, 1, 1],
                singleLine: true,
            });
            const cjkSel = __lim_text.selectionRects(mixed.id, 0, 4);
            if (cjkSel.length !== 1 || !(cjkSel[0][2] > cjkSel[0][0])) {
                throw new Error("CJK selectionRects failed");
            }
            const cjkWb = __lim_text.wordBoundary(mixed.id, 1);
            if (!(cjkWb[0] < cjkWb[1] && cjkWb[1] <= 4)) {
                throw new Error("CJK wordBoundary failed");
            }

            // 4. Reject unknown id and bad singleLine type explicitly
            let badIdThrew = false;
            try { __lim_text.hitTest(99999, 0, 0); } catch (e) {
                badIdThrew = String(e.message).includes("InvalidHandle");
            }
            if (!badIdThrew) throw new Error("expected unknown id to throw InvalidHandle");

            let badSingleLineThrew = false;
            try {
                __lim_text.updateParagraph(mixed.id, node, {
                    text: "x",
                    fontSize: 16,
                    color: [1, 1, 1, 1],
                    singleLine: "yes",
                });
            } catch (e) {
                badSingleLineThrew = String(e.message).includes("TypeMismatch");
            }
            if (!badSingleLineThrew) throw new Error("expected bad singleLine type to throw");

            __lim_text.destroyParagraph(mixed.id, node);
            true;
            "#,
        )
        .expect("eval editing geometry test");

    assert!(ok);
}

#[test]
fn text_adapter_hit_test_position_affinity_caret_and_selection_endpoints() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let ok: bool = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.display = taffy.Display.Flex;
            rootStyle.flexDirection = taffy.FlexDirection.Column;
            rootStyle.size.width = taffy.Dimension.length(120);
            rootStyle.size.height = taffy.Dimension.length(240);
            const root = engine.createViewport(1, { width: 120, height: 240 }, 1.0, rootStyle);

            const node = engine.createNode(1, taffy.Style.default());
            engine.appendChild(root, node);

            const wrappedText = "Limestone Stairwell Architecture";
            const bound = __lim_text.bindParagraph(node, {
                text: wrappedText,
                fontSize: 20,
                color: [1, 1, 1, 1],
                maxWidth: 120,
            });
            // Run Taffy layout so committed width is 120px and paragraph wraps to >= 2 lines.
            engine.withSpatial(1, () => {});

            const line0Caret = __lim_text.caretRect(bound.id, 0);
            const line0Y = line0Caret[1];

            let wrapOffset = -1;
            for (let off = 1; off < wrappedText.length; off++) {
                const c = __lim_text.caretRect(bound.id, off);
                if (c[1] > line0Y + 1.0) {
                    wrapOffset = off;
                    break;
                }
            }
            if (wrapOffset < 0) {
                throw new Error("expected wrapped paragraph to have soft-wrap line boundary");
            }

            const upCaret = __lim_text.caretRect(bound.id, wrapOffset, "upstream");
            const downCaret = __lim_text.caretRect(bound.id, wrapOffset, "downstream");
            const defaultCaret = __lim_text.caretRect(bound.id, wrapOffset);
            const nullCaret = __lim_text.caretRect(bound.id, wrapOffset, null);

            if (!(upCaret[0] > 0 && Math.abs(upCaret[1] - line0Y) < 0.01)) {
                throw new Error("upstream caret must sit at end of line 0: " + JSON.stringify(upCaret));
            }
            if (!(Math.abs(downCaret[0]) < 2.0 && downCaret[1] > line0Y)) {
                throw new Error("downstream caret must sit at start of line 1: " + JSON.stringify(downCaret));
            }
            if (
                defaultCaret[0] !== downCaret[0] ||
                defaultCaret[1] !== downCaret[1] ||
                nullCaret[0] !== downCaret[0] ||
                nullCaret[1] !== downCaret[1]
            ) {
                throw new Error("omitted/null affinity must default to downstream");
            }

            // hitTestPosition returns { offset, affinity } preserving upstream vs downstream.
            const hitLine0End = __lim_text.hitTestPosition(bound.id, 500, line0Y + line0Caret[3] * 0.5);
            if (hitLine0End.offset !== wrapOffset || hitLine0End.affinity !== "upstream") {
                throw new Error("expected line 0 end upstream at wrapOffset: " + JSON.stringify(hitLine0End));
            }
            const hitLine1Start = __lim_text.hitTestPosition(bound.id, 0, downCaret[1] + downCaret[3] * 0.5);
            if (hitLine1Start.offset !== wrapOffset || hitLine1Start.affinity !== "downstream") {
                throw new Error("expected line 1 start downstream at wrapOffset: " + JSON.stringify(hitLine1Start));
            }

            // selectionEndpoints returns [[l,t,r,b], [l,t,r,b]] or null for empty range.
            const eps = __lim_text.selectionEndpoints(bound.id, 0, wrappedText.length);
            if (!Array.isArray(eps) || eps.length !== 2) {
                throw new Error("expected 2 endpoint rects, got " + JSON.stringify(eps));
            }
            if (!(eps[0][2] > eps[0][0] && eps[1][2] > eps[1][0] && eps[1][1] > eps[0][1])) {
                throw new Error("expected multiline selectionEndpoints across distinct lines: " + JSON.stringify(eps));
            }
            if (__lim_text.selectionEndpoints(bound.id, 4, 4) !== null) {
                throw new Error("empty selectionEndpoints must return null");
            }

            // Invalid affinity values must throw explicitly.
            let badAffinityStr = false;
            try {
                __lim_text.caretRect(bound.id, 0, "sideways");
            } catch (e) {
                badAffinityStr = String(e.message).includes("InvalidSpec");
            }
            if (!badAffinityStr) throw new Error("expected invalid affinity string to throw InvalidSpec");

            let badAffinityType = false;
            try {
                __lim_text.caretRect(bound.id, 0, 123);
            } catch (e) {
                badAffinityType = String(e.message).includes("TypeMismatch");
            }
            if (!badAffinityType) throw new Error("expected non-string affinity to throw TypeMismatch");

            __lim_text.destroyParagraph(bound.id, node);
            true;
            "#,
        )
        .expect("eval hitTestPosition/caretRect/selectionEndpoints test");

    assert!(ok);
}

#[test]
fn update_paragraph_shared_store_borrow_fails_atomically_before_any_mutation_or_factory_leak() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    rt.eval::<()>(
        r#"
        const { engine, taffy } = __lim_core;
        const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0);
        const node = engine.createNode(1, taffy.Style.default());
        engine.appendChild(root, node);
        const rev = engine.createSlot("scalar", 0);
        const bound = __lim_text.bindParagraph(node, {
            text: "Initial",
            fontSize: 18,
            color: [1, 1, 1, 1],
        }, rev);
        globalThis.__probe = { node, rev, bound };
        "#,
    )
    .expect("setup paragraph");

    let stats_before = engine.resource_stats().expect("stats before");
    {
        // Hold an external shared borrow on `TextAdapterStore`: `updateParagraph` MUST fail
        // upfront with `ReentrantBorrow` BEFORE registering a factory or mutating revision slot!
        let _shared = store.borrow();
        let err = rt
            .eval::<()>(
                r#"
                (() => {
                    const { node, rev, bound } = globalThis.__probe;
                    __lim_text.updateParagraph(bound.id, node, {
                        text: "Should Not Commit",
                        fontSize: 22,
                        color: [1, 1, 1, 1],
                    }, rev);
                })()
                "#,
            )
            .expect_err("updateParagraph must fail under external shared borrow");
        assert!(
            format!("{err:?}").contains("ReentrantBorrow"),
            "unexpected error: {err:?}"
        );
    }

    let stats_after = engine.resource_stats().expect("stats after");
    assert_eq!(
        stats_after, stats_before,
        "failed updateParagraph MUST leak zero reactive picture factories"
    );
    let rev_after: f64 = rt
        .eval("__lim_core.engine.getSlot(globalThis.__probe.rev)")
        .expect("read rev slot");
    assert_eq!(rev_after, 1.0, "revision slot must remain unchanged on failed update");
}

#[test]
fn stale_paragraph_destroy_preserves_replacement_custom_layout_on_same_node() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let measured: String = rt
        .eval(
            r#"
            (() => {
                const { engine, skia, taffy } = __lim_core;
                const rootStyle = taffy.Style.default();
                rootStyle.display = taffy.Display.Flex;
                rootStyle.flexDirection = taffy.FlexDirection.Column;
                rootStyle.size.width = taffy.Dimension.length(300);
                rootStyle.size.height = taffy.Dimension.length(200);
                const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0, rootStyle);

                const node = engine.createNode(1, taffy.Style.default());
                engine.appendChild(root, node);
                const rev = engine.createSlot("scalar", 0);

                // 1. Bind paragraph A to node N, then bind replacement paragraph B to SAME node N!
                const a = __lim_text.bindParagraph(node, {
                    text: "Old A",
                    fontSize: 16,
                    color: [1, 1, 1, 1],
                }, rev);
                const b = __lim_text.bindParagraph(node, {
                    text: "Replacement Paragraph B",
                    fontSize: 20,
                    color: [1, 1, 1, 1],
                }, rev);

                // 2. Stale/deferred `destroyParagraph(a.id, node)` MUST free A WITHOUT clearing B's layout!
                __lim_text.destroyParagraph(a.id, node);
                skia.destroyPicture(a.picture);

                engine.withSpatial(1, () => {});
                const l1 = engine.layout(node);
                const bWidth = l1.width;
                const bHeight = l1.height;
                if (!(bWidth > 0 && bHeight > 0)) {
                    throw new Error(`Replacement paragraph B lost its custom layout: ${bWidth}x${bHeight}`);
                }

                // 3. Updating B to a longer string MUST still grow N's measured layout!
                const upd = __lim_text.updateParagraph(b.id, node, {
                    text: "Replacement Paragraph B — Much Longer Text Content Line",
                    fontSize: 20,
                    color: [1, 1, 1, 1],
                }, rev);
                skia.destroyPicture(upd.picture);

                engine.withSpatial(1, () => {});
                const l2 = engine.layout(node);
                const bWidth2 = l2.width;
                const bHeight2 = l2.height;
                if (!(bWidth2 >= bWidth && bHeight2 > 0)) {
                    throw new Error(`Updated paragraph B did not measure cleanly: ${bWidth2}x${bHeight2}`);
                }

                __lim_text.destroyParagraph(b.id, node);
                skia.destroyPicture(b.picture);
                engine.removeNode(node);
                engine.destroySlot(rev);
                return "ok";
            })()
            "#,
        )
        .expect("stale paragraph destroy must preserve replacement layout");
    assert_eq!(measured, "ok");
    assert_eq!(store.borrow().len(), 0);
}

#[test]
fn destroy_paragraph_failure_during_busy_engine_preserves_handle_for_retry() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let res: String = rt
        .eval(
            r#"
            (() => {
                const { engine, skia, taffy } = __lim_core;
                const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0, taffy.Style.default());
                const node = engine.createNode(1, taffy.Style.default());
                engine.appendChild(root, node);
                const rev = engine.createSlot("scalar", 0);

                const p = __lim_text.bindParagraph(node, {
                    text: "Atomic Destroy Probe",
                    fontSize: 16,
                    color: [1, 1, 1, 1],
                }, rev);

                // Calling `destroyParagraph` inside `withSpatial` triggers a fallible engine
                // reentrant borrow error; the paragraph handle & node ownership MUST stay intact!
                let failedInSpatial = false;
                engine.withSpatial(1, () => {
                    try {
                        __lim_text.destroyParagraph(p.id, node);
                    } catch (e) {
                        failedInSpatial = true;
                    }
                });
                if (!failedInSpatial) {
                    throw new Error("Expected destroyParagraph inside withSpatial to throw");
                }

                // Retry outside `withSpatial` MUST succeed cleanly (no InvalidHandle!) and clear layout!
                __lim_text.destroyParagraph(p.id, node);
                skia.destroyPicture(p.picture);
                engine.removeNode(node);
                engine.destroySlot(rev);
                return "ok";
            })()
            "#,
        )
        .expect("destroyParagraph retry after engine borrow failure must succeed");
    assert_eq!(res, "ok");
    assert_eq!(store.borrow().len(), 0);
}

#[test]
fn destroy_paragraph_shared_store_borrow_fails_atomically_preserving_layout() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let init_dims: Vec<f64> = rt
        .eval(
            r#"
            (() => {
                const { engine, taffy } = __lim_core;
                const rootStyle = taffy.Style.default();
                rootStyle.display = taffy.Display.Flex;
                rootStyle.flexDirection = taffy.FlexDirection.Column;
                rootStyle.size.width = taffy.Dimension.length(300);
                rootStyle.size.height = taffy.Dimension.length(200);
                const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0, rootStyle);
                const node = engine.createNode(1, taffy.Style.default());
                engine.appendChild(root, node);
                const rev = engine.createSlot("scalar", 0);
                const p = __lim_text.bindParagraph(node, {
                    text: "Shared Borrow Atomic Destroy",
                    fontSize: 18,
                    color: [1, 1, 1, 1],
                }, rev);
                globalThis.__atomicDestroyState = { node, rev, p };
                engine.withSpatial(1, () => {});
                const l = engine.layout(node);
                return [l.width, l.height];
            })()
            "#,
        )
        .expect("init atomic destroy test");
    let (init_w, init_h) = (init_dims[0], init_dims[1]);
    assert!(
        init_w > 0.0 && init_h > 0.0,
        "initial paragraph must measure non-zero dimensions: {init_w}x{init_h}"
    );

    // Hold an external shared borrow of `TextAdapterStore` -> `destroyParagraph` MUST fail BEFORE
    // clearing the node's custom layout!
    {
        let _shared = store.borrow();
        let err_msg: String = rt
            .eval(
                r#"
                (() => {
                    const { node, p } = globalThis.__atomicDestroyState;
                    try {
                        __lim_text.destroyParagraph(p.id, node);
                        return "unexpected_ok";
                    } catch (e) {
                        return String(e);
                    }
                })()
                "#,
            )
            .expect("eval destroyParagraph under shared borrow");
        assert!(
            err_msg.contains("ReentrantBorrow"),
            "expected ReentrantBorrow error under shared borrow, got: {err_msg}"
        );
    }

    // After releasing the shared borrow, exact layout measurement & ownership MUST remain 100%
    // intact, and explicit retry MUST clear custom layout height to 0 and free the paragraph!
    let after_dims: Vec<f64> = rt
        .eval(
            r#"
            (() => {
                const { engine, skia, taffy } = __lim_core;
                const { node, rev, p } = globalThis.__atomicDestroyState;
                engine.setStyle(node, taffy.Style.default());
                engine.withSpatial(1, () => {});
                const mid = engine.layout(node);
                __lim_text.destroyParagraph(p.id, node);
                engine.withSpatial(1, () => {});
                const after = engine.layout(node);
                skia.destroyPicture(p.picture);
                engine.removeNode(node);
                engine.destroySlot(rev);
                return [mid.width, mid.height, after.height];
            })()
            "#,
        )
        .expect("layout must survive failed destroy and retry must clear layout");
    let (mid_w, mid_h, after_h) = (after_dims[0], after_dims[1], after_dims[2]);
    assert!(
        (mid_w - init_w).abs() < 1e-3 && (mid_h - init_h).abs() < 1e-3,
        "failed destroyParagraph must preserve exact layout dimensions: init={init_w}x{init_h} mid={mid_w}x{mid_h}"
    );
    assert_eq!(after_h, 0.0, "clean retry must clear custom layout height to 0");
    assert_eq!(store.borrow().len(), 0);
}

#[test]
fn mismatched_live_node_rejected_across_update_and_destroy_without_stranding_layout() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_text");

    let ok: String = rt
        .eval(
            r#"
            (() => {
                const { engine, skia, taffy } = __lim_core;
                const rootStyle = taffy.Style.default();
                rootStyle.display = taffy.Display.Flex;
                rootStyle.flexDirection = taffy.FlexDirection.Column;
                rootStyle.size.width = taffy.Dimension.length(300);
                rootStyle.size.height = taffy.Dimension.length(200);
                const root = engine.createViewport(1, { width: 300, height: 200 }, 1.0, rootStyle);
                const nodeA = engine.createNode(1, taffy.Style.default());
                const nodeB = engine.createNode(1, taffy.Style.default());
                engine.appendChild(root, nodeA);
                engine.appendChild(root, nodeB);
                const rev = engine.createSlot("scalar", 0);

                const p = __lim_text.bindParagraph(nodeA, {
                    text: "Bound Strictly To Node A",
                    fontSize: 18,
                    color: [1, 1, 1, 1],
                }, rev);
                engine.withSpatial(1, () => {});
                const initA = engine.layout(nodeA);
                const initB = engine.layout(nodeB);
                if (!(initA.height > 0 && initB.height === 0)) {
                    throw new Error(`Unexpected initial layouts: A=${initA.height}, B=${initB.height}`);
                }

                // 1. updateParagraph with unrelated live nodeB MUST throw InvalidHandle!
                let updErr = "";
                try {
                    __lim_text.updateParagraph(p.id, nodeB, {
                        text: "Hijack Node B",
                        fontSize: 18,
                        color: [1, 1, 1, 1],
                    }, rev);
                } catch (e) {
                    updErr = String(e);
                }
                if (!updErr.includes("InvalidHandle")) {
                    throw new Error(`Expected InvalidHandle on mismatched updateParagraph, got: ${updErr}`);
                }

                // 2. destroyParagraph with unrelated live nodeB MUST throw InvalidHandle (NOT strand A)!
                let desErr = "";
                try {
                    __lim_text.destroyParagraph(p.id, nodeB);
                } catch (e) {
                    desErr = String(e);
                }
                if (!desErr.includes("InvalidHandle")) {
                    throw new Error(`Expected InvalidHandle on mismatched destroyParagraph, got: ${desErr}`);
                }

                // Layouts of BOTH A and B MUST remain unchanged and retry with nodeA MUST succeed!
                engine.setStyle(nodeA, taffy.Style.default());
                engine.withSpatial(1, () => {});
                const midA = engine.layout(nodeA);
                const midB = engine.layout(nodeB);
                if (Math.abs(midA.height - initA.height) > 1e-3 || midB.height !== 0) {
                    throw new Error(`Layouts changed after rejected mismatch: A=${midA.height}, B=${midB.height}`);
                }

                // Retry with actual owner nodeA clears A's custom layout cleanly!
                __lim_text.destroyParagraph(p.id, nodeA);
                engine.withSpatial(1, () => {});
                const afterA = engine.layout(nodeA);
                if (afterA.height !== 0) {
                    throw new Error(`Retry destroyParagraph(p.id, nodeA) did not clear layout: ${afterA.height}`);
                }

                skia.destroyPicture(p.picture);
                engine.removeNode(nodeB);
                engine.removeNode(nodeA);
                engine.destroySlot(rev);
                return "ok";
            })()
            "#,
        )
        .expect("mismatched node rejection must preserve layout and retry ownership");
    assert_eq!(ok, "ok");
    assert_eq!(store.borrow().len(), 0);
}
