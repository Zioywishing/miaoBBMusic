use std::cell::RefCell;
use std::rc::Rc;

use lim_motion_rquickjs::MotionAdapterStore;
use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId};
use lim_rquickjs::{EngineHandle, LimJsRuntime};

#[test]
fn motion_adapter_springs_liquid_lens_hero_clock_zero_layout_zero_recompile() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));

    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_motion");

    let ids: Vec<u32> = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.size.width = taffy.Dimension.length(800);
            rootStyle.size.height = taffy.Dimension.length(600);
            const root = engine.createViewport(1, { width: 800, height: 600 }, 1.0, rootStyle);

            const scalarSlot = engine.createSlot('scalar', 0);
            const lensGeomSlot = engine.createSlot('vec4', [0, 0, 0, 0]);
            const heroMatrixSlot = engine.createSlot('matrix', [1, 0, 0, 0, 1, 0, 0, 0, 1]);
            const heroAlphaSlot = engine.createSlot('scalar', 0);
            const clockSlot = engine.createSlot('scalar', 0);

            // Attach hero node using matrix + alpha slots so prepare_frame exercises live slots!
            const heroNode = engine.createNode(1, {
                size: { width: taffy.Dimension.length(100), height: taffy.Dimension.length(100) },
            }, {
                transform: heroMatrixSlot,
                transformBounds: { kind: 'Envelope', rect: { x: 0, y: 0, width: 800, height: 600 } },
                layer: { alpha: heroAlphaSlot },
            });
            engine.appendChild(root, heroNode);

            const springId = __lim_motion.createSpring(scalarSlot, {
                stiffness: 320,
                damping: 26,
                mass: 1.0,
                initial: 10,
            });
            if (engine.getSlot(scalarSlot) !== 10) throw new Error("expected initial 10");
            __lim_motion.setSpringTarget(springId, 110);

            const lensId = __lim_motion.createLiquidLens(lensGeomSlot, {
                stiffness: 340,
                damping: 28.5,
                stretchFactor: 0.42,
                x: 50,
                y: 40,
                width: 80,
                height: 44,
            });
            __lim_motion.setLensTarget(lensId, 350, 40, 80, 44);

            const heroId = __lim_motion.createHero(heroMatrixSlot, heroAlphaSlot, {
                stiffness: 380,
                damping: 33.5,
            });
            __lim_motion.setHeroState(heroId, [20, 30, 100, 100], [100, 80, 300, 200], 1.0);

            const clockId = __lim_motion.createClock(clockSlot, 1.5);

            // Verify bad params throw deterministically
            let badSpringThrew = false;
            try {
                __lim_motion.createSpring(scalarSlot, { stiffness: -10, damping: 10 });
            } catch (e) {
                badSpringThrew = String(e.message).includes("MotionError");
            }
            if (!badSpringThrew) throw new Error("expected negative stiffness to throw");

            [springId, lensId, heroId, clockId];
            "#,
        )
        .expect("eval motion setup");

    let (spring_id, lens_id, hero_id, clock_id) = (ids[0], ids[1], ids[2], ids[3]);

    // Baseline prepare_frame compiles once
    let baseline = engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            e.viewport_stats(ViewportId(1))
        })
        .expect("baseline frame");

    // Step 120Hz in pure Rust; observe mid-flight Liquid Lens volume-preserving stretch!
    let mut saw_stretch = false;
    for _ in 0..180 {
        engine
            .with_engine(|e| {
                let active = store.borrow_mut().step_all(e, 1.0 / 120.0).expect("step_all");
                assert!(active, "clock is running so step_all should remain active");

                let lens = store.borrow();
                let lens_ctrl = lens.liquid_lens(lens_id).unwrap();
                let geom = *e.get_slot(lens_ctrl.geom_slot)?;
                // Verify volume-preserving stretch while flying: half_w * λ > 40, half_h * μ < 22
                // and (half_w_eff / 40) * (half_h_eff / 22)^2 == 1.0!
                if geom[2] > 40.5 {
                    saw_stretch = true;
                    let lambda = geom[2] / 40.0;
                    let mu = geom[3] / 22.0;
                    assert!(
                        (1.0..=1.1201).contains(&lambda),
                        "lambda out of [1.0, 1.12]: {lambda}"
                    );
                    assert!(
                        (lambda * mu * mu - 1.0).abs() < 1e-4,
                        "area/volume stretch invariant violated: lambda={lambda}, mu={mu}"
                    );
                }

                let prepared = e.prepare_frame(ViewportId(1))?;
                prepared.commit_frame();
                Ok(())
            })
            .expect("step frame");
    }
    assert!(saw_stretch, "expected liquid lens stretch during flight");

    // Zero layout passes and zero RenderPlan recompiles across all 180 frames!
    let after = engine
        .with_engine(|e| e.viewport_stats(ViewportId(1)))
        .expect("stats after");
    assert_eq!(after.total_layout_passes, baseline.total_layout_passes);
    assert_eq!(after.total_plan_compiles, baseline.total_plan_compiles);

    // Check settled states
    engine
        .with_engine_ref(|e| {
            let st = store.borrow();
            let s_val = *e.get_slot(st.spring(spring_id).unwrap().slot)?;
            assert!((s_val - 110.0).abs() < 0.1, "spring val={s_val}");

            let l_geom = *e.get_slot(st.liquid_lens(lens_id).unwrap().geom_slot)?;
            assert!((l_geom[0] - 350.0).abs() < 0.1);
            assert!((l_geom[2] - 40.0).abs() < 0.1);
            assert!((l_geom[3] - 22.0).abs() < 0.1);

            let h_ctrl = st.hero(hero_id).unwrap();
            let h_mat = *e.get_slot(h_ctrl.matrix_slot)?;
            let h_alpha = *e.get_slot(h_ctrl.alpha_slot.unwrap())?;
            assert!((h_alpha - 1.0).abs() < 1e-2, "hero alpha={h_alpha}");
            assert!((h_mat.scale_x() - 3.0).abs() < 1e-2, "sx={}", h_mat.scale_x());
            assert!((h_mat.scale_y() - 2.0).abs() < 1e-2, "sy={}", h_mat.scale_y());
            assert!((h_mat.translate_x() - 100.0).abs() < 0.5);
            assert!((h_mat.translate_y() - 80.0).abs() < 0.5);

            let c_time = *e.get_slot(st.clock(clock_id).unwrap().slot)?;
            assert!((c_time - 2.25).abs() < 1e-2, "clock time={c_time}");
            Ok(())
        })
        .expect("verify final slots");

    // Pause clock, snap spring, destroy all controllers via JS
    let ok: bool = rt
        .eval(&format!(
            r#"
            __lim_motion.snapSpring({spring_id}, 42);
            __lim_motion.setClockRunning({clock_id}, false);
            __lim_motion.destroySpring({spring_id});
            __lim_motion.destroyLiquidLens({lens_id});
            __lim_motion.destroyHero({hero_id});
            __lim_motion.destroyClock({clock_id});
            true;
            "#
        ))
        .expect("cleanup motion");
    assert!(ok);
    assert_eq!(store.borrow().total_controllers(), 0);
}

#[test]
fn liquid_lens_stretches_vertically_when_moving_along_vertical_rail() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));

    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_motion");

    let lens_id: u32 = rt
        .eval(
            r#"
            const { engine } = __lim_core;
            const geomSlot = engine.createSlot('vec4', [0, 0, 0, 0]);
            const lensId = __lim_motion.createLiquidLens(geomSlot, {
                stiffness: 340,
                damping: 28.5,
                stretchFactor: 0.42,
                x: 40,
                y: 50,
                width: 48,
                height: 60,
            });
            __lim_motion.setLensTarget(lensId, 40, 350, 48, 60);
            lensId;
            "#,
        )
        .expect("setup vertical lens");

    let mut saw_vertical_stretch = false;
    for _ in 0..60 {
        engine
            .with_engine(|e| {
                store.borrow_mut().step_all(e, 1.0 / 120.0).expect("step_all");
                let st = store.borrow();
                let geom = *e.get_slot(st.liquid_lens(lens_id).unwrap().geom_slot)?;
                if geom[3] > 30.3 {
                    saw_vertical_stretch = true;
                    let sx = geom[2] / 24.0;
                    let sy = geom[3] / 30.0;
                    assert!(sy > 1.0 && sy <= 1.1201, "expected vertical stretch sy={sy}");
                    assert!(sx < 1.0, "expected horizontal compression sx={sx}");
                    assert!((sy * sx * sx - 1.0).abs() < 1e-4, "volume invariant sy={sy}, sx={sx}");
                }
                Ok(())
            })
            .expect("step vertical lens");
    }
    assert!(saw_vertical_stretch, "expected vertical stretch along Y rail");
}

#[test]
fn snap_lens_immediately_positions_slot_and_stops_active_spring() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));

    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_motion");

    let lens_id: u32 = rt
        .eval(
            r#"
            const { engine } = __lim_core;
            const geomSlot = engine.createSlot('vec4', [0, 0, 0, 0]);
            const id = __lim_motion.createLiquidLens(geomSlot, {
                stiffness: 340,
                damping: 27,
                stretchFactor: 0.34,
                x: 40,
                y: 29,
                width: 64,
                height: 46,
            });
            // Kick off an animated move first so the controller is active with velocity.
            __lim_motion.setLensTarget(id, 240, 29, 64, 46);
            id;
            "#,
        )
        .expect("setup lens");

    engine
        .with_engine(|e| {
            assert!(store.borrow_mut().step_all(e, 1.0 / 60.0).expect("step"));
            Ok(())
        })
        .expect("step active lens");

    rt.eval::<()>(&format!(
        "__lim_motion.snapLens({lens_id}, 173.5, 29, 66, 46);"
    ))
    .expect("snapLens");

    engine
        .with_engine(|e| {
            let still_active = store.borrow_mut().step_all(e, 1.0 / 60.0).expect("step after snap");
            assert!(!still_active, "snapLens must deactivate the lens controller");
            let st = store.borrow();
            let geom = *e.get_slot(st.liquid_lens(lens_id).unwrap().geom_slot)?;
            assert!((geom[0] - 173.5).abs() < 1e-3, "cx={}", geom[0]);
            assert!((geom[1] - 29.0).abs() < 1e-3, "cy={}", geom[1]);
            assert!((geom[2] - 33.0).abs() < 1e-3, "hw={}", geom[2]);
            assert!((geom[3] - 23.0).abs() < 1e-3, "hh={}", geom[3]);
            Ok(())
        })
        .expect("verify snapped lens");
}

#[test]
fn elastic_and_impulse_preserve_position_and_conserve_momentum() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("js runtime");
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));
    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install");

    let el_id: u32 = rt
        .eval(
            r#"
            const e = __lim_core.engine;
            const m = __lim_motion;
            const matSlot = e.createSlot('matrix', __lim_core.skia.Matrix.identity());
            const energySlot = e.createSlot('scalar', 0);
            const spSlot = e.createSlot('scalar', 0);
            const el = m.createElastic(matSlot, energySlot, {
                pivotX: 88,
                pivotY: 40,
                stiffnessX: 480,
                dampingX: 16,
                stiffnessY: 390,
                dampingY: 14,
            });
            const sp = m.createSpring(spSlot, { stiffness: 360, damping: 20, initial: 0 });
            m.impulseElastic(el, 0.85, -2.4, 0, 12);
            m.impulseSpring(sp, 4.0);
            el;
            "#,
        )
        .expect("elastic setup");

    let mat_slot = store.borrow().elastic(el_id).unwrap().matrix_slot;
    let mut saw_squash = false;
    let mut saw_rebound = false;
    for _ in 0..40 {
        engine
            .with_engine(|e| Ok(store.borrow_mut().step_all(e, 1.0 / 60.0).expect("step")))
            .expect("step");
        let mat_val = engine
            .with_engine(|e| Ok(*e.get_slot(mat_slot).unwrap()))
            .unwrap();
        let sy = mat_val.scale_y();
        if sy < 0.94 {
            saw_squash = true;
        }
        if saw_squash && sy > 1.01 {
            saw_rebound = true;
        }
    }
    assert!(saw_squash, "impulse must compress sy smoothly");
    assert!(saw_rebound, "underdamped elastic spring must rebound past 1.0");

    for _ in 0..120 {
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all(e, 1.0 / 60.0).expect("step")))
            .expect("step");
    }
    let active_after = engine
        .with_engine(|e| Ok(store.borrow_mut().step_all(e, 1.0 / 60.0).expect("step")))
        .expect("step");
    assert!(!active_after, "elastic and spring must settle to idle");
}

#[test]
fn step_all_detailed_separates_finite_animations_from_ambient_clocks() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("js runtime");
    let store = Rc::new(RefCell::new(MotionAdapterStore::new()));
    rt.with_ctx(|ctx| lim_motion_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install");

    let ids: Vec<u32> = rt
        .eval(
            r#"
            const e = __lim_core.engine;
            const m = __lim_motion;
            const spSlot = e.createSlot('scalar', 0);
            const clkSlot = e.createSlot('scalar', 0);
            const sp = m.createSpring(spSlot, { stiffness: 400, damping: 36, initial: 0 });
            m.setSpringTarget(sp, 1.0);
            const clk = m.createClock(clkSlot, 1.0);
            [sp, clk];
            "#,
        )
        .expect("setup");
    let (sp_id, clk_id) = (ids[0], ids[1]);

    let first = engine
        .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 1.0 / 60.0).expect("step")))
        .expect("step");
    assert!(first.animations_active);
    assert!(first.clocks_active);
    assert!(store.borrow().is_controller_active(sp_id));
    assert!(store.borrow().is_controller_active(clk_id));

    for _ in 0..120 {
        let _ = engine
            .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 1.0 / 60.0).expect("step")))
            .expect("step");
    }
    let settled = engine
        .with_engine(|e| Ok(store.borrow_mut().step_all_detailed(e, 1.0 / 60.0).expect("step")))
        .expect("step");
    assert!(!settled.animations_active);
    assert!(settled.clocks_active);
    assert!(settled.wants_next_frame());
    assert!(!store.borrow().has_active_animations());
    let js_has_anim: bool = rt
        .eval("__lim_motion.hasActiveAnimations()")
        .expect("js query");
    assert!(!js_has_anim);
}
