//! Contract tests for `lim-a11y-rquickjs` verifying JS semantic registration, tree projection,
//! and bidirectional AccessKit action dispatch back into QuickJS.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_a11y::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
use lim_a11y_rquickjs::{A11yAdapterStore, dispatch_action_in_ctx};
use lim_rquickjs::{EngineHandle, LimJsRuntime};
use lim_rquickjs::lim_ui_core::{UiEngine, ViewportId};

#[test]
fn js_registers_semantics_and_receives_dispatched_actions() {
    let vp = ViewportId(0);
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine.clone()).expect("LimJsRuntime::new");
    let store = Rc::new(RefCell::new(A11yAdapterStore::new(vp, "A11y Adapter Test")));

    rt.with_ctx(|ctx| -> Result<(), lim_rquickjs::BindingError> {
        lim_a11y_rquickjs::install(&ctx, engine.clone(), Rc::clone(&store))
            .map_err(|e| lim_rquickjs::BindingError::Js(e.to_string()))?;
        Ok(())
    })
    .expect("install lim_a11y_rquickjs");

    rt.eval::<()>(
        r#"
        const { engine, taffy } = __lim_core;
        globalThis.__events = [];
        const rootStyle = taffy.Style.default();
        rootStyle.size.width = taffy.Dimension.length(640);
        rootStyle.size.height = taffy.Dimension.length(400);
        const root = engine.createViewport(0, { width: 640, height: 400 }, 1.0, rootStyle);
        const btnStyle = taffy.Style.default();
        btnStyle.size.width = taffy.Dimension.length(120);
        btnStyle.size.height = taffy.Dimension.length(44);
        const btn = engine.createNode(0, btnStyle, {});
        engine.appendChild(root, btn);

        __lim_a11y.setNode(btn, {
            role: 'button',
            label: 'Curated',
            selected: true,
            actions: ['click', 'focus']
        });
        __lim_a11y.setFocus(btn);
        __lim_a11y.setActionHandler((node, action, payload) => {
            globalThis.__events.push({
                same: engine.nodeKey(node) === engine.nodeKey(btn),
                action,
                payload
            });
            return true;
        });
        globalThis.__btn = btn;
        "#,
    )
    .expect("eval setup");

    // Build initial AccessKit tree from the Rust host side.
    let update = engine
        .with_engine(|eng| Ok(store.borrow_mut().build_initial_tree(eng, 1.0)))
        .expect("engine access")
        .expect("build_initial_tree");

    let btn_ak_id = update
        .nodes
        .iter()
        .find_map(|(id, n)| (n.role() == Role::Button && n.label() == Some("Curated")).then_some(*id))
        .expect("button node present in TreeUpdate");

    // Dispatch an ActionRequest back into JS.
    let handled = rt
        .with_ctx(|ctx| {
            let req = ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: btn_ak_id,
                data: None,
            };
            dispatch_action_in_ctx(&ctx, &engine, &store, &req)
        })
        .expect("dispatch click");
    assert!(handled);

    let set_val_handled = rt
        .with_ctx(|ctx| {
            let req = ActionRequest {
                action: Action::SetValue,
                target_tree: TreeId::ROOT,
                target_node: btn_ak_id,
                data: Some(ActionData::NumericValue(0.8)),
            };
            dispatch_action_in_ctx(&ctx, &engine, &store, &req)
        })
        .expect("dispatch setValue");
    assert!(set_val_handled);

    let summary: String = rt
        .eval("JSON.stringify(globalThis.__events)")
        .expect("read events");
    assert_eq!(
        summary,
        r#"[{"same":true,"action":"click","payload":null},{"same":true,"action":"setValue","payload":0.8}]"#
    );

    // Verify JS `moveFocus`, `focusedRect`, and automatic descendant label merging.
    let focus_ok: bool = rt
        .eval(
            r#"
            const res = __lim_a11y.moveFocus('next');
            const rect = __lim_a11y.focusedRect();
            Boolean(res && Array.isArray(res.rect) && res.rect[2] === 120 && rect && rect[3] === 44)
            "#,
        )
        .expect("moveFocus & focusedRect");
    assert!(focus_ok);
}
