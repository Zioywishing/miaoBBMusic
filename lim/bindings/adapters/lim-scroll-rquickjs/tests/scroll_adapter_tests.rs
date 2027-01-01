use std::cell::RefCell;
use std::rc::Rc;

use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId};
use lim_rquickjs::{EngineHandle, LimJsRuntime};
use lim_scroll_rquickjs::ScrollAdapterStore;

#[test]
fn scroll_adapter_js_and_120hz_rust_fast_path_zero_layout_zero_recompile() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(ScrollAdapterStore::new()));

    rt.with_ctx(|ctx| lim_scroll_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_scroll");

    let scroll_id: u32 = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.size.width = taffy.Dimension.length(400);
            rootStyle.size.height = taffy.Dimension.length(600);
            const root = engine.createViewport(1, { width: 400, height: 600 }, 1.0, rootStyle);

            const scrollSlot = engine.createSlot('vec2', [0, 0]);
            const scroller = engine.createNode(1, rootStyle, {
                clip: 'Children',
                scroll: scrollSlot,
            });
            engine.appendChild(root, scroller);

            const id = __lim_scroll.create(scrollSlot, {
                axes: 'vertical',
                overscroll: { damped: { resistance: 0.45, stiffness: 260, damping: 28 } },
                physics: { inertia: { deceleration: 4.0, minVelocity: 15.0 } },
                node: scroller,
            });
            __lim_scroll.setBounds(id, [400, 600], [400, 2400]);
            __lim_scroll.scrollTo(id, [0, 100]);

            const cur = __lim_scroll.offset(id);
            if (Math.abs(cur[1] - 100) > 1e-3) {
                throw new Error("expected offset y = 100, got " + cur[1]);
            }

            // Start animated scroll purely driven by Rust step_all
            __lim_scroll.animateTo(id, [0, 800], 300, 28);

            // Verify invalid config & slot type errors propagate cleanly
            let badSlotThrew = false;
            try {
                const scalarSlot = engine.createSlot('scalar', 0);
                __lim_scroll.create(scalarSlot);
            } catch (e) {
                badSlotThrew = String(e.message).includes("TypeMismatch");
            }
            if (!badSlotThrew) throw new Error("expected scalar slot to be rejected");

            let badAxesThrew = false;
            try {
                __lim_scroll.create(scrollSlot, { axes: 'diagonal' });
            } catch (e) {
                badAxesThrew = String(e.message).includes("InvalidSpec");
            }
            if (!badAxesThrew) throw new Error("expected invalid axes to throw");

            id;
            "#,
        )
        .expect("eval scroll setup");

    // Verify find_by_node resolves the scroller node from Rust
    let scroller_node = store.borrow().get(scroll_id).unwrap().node.unwrap();
    assert_eq!(store.borrow().find_by_node(scroller_node), Some(scroll_id));

    // Initial frame compiles layout + RenderPlan once.
    let baseline = engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            e.viewport_stats(ViewportId(1))
        })
        .expect("baseline frame");

    // Step 120Hz in pure Rust (ZERO JS calls!) and assert ZERO layout & ZERO recompile.
    let mut active_frames = 0usize;
    for _ in 0..180 {
        let still_active = engine
            .with_engine(|e| {
                let active = store
                    .borrow_mut()
                    .step_all(e, 1.0 / 120.0)
                    .expect("step_all");
                let prepared = e.prepare_frame(ViewportId(1))?;
                prepared.commit_frame();
                Ok(active)
            })
            .expect("120Hz frame");
        if still_active {
            active_frames += 1;
        }
    }
    assert!(active_frames > 0, "spring animation should run across frames");

    let after = engine
        .with_engine(|e| e.viewport_stats(ViewportId(1)))
        .expect("stats after");
    assert_eq!(after.total_layout_passes, baseline.total_layout_passes);
    assert_eq!(after.total_plan_compiles, baseline.total_plan_compiles);

    // Check slot reached target ~800
    let final_offset = store.borrow().get(scroll_id).unwrap().state.offset();
    assert!((final_offset[1] - 800.0).abs() < 1.0);

    // Test Rust apply_wheel + drag_by + end_drag hot-path methods directly
    engine
        .with_engine(|e| {
            let wheel = store
                .borrow_mut()
                .apply_wheel(scroll_id, e, [0.0, 150.0])
                .expect("apply_wheel");
            assert_eq!(wheel.consumed[1], 150.0);
            assert_eq!(wheel.remainder[1], 0.0);

            store.borrow_mut().begin_drag(scroll_id).expect("begin_drag");
            let off = store
                .borrow_mut()
                .drag_by(scroll_id, e, [0.0, 40.0], 1.0 / 60.0)
                .expect("drag_by");
            assert!((off[1] - 990.0).abs() < 1e-2);
            store.borrow_mut().end_drag(scroll_id).expect("end_drag");
            assert!(store.borrow_mut().step_all(e, 1.0 / 120.0).expect("inertia step"));
            Ok(())
        })
        .expect("rust wheel/drag");

    // Destroy via JS and verify stale id fails explicitly
    let destroyed_ok: bool = rt
        .eval(&format!(
            r#"
            __lim_scroll.destroy({scroll_id});
            let threw = false;
            try {{
                __lim_scroll.offset({scroll_id});
            }} catch (e) {{
                threw = String(e.message).includes("InvalidHandle");
            }}
            threw;
            "#
        ))
        .expect("destroy check");
    assert!(destroyed_ok);
    assert!(store.borrow().is_empty());
}

#[test]
fn idle_auto_bounds_shrink_and_cancel_always_sync_slot_and_deferred_initial_offset_applies() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(ScrollAdapterStore::new()));

    rt.with_ctx(|ctx| lim_scroll_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_scroll");

    // 1. Create an autoBounds scroller BEFORE any layout pass with initialOffset [0, 300].
    let scroll_id: u32 = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.size.width = taffy.Dimension.length(400);
            rootStyle.size.height = taffy.Dimension.length(500);
            const root = engine.createViewport(1, { width: 400, height: 500 }, 1.0, rootStyle);

            const scrollSlot = engine.createSlot('vec2', [0, 0]);
            const scroller = engine.createNode(1, rootStyle, {
                clip: 'Children',
                scroll: scrollSlot,
            });
            engine.appendChild(root, scroller);

            const childStyle = taffy.Style.default();
            childStyle.size.width = taffy.Dimension.length(400);
            childStyle.size.height = taffy.Dimension.length(1500);
            const child = engine.createNode(1, childStyle, {});
            engine.appendChild(scroller, child);

            globalThis.__testChild = child;
            globalThis.__testSlot = scrollSlot;

            const id = __lim_scroll.create(scrollSlot, {
                axes: 'vertical',
                overscroll: { damped: { resistance: 0.45, stiffness: 260, damping: 28 } },
                physics: { inertia: { deceleration: 4.0, minVelocity: 15.0 } },
                node: scroller,
                autoBounds: true,
                initialOffset: [0, 300],
            });
            // Pre-layout scrollTo overrides pending offset without clamping to [0, 0]!
            __lim_scroll.scrollTo(id, [0, 420]);
            id;
            "#,
        )
        .expect("setup autoBounds scroll");

    // First layout resolves 500px viewport / 1500px content; step_all must apply [0, 420] to slot!
    engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            let _ = store.borrow_mut().step_all(e, 1.0 / 120.0).expect("step_all");
            let slot = store.borrow().get(scroll_id).unwrap().slot;
            let slot_val = *e.get_slot(slot)?;
            assert!(
                (slot_val[1] - 420.0).abs() < 1e-3,
                "deferred pre-layout scrollTo must apply to slot, got {slot_val:?}"
            );
            Ok(())
        })
        .expect("verify deferred scrollTo");

    // 2. Shrink child content height to 400px (<= 500px viewport -> max_offset becomes 0) while IDLE.
    rt.eval::<()>(
        r#"
        (() => {
            const { engine, taffy } = __lim_core;
            const shortStyle = taffy.Style.default();
            shortStyle.size.width = taffy.Dimension.length(400);
            shortStyle.size.height = taffy.Dimension.length(400);
            engine.setStyle(globalThis.__testChild, shortStyle);
        })();
        "#,
    )
    .expect("shrink content");

    engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            let active = store.borrow_mut().step_all(e, 1.0 / 120.0).expect("step_all");
            assert!(!active, "idle bounds shrink should remain idle");
            let slot = store.borrow().get(scroll_id).unwrap().slot;
            let slot_val = *e.get_slot(slot)?;
            assert!(
                slot_val[1].abs() < 1e-3,
                "idle bounds shrink MUST sync clamped offset 0 to slot, got {slot_val:?}"
            );
            Ok(())
        })
        .expect("verify idle shrink slot sync");

    // 3. Overscroll into negative range via damped drag, then cancel -> MUST sync clamped 0 to slot.
    engine
        .with_engine(|e| {
            let mut st = store.borrow_mut();
            st.begin_drag(scroll_id).expect("begin_drag");
            let dragged = st
                .drag_by(scroll_id, e, [0.0, -80.0], 1.0 / 60.0)
                .expect("drag_by");
            assert!(dragged[1] < -5.0, "expected damped negative overscroll, got {dragged:?}");
            st.cancel(scroll_id, e).expect("cancel");
            let slot = st.get(scroll_id).unwrap().slot;
            let slot_val = *e.get_slot(slot)?;
            assert!(
                slot_val[1].abs() < 1e-3,
                "cancel() MUST sync clamped offset 0 to slot, got {slot_val:?}"
            );
            Ok(())
        })
        .expect("verify cancel slot sync");
}

#[test]
fn scroll_adapter_derived_bindings_and_pull_overscroll_120hz_zero_js() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(ScrollAdapterStore::new()));

    rt.with_ctx(|ctx| lim_scroll_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_scroll");

    let scroll_id: u32 = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.size.width = taffy.Dimension.length(400);
            rootStyle.size.height = taffy.Dimension.length(600);
            const root = engine.createViewport(1, { width: 400, height: 600 }, 1.0, rootStyle);

            const scrollSlot = engine.createSlot('vec2', [0, 0]);
            const stickySlot = engine.createSlot('matrix', [1, 0, 0, 0, 1, 0, 0, 0, 1]);
            const radiusSlot = engine.createSlot('scalar', 16);
            const pullOffsetSlot = engine.createSlot('scalar', 0);
            const pullProgressSlot = engine.createSlot('scalar', 0);
            const pullArmedSlot = engine.createSlot('scalar', 0);
            const pullTranslateSlot = engine.createSlot('matrix', [1, 0, 0, 0, 1, 0, 0, 0, 1]);

            const scroller = engine.createNode(1, rootStyle, {
                clip: 'Children',
                scroll: scrollSlot,
            });
            engine.appendChild(root, scroller);

            const stickyBar = engine.createNode(1, {
                size: { width: taffy.Dimension.length(400), height: taffy.Dimension.length(44) },
            }, {
                transform: stickySlot,
                shape: { kind: 'SelfRRect', radii: [radiusSlot, radiusSlot, radiusSlot, radiusSlot, 0, 0, 0, 0] },
                content: [{ op: 'shape', paint: { color: [1, 1, 1, 1] } }],
            });
            engine.appendChild(scroller, stickyBar);

            const pullNode = engine.createNode(1, {
                size: { width: taffy.Dimension.length(40), height: taffy.Dimension.length(40) },
            }, {
                transform: pullTranslateSlot,
                content: [{ op: 'shape', paint: { color: [1, 1, 1, 1] } }],
            });
            engine.appendChild(root, pullNode);

            const id = __lim_scroll.create(scrollSlot, {
                axes: 'vertical',
                node: scroller,
                pull: {
                    deadzone: 12,
                    triggerDistance: 120,
                    cancelDistance: 90,
                    resistance: 0.45,
                    maxOffset: 84,
                    offsetSlot: pullOffsetSlot,
                    progressSlot: pullProgressSlot,
                    armedSlot: pullArmedSlot,
                },
            });
            __lim_scroll.setBounds(id, [400, 600], [400, 2400]);
            __lim_scroll.subscribe(id, 16);
            __lim_scroll.drainEvents();

            const stickyBid = __lim_scroll.bindStickyTransform(id, stickySlot, 'y', 160);
            const rampBid = __lim_scroll.bindScrollRamp(id, radiusSlot, 'y', 16, 0, 140, 160);
            const pullTxBid = __lim_scroll.bindScrollTransform(id, pullTranslateSlot, {
                kind: 'translate',
                source: 'pullOffset',
                axis: 'y',
            });

            globalThis.__slots = {
                stickySlot,
                radiusSlot,
                pullOffsetSlot,
                pullProgressSlot,
                pullArmedSlot,
                pullTranslateSlot,
                stickyBid,
                rampBid,
                pullTxBid,
            };

            id;
            "#,
        )
        .expect("setup derived & pull");

    let baseline = engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            e.viewport_stats(ViewportId(1))
        })
        .expect("baseline frame");

    // 1. Pull down in pure Rust across deadzone & trigger, verifying zero layout/recompile and edge-only events.
    engine
        .with_engine(|e| {
            let mut st = store.borrow_mut();
            st.begin_drag_with_edge(scroll_id, false).unwrap();
            st.drag_by(scroll_id, e, [0.0, -32.0], 1.0 / 60.0).unwrap();
            let ev1 = st.drain_events();
            assert_eq!(ev1.len(), 1);
            assert!(ev1[0].pull_active && !ev1[0].pull_armed);

            // Mid-drag increments stay zero-event while updating slots & rendering with 0 recompile.
            for _ in 0..4 {
                st.drag_by(scroll_id, e, [0.0, -20.0], 1.0 / 60.0).unwrap();
                let prepared = e.prepare_frame(ViewportId(1))?;
                prepared.commit_frame();
            }
            assert!(st.drain_events().is_empty());

            st.drag_by(scroll_id, e, [0.0, -20.0], 1.0 / 60.0).unwrap();
            let ev2 = st.drain_events();
            assert_eq!(ev2.len(), 1);
            assert!(ev2[0].pull_armed);

            st.end_drag(scroll_id).unwrap();
            let ev3 = st.drain_events();
            assert_eq!(ev3.len(), 1);
            assert!(ev3[0].pull_triggered);

            // Scroll to y = 260 via pure-Rust animate_to and verify derived sticky + ramp slots.
            st.animate_to(scroll_id, e, [0.0, 260.0], 300.0, 28.0)
                .unwrap();
            for _ in 0..180 {
                let active = st.step_all(e, 1.0 / 120.0).unwrap();
                let prepared = e.prepare_frame(ViewportId(1))?;
                prepared.commit_frame();
                if !active {
                    break;
                }
            }
            Ok(())
        })
        .expect("run 120hz pull + derived scroll");

    let after = engine
        .with_engine(|e| e.viewport_stats(ViewportId(1)))
        .expect("stats");
    assert_eq!(after.total_layout_passes, baseline.total_layout_passes);
    assert_eq!(after.total_plan_compiles, baseline.total_plan_compiles);

    let check_json: String = rt
        .eval(&format!(
            r#"
            (() => {{
                const {{ engine }} = __lim_core;
                const s = globalThis.__slots;
                const sticky = engine.getSlot(s.stickySlot);
                const radius = engine.getSlot(s.radiusSlot);
                const pullOff = engine.getSlot(s.pullOffsetSlot);
                __lim_scroll.setPullEnabled({scroll_id}, false);
                __lim_scroll.resetPull({scroll_id});
                __lim_scroll.unbindDerived({scroll_id}, s.stickyBid);
                __lim_scroll.unbindDerived({scroll_id}, s.rampBid);
                __lim_scroll.unbindDerived({scroll_id}, s.pullTxBid);
                return JSON.stringify({{
                    stickyTy: Math.round(sticky[5]),
                    radius: Math.round(radius * 10) / 10,
                    pullOffAfterReset: engine.getSlot(s.pullOffsetSlot),
                    pullOffWasZeroAfterAnimate: pullOff === 0,
                }});
            }})();
            "#
        ))
        .expect("check JS slots");
    assert_eq!(
        check_json,
        r#"{"stickyTy":100,"radius":0,"pullOffAfterReset":0,"pullOffWasZeroAfterAnimate":true}"#
    );
}

#[test]
fn js_infinity_threshold_remaining_ramp_and_pull_engaged_roundtrip() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(ScrollAdapterStore::new()));
    rt.with_ctx(|ctx| lim_scroll_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_scroll");
    let scroll_id: u32 = rt
        .eval(
            r#"
            (() => {
                const { engine } = __lim_core;
                const scrollSlot = engine.createSlot('vec2', [0, 0]);
                const pullOff = engine.createSlot('scalar', 0);
                const pullProg = engine.createSlot('scalar', 0);
                const pullArm = engine.createSlot('scalar', 0);
                const remXSlot = engine.createSlot('scalar', 0);
                const id = __lim_scroll.create(scrollSlot, {
                    axes: 'both',
                    physics: { inertia: { deceleration: 3, minVelocity: 10 } },
                    pull: {
                        deadzone: 12,
                        triggerDistance: 120,
                        cancelDistance: 90,
                        resistance: 0.45,
                        maxOffset: 84,
                        offsetSlot: pullOff,
                        progressSlot: pullProg,
                        armedSlot: pullArm,
                    },
                });
                __lim_scroll.setBounds(id, [300, 500], [900, 2500]);
                __lim_scroll.subscribe(id, Infinity);
                __lim_scroll.drainEvents();
                const remBid = __lim_scroll.bindScrollRamp(id, remXSlot, 'remainingX', 0, 1, 0, 20);
                globalThis.__rem = { remXSlot, remBid, pullOff };
                return id;
            })();
            "#,
        )
        .expect("setup js");

    // Verify Infinity threshold emits 0 mid-fling events and remainingX updates to 0 at right edge.
    engine
        .with_engine(|e| {
            let mut st = store.borrow_mut();
            st.scroll_to(scroll_id, e, [600.0, 0.0]).unwrap();
            let _ = st.drain_events();
            st.begin_drag_with_edge(scroll_id, true).unwrap();
            for _ in 0..4 {
                st.drag_by(scroll_id, e, [0.0, 45.0], 1.0 / 60.0).unwrap();
            }
            st.end_drag(scroll_id).unwrap();
            let mut mid_count = 0usize;
            for _ in 0..120 {
                let active = st.step_all(e, 1.0 / 60.0).unwrap();
                let evs = st.drain_events();
                if active {
                    mid_count += evs.len();
                } else {
                    break;
                }
            }
            assert_eq!(mid_count, 0);
            Ok(())
        })
        .expect("fling");

    let rem_val: f64 = rt
        .eval("(() => __lim_core.engine.getSlot(globalThis.__rem.remXSlot))();")
        .expect("read remX");
    assert!(rem_val.abs() < 1e-4);

    // Verify pullEngaged stays true on push-back into deadzone and survives cancel() retract.
    engine
        .with_engine(|e| {
            let mut st = store.borrow_mut();
            st.scroll_to(scroll_id, e, [0.0, 0.0]).unwrap();
            let _ = st.drain_events();
            st.begin_drag_with_edge(scroll_id, false).unwrap();
            st.drag_by(scroll_id, e, [0.0, -70.0], 1.0 / 60.0).unwrap();
            let _ = st.drain_events();
            st.drag_by(scroll_id, e, [0.0, 62.0], 1.0 / 60.0).unwrap();
            Ok(())
        })
        .expect("deadzone");
    let dz_json: String = rt
        .eval(
            r#"(() => {
                const evs = __lim_scroll.drainEvents();
                return JSON.stringify({ len: evs.length, active: evs[0].pullActive, engaged: evs[0].pullEngaged });
            })();"#,
        )
        .expect("dz ev");
    assert_eq!(dz_json, r#"{"len":1,"active":false,"engaged":true}"#);
}
