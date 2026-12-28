use std::cell::RefCell;
use std::rc::Rc;

use lim_rquickjs::lim_ui_core::UiEngine;
use lim_rquickjs::{EngineHandle, LimJsRuntime};
use lim_text_input::TextDocumentConfig;
use lim_text_input_rquickjs::TextInputAdapterStore;

#[test]
fn text_input_adapter_js_lifecycle_editing_ime_zero_echo_and_errors() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextInputAdapterStore::new()));

    rt.with_ctx(|ctx| lim_text_input_rquickjs::install(&ctx, Rc::clone(&store)))
        .expect("install __lim_text_input");

    let id: u32 = rt
        .eval(
            r#"
            const id = __lim_text_input.create({
                multiline: false,
                maxUtf16Len: 20,
                maxUndoSteps: 16,
            });

            const insFx = __lim_text_input.applyAction(id, "insertText", "hello😀 world");
            if (!insFx.textChanged || !insFx.selectionChanged || !insFx.syncToIme || insFx.clipboardWrite !== null || insFx.requestPaste) {
                throw new Error("unexpected insertText effects: " + JSON.stringify(insFx));
            }

            let val = __lim_text_input.value(id);
            if (
                val.text !== "hello😀 world" ||
                val.selectionBase !== 13 ||
                val.selectionExtent !== 13 ||
                val.affinity !== "downstream" ||
                val.composingStart !== null ||
                val.composingEnd !== null ||
                !val.canUndo ||
                val.canRedo
            ) {
                throw new Error("unexpected value after insert: " + JSON.stringify(val));
            }

            // Select last word, copy, cut, paste, undo, redo
            __lim_text_input.applyAction(id, "moveWordLeft", { select: true });
            const copyFx = __lim_text_input.applyAction(id, "copy");
            if (copyFx.clipboardWrite !== "world") {
                throw new Error("expected clipboardWrite='world', got " + copyFx.clipboardWrite);
            }
            const cutFx = __lim_text_input.applyAction(id, "cut");
            if (cutFx.clipboardWrite !== "world" || __lim_text_input.value(id).text !== "hello😀 ") {
                throw new Error("cut failed");
            }
            __lim_text_input.applyAction(id, "paste", "LIM");
            if (__lim_text_input.value(id).text !== "hello😀 LIM") {
                throw new Error("paste failed");
            }
            __lim_text_input.applyAction(id, "undo");
            if (__lim_text_input.value(id).text !== "hello😀 ") {
                throw new Error("undo failed");
            }
            __lim_text_input.applyAction(id, "redo");
            if (__lim_text_input.value(id).text !== "hello😀 LIM") {
                throw new Error("redo failed");
            }

            // Authoritative IME update: zero echo loop (syncToIme === false)
            const imeFx = __lim_text_input.applyImeValue(id, "hello 😀ni", 10, 10, "upstream", 8, 10);
            if (!imeFx.textChanged || !imeFx.composingChanged || imeFx.syncToIme) {
                throw new Error("expected clean applyImeValue without echo: " + JSON.stringify(imeFx));
            }
            val = __lim_text_input.value(id);
            if (val.affinity !== "upstream" || val.composingStart !== 8 || val.composingEnd !== 10) {
                throw new Error("unexpected value after applyImeValue: " + JSON.stringify(val));
            }

            // Commit via applyImeValue -> syncToIme === false
            const commitFx = __lim_text_input.applyImeValue(id, "hello 😀你", 9, 9, "downstream", null, null);
            if (!commitFx.textChanged || !commitFx.composingChanged || commitFx.syncToIme) {
                throw new Error("expected clean IME commit without echo: " + JSON.stringify(commitFx));
            }

            // setValue programmatic update -> syncToIme === true
            const svFx = __lim_text_input.setValue(id, "hello 😀", 0, 5, "upstream", 6, 8);
            if (!svFx.textChanged || !svFx.syncToIme) {
                throw new Error("expected setValue to set syncToIme: " + JSON.stringify(svFx));
            }

            // Explicit errors: mid-surrogate selection, unknown action, invalid affinity
            let threwSurrogate = false;
            try {
                __lim_text_input.setValue(id, "hello 😀", 7, 7);
            } catch (e) {
                threwSurrogate = String(e.message).includes("TextInputError");
            }
            if (!threwSurrogate) throw new Error("expected surrogate error");

            let threwAction = false;
            try {
                __lim_text_input.applyAction(id, "notAnAction");
            } catch (e) {
                threwAction = String(e.message).includes("InvalidSpec");
            }
            if (!threwAction) throw new Error("expected unknown action error");

            let threwAff = false;
            try {
                __lim_text_input.selectPosition(id, 0, "sideways", false);
            } catch (e) {
                threwAff = String(e.message).includes("InvalidSpec");
            }
            if (!threwAff) throw new Error("expected invalid affinity error");

            id;
            "#,
        )
        .expect("eval js text input lifecycle");

    assert_eq!(store.borrow().len(), 1);
    assert!(store.borrow().get(id).is_some());
    assert_eq!(store.borrow().value(id).unwrap().text, "hello 😀");
}

#[test]
fn text_input_adapter_selection_handles_readonly_and_viewport_scroll() {
    let engine = EngineHandle::new(UiEngine::new());
    let rt = LimJsRuntime::new(engine).expect("init LimJsRuntime");
    let store = Rc::new(RefCell::new(TextInputAdapterStore::new()));

    // Create read-only selectable text controller directly from Rust
    let ro_id = store
        .borrow_mut()
        .create(TextDocumentConfig {
            read_only: true,
            ..TextDocumentConfig::default()
        })
        .expect("create read-only controller");
    assert!(!store.borrow().is_empty());

    rt.with_ctx(|ctx| lim_text_input_rquickjs::install(&ctx, Rc::clone(&store)))
        .expect("install __lim_text_input");

    let ok: bool = rt
        .eval(&format!(
            r#"
            const id = {ro_id};
            const setFx = __lim_text_input.setText(id, "alpha beta gamma");
            if (!setFx.textChanged || setFx.syncToIme) {{
                throw new Error("read-only setText should not syncToIme");
            }}

            // selectPosition + selectWord
            __lim_text_input.selectPosition(id, 2, "upstream", false);
            let v = __lim_text_input.value(id);
            if (v.selectionBase !== 2 || v.selectionExtent !== 2 || v.affinity !== "upstream") {{
                throw new Error("selectPosition failed: " + JSON.stringify(v));
            }}
            __lim_text_input.selectWord(id, 6, 10);
            v = __lim_text_input.value(id);
            if (v.selectionBase !== 6 || v.selectionExtent !== 10) {{
                throw new Error("selectWord failed: " + JSON.stringify(v));
            }}

            // Character selection drag
            __lim_text_input.beginSelectionDrag(id, 1, "downstream");
            __lim_text_input.updateSelectionDrag(id, 5, "downstream");
            __lim_text_input.endSelectionDrag(id);
            v = __lim_text_input.value(id);
            if (v.selectionBase !== 1 || v.selectionExtent !== 5) {{
                throw new Error("char selection drag failed: " + JSON.stringify(v));
            }}

            // Word-granularity selection drag (double-tap-drag)
            __lim_text_input.beginWordSelectionDrag(id, 6, 10);
            __lim_text_input.updateSelectionDrag(id, 13, "downstream");
            __lim_text_input.endSelectionDrag(id);
            v = __lim_text_input.value(id);
            if (v.selectionBase !== 6 || v.selectionExtent !== 16) {{
                throw new Error("word selection drag failed: " + JSON.stringify(v));
            }}

            // Handle drag crossover + normalization on endHandleDrag
            __lim_text_input.beginHandleDrag(id, "end");
            __lim_text_input.updateHandleDrag(id, 2, "downstream");
            __lim_text_input.endHandleDrag(id);
            v = __lim_text_input.value(id);
            if (v.selectionBase !== 2 || v.selectionExtent !== 6) {{
                throw new Error("handle drag crossover normalization failed: " + JSON.stringify(v));
            }}

            // Copy works in read-only mode; InsertText / Cut / applyImeValue throw ReadOnly
            const cp = __lim_text_input.applyAction(id, "copy");
            if (cp.clipboardWrite !== "pha ") {{
                throw new Error("expected copy='pha ', got " + JSON.stringify(cp));
            }}
            for (const fn of [
                () => __lim_text_input.applyAction(id, "insertText", "x"),
                () => __lim_text_input.applyAction(id, "cut"),
                () => __lim_text_input.applyAction(id, "deleteBackward"),
                () => __lim_text_input.applyImeValue(id, "x", 1, 1),
            ]) {{
                let threw = false;
                try {{ fn(); }} catch (e) {{ threw = String(e.message).includes("read-only"); }}
                if (!threw) throw new Error("expected read-only error");
            }}

            // Viewport scroll helpers
            const c = __lim_text_input.clampViewportScroll(id, 100, 300, 180, 2);
            if (!c.changed || Math.abs(c.scrollX - 86) > 1e-3) {{
                throw new Error("clampViewportScroll failed: " + JSON.stringify(c));
            }}
            const p = __lim_text_input.panViewportScroll(id, 20, 100, 300);
            if (!p.changed || Math.abs(p.scrollX - 106) > 1e-3) {{
                throw new Error("panViewportScroll failed: " + JSON.stringify(p));
            }}
            const vel = __lim_text_input.autoScrollVelocity(195, 200);
            if (!(vel > 0)) {{
                throw new Error("expected positive autoScrollVelocity, got " + vel);
            }}
            const step = __lim_text_input.stepAutoScroll(id, 0.25, vel, 100, 300);
            if (!step.changed || !(step.scrollX > 106)) {{
                throw new Error("stepAutoScroll failed: " + JSON.stringify(step));
            }}

            if (!__lim_text_input.destroy(id) || __lim_text_input.destroy(id)) {{
                throw new Error("destroy should return true once, then false");
            }}
            true;
            "#
        ))
        .expect("eval selection/handles/scroll test");

    assert!(ok);
    assert!(store.borrow().is_empty());
}
