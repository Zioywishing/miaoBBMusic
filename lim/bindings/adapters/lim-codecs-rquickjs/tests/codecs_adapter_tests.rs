use std::cell::RefCell;
use std::rc::Rc;

use lim_codecs_rquickjs::CodecsAdapterStore;
use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId};
use lim_rquickjs::{EngineHandle, LimJsRuntime};

#[test]
fn codecs_adapter_cinema_fft_parade_zero_layout_and_gpu_context_loss_recovery() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(CodecsAdapterStore::new()));

    rt.with_ctx(|ctx| lim_codecs_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_codecs");

    let player_id: u32 = rt
        .eval(
            r#"
            const { engine, taffy } = __lim_core;

            const rootStyle = taffy.Style.default();
            rootStyle.size.width = taffy.Dimension.length(320);
            rootStyle.size.height = taffy.Dimension.length(180);
            const root = engine.createViewport(1, { width: 320, height: 180 }, 1.0, rootStyle);

            globalThis.__frameSlot = engine.createSlot('image', null);
            globalThis.__paradeSlot = engine.createSlot('image', null);
            globalThis.__fftSlots = [];
            for (let i = 0; i < 8; i++) {
                globalThis.__fftSlots.push(engine.createSlot('vec4', [0, 0, 0, 0]));
            }

            const videoNode = engine.createNode(1, rootStyle, {
                content: [{ op: 'image', source: globalThis.__frameSlot }],
            });
            engine.appendChild(root, videoNode);

            const caps = __lim_codecs.capabilities();
            if (caps.hardwareAccelerated !== false) {
                throw new Error("default test factory must honestly report non-hardware");
            }

            const id = __lim_codecs.createCinemaPlayer(
                globalThis.__frameSlot,
                globalThis.__fftSlots,
                globalThis.__paradeSlot,
                {
                    width: 64,
                    height: 36,
                    durationSecs: 2.0,
                    fps: 24,
                    seed: 7,
                    autoplay: true,
                    looping: true,
                }
            );

            const st0 = __lim_codecs.state(id);
            if (!st0.playing || Math.abs(st0.durationSecs - 2.0) > 1e-3) {
                throw new Error("unexpected initial state: " + JSON.stringify(st0));
            }

            let energy = 0;
            for (const s of globalThis.__fftSlots) {
                const v = engine.getSlot(s);
                energy += v[0] + v[1] + v[2] + v[3];
            }
            if (!(energy > 0)) {
                throw new Error("expected non-zero initial FFT energy");
            }

            __lim_codecs.togglePlay(id);
            if (__lim_codecs.state(id).playing) throw new Error("expected paused after togglePlay");
            __lim_codecs.seek(id, 0.5);
            if (Math.abs(__lim_codecs.state(id).timeSecs - 0.5) > 1e-3) {
                throw new Error("expected seek to 0.5s");
            }
            __lim_codecs.play(id);
            if (!__lim_codecs.state(id).playing) throw new Error("expected playing after play()");

            let badSeekThrew = false;
            try {
                __lim_codecs.seek(id, -1.0);
            } catch (e) {
                badSeekThrew = String(e.message).includes("CodecError");
            }
            if (!badSeekThrew) throw new Error("expected negative seek to throw");

            id;
            "#,
        )
        .expect("eval codecs setup");

    let baseline = engine
        .with_engine(|e| {
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            e.viewport_stats(ViewportId(1))
        })
        .expect("baseline frame");

    for _ in 0..240 {
        engine
            .with_engine(|e| {
                let active = store.borrow_mut().step_all(e, 1.0 / 120.0).expect("step_all");
                assert!(active, "looping player must remain active");
                let prepared = e.prepare_frame(ViewportId(1))?;
                prepared.commit_frame();
                Ok(())
            })
            .expect("step frame");
    }

    let after = engine
        .with_engine(|e| e.viewport_stats(ViewportId(1)))
        .expect("stats after");
    assert_eq!(after.total_layout_passes, baseline.total_layout_passes);
    assert_eq!(after.total_plan_compiles, baseline.total_plan_compiles);

    engine
        .with_engine(|e| {
            e.on_gpu_context_lost();
            store.borrow_mut().on_gpu_context_lost(e);
            let active = store
                .borrow_mut()
                .step_all(e, 1.0 / 120.0)
                .expect("post-loss step");
            assert!(active);
            let prepared = e.prepare_frame(ViewportId(1))?;
            prepared.commit_frame();
            Ok(())
        })
        .expect("gpu context loss recovery");

    let ok: bool = rt
        .eval(&format!(
            r#"
            const frameImg = __lim_core.engine.getSlot(globalThis.__frameSlot);
            const paradeImg = __lim_core.engine.getSlot(globalThis.__paradeSlot);
            if (frameImg === null) throw new Error("frame slot must be repopulated after GPU loss");
            if (paradeImg === null) throw new Error("parade slot must be repopulated after GPU loss");

            __lim_codecs.pause({player_id});
            if (__lim_codecs.state({player_id}).playing) throw new Error("expected paused");

            __lim_codecs.destroy({player_id});
            let staleThrew = false;
            try {{
                __lim_codecs.state({player_id});
            }} catch (e) {{
                staleThrew = String(e.message).includes("InvalidHandle");
            }}
            if (!staleThrew) throw new Error("expected stale player state() to throw");
            true;
            "#
        ))
        .expect("verify recovery and destroy");
    assert!(ok);
    assert!(store.borrow().is_empty());
}
