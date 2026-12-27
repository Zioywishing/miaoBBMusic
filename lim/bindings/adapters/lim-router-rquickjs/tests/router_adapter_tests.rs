use std::cell::RefCell;
use std::rc::Rc;

use lim_router_rquickjs::RouterAdapterStore;
use lim_rquickjs::lim_ui_core::UiEngine;
use lim_rquickjs::{EngineHandle, LimJsRuntime};

#[test]
fn router_adapter_tabs_stacks_interactive_pop_and_errors() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(RouterAdapterStore::new()));

    rt.with_ctx(|ctx| lim_router_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store)))
        .expect("install __lim_router");

    let ok: bool = rt
        .eval(
            r#"
            const nav = __lim_router.createTabNav(
                ['/curated', '/cinema', '/archive', '/atelier'],
                '/curated'
            );

            let st = __lim_router.state(nav);
            if (st.activeTab !== '/curated' || st.depth !== 1 || st.stack[0] !== '/curated') {
                throw new Error("unexpected initial router state: " + JSON.stringify(st));
            }

            // Push 5-level VERRE depth on /curated tab
            __lim_router.push(nav, '/monograph/1');
            __lim_router.push(nav, '/monograph/1/plate/3');
            __lim_router.push(nav, '/monograph/1/plate/3/inspector');
            __lim_router.push(nav, '/monograph/1/plate/3/compare');
            st = __lim_router.state(nav);
            if (st.depth !== 5) throw new Error("expected depth 5, got " + st.depth);

            // Switch to /cinema tab -> independent history preserved
            __lim_router.selectTab(nav, '/cinema');
            __lim_router.push(nav, '/cinema/reel-42');
            __lim_router.replace(nav, '/cinema/reel-99');
            st = __lim_router.state(nav);
            if (st.activeTab !== '/cinema' || st.depth !== 2 || st.stack[1] !== '/cinema/reel-99') {
                throw new Error("unexpected /cinema state: " + JSON.stringify(st));
            }

            // Interactive pop: begin -> update -> cancel -> stack intact!
            const tid1 = __lim_router.beginInteractivePop(nav);
            __lim_router.updateInteractivePop(nav, tid1, 0.45);

            // Structural push during active interactive pop must fail explicitly
            let lockThrew = false;
            try {
                __lim_router.push(nav, '/blocked');
            } catch (e) {
                lockThrew = String(e.message).includes("RouteError");
            }
            if (!lockThrew) throw new Error("expected push during transition to throw");

            // Invalid progress > 1.0 must fail explicitly
            let badProgThrew = false;
            try {
                __lim_router.updateInteractivePop(nav, tid1, 1.5);
            } catch (e) {
                badProgThrew = String(e.message).includes("RouteError");
            }
            if (!badProgThrew) throw new Error("expected progress 1.5 to throw");

            __lim_router.cancel(nav, tid1);
            if (__lim_router.state(nav).depth !== 2) throw new Error("cancel must preserve depth 2");

            // Interactive pop: begin -> update -> commit -> pops top route!
            const tid2 = __lim_router.beginInteractivePop(nav);
            __lim_router.updateInteractivePop(nav, tid2, 1.0);
            const popped = __lim_router.commit(nav, tid2);
            if (popped !== '/cinema/reel-99') throw new Error("expected committed pop '/cinema/reel-99'");
            if (__lim_router.state(nav).depth !== 1) throw new Error("expected depth 1 after commit");

            // Popping root must fail explicitly
            let rootPopThrew = false;
            try {
                __lim_router.pop(nav);
            } catch (e) {
                rootPopThrew = String(e.message).includes("RouteError");
            }
            if (!rootPopThrew) throw new Error("expected popping root to throw");

            // Switch back to /curated -> depth 5 preserved, regular pop works
            __lim_router.selectTab(nav, '/curated');
            const poppedCompare = __lim_router.pop(nav);
            if (poppedCompare !== '/monograph/1/plate/3/compare') {
                throw new Error("expected popped compare route");
            }
            if (__lim_router.state(nav).depth !== 4) throw new Error("expected depth 4");

            // Reject duplicate tabs & unknown initial tab explicitly
            let dupThrew = false;
            try {
                __lim_router.createTabNav(['/a', '/a'], '/a');
            } catch (e) {
                dupThrew = String(e.message).includes("RouteError");
            }
            if (!dupThrew) throw new Error("expected duplicate tabs to throw");

            let unknownTabThrew = false;
            try {
                __lim_router.selectTab(nav, '/missing');
            } catch (e) {
                unknownTabThrew = String(e.message).includes("RouteError");
            }
            if (!unknownTabThrew) throw new Error("expected unknown tab to throw");

            // Destroy and verify stale handle fails
            __lim_router.destroy(nav);
            let staleThrew = false;
            try {
                __lim_router.state(nav);
            } catch (e) {
                staleThrew = String(e.message).includes("InvalidHandle");
            }
            if (!staleThrew) throw new Error("expected destroyed router to throw");

            true;
            "#,
        )
        .expect("eval router adapter test");

    assert!(ok);
    assert!(store.borrow().is_empty());
}
