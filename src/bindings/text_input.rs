//! QuickJS text input adapter and host IME synchronization bridge.
//!
//! Delegates `__lim_text_input` installation directly to `lim-text-input-rquickjs`
//! and provides pure, UTF-16-safe bidirectional synchronization helpers between
//! `lim_input::ImeState` and `TextInputAdapterStore` with zero echo loops.

#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc};

use anyhow::Result;
use lim_input::{ImeSelection, ImeState, Utf16Range};
use lim_rquickjs::rquickjs::{self, Ctx};
use lim_text_input::{
    TextAffinity, TextEditAction, TextEditEffects, TextEditingValue, TextInputError, TextRange,
    TextSelection, utf16_len, utf16_range_to_utf8, utf16_to_utf8,
};

pub(crate) use lim_text_input_rquickjs::TextInputAdapterStore;

const fn to_input_affinity(affinity: TextAffinity) -> lim_input::TextAffinity {
    match affinity {
        TextAffinity::Upstream => lim_input::TextAffinity::Upstream,
        TextAffinity::Downstream => lim_input::TextAffinity::Downstream,
    }
}

const fn from_input_affinity(affinity: lim_input::TextAffinity) -> TextAffinity {
    match affinity {
        lim_input::TextAffinity::Upstream => TextAffinity::Upstream,
        lim_input::TextAffinity::Downstream => TextAffinity::Downstream,
    }
}

fn value_to_ime_state(val: &TextEditingValue) -> ImeState {
    ImeState {
        text: val.text.clone(),
        selection: Some(ImeSelection::with_affinity(
            val.selection.base,
            val.selection.extent,
            to_input_affinity(val.selection.affinity),
        )),
        composing: val.composing.map(|r| Utf16Range::new(r.start, r.end)),
    }
}

/// Installs the global `__lim_text_input` namespace backed by `store`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<TextInputAdapterStore>>,
) -> rquickjs::Result<()> {
    lim_text_input_rquickjs::install(ctx, store)
}

/// Tracks the currently focused TS text input controller for host `HostIo` / `ImeEvent`
/// routing without coupling `TextInputAdapterStore` to application state.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActiveTextFieldBridge {
    pub(crate) active_controller_id: Option<u32>,
}

#[cfg_attr(not(test), allow(dead_code))]
impl ActiveTextFieldBridge {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            active_controller_id: None,
        }
    }

    pub(crate) fn set_active(&mut self, id: Option<u32>) {
        self.active_controller_id = id;
    }

    #[must_use]
    pub(crate) const fn active(&self) -> Option<u32> {
        self.active_controller_id
    }

    pub(crate) fn clear(&mut self) {
        self.active_controller_id = None;
    }

    #[must_use]
    pub(crate) fn to_ime_state(&self, store: &TextInputAdapterStore) -> Option<ImeState> {
        to_ime_state(store, self.active_controller_id?)
    }

    pub(crate) fn apply_host_ime_state(
        &self,
        store: &mut TextInputAdapterStore,
        state: ImeState,
    ) -> Result<Option<(TextEditEffects, ImeState)>> {
        let Some(id) = self.active_controller_id else {
            return Ok(None);
        };
        apply_host_ime_state(store, id, state)
    }

    pub(crate) fn apply_host_edit_command(
        &self,
        store: &mut TextInputAdapterStore,
        action: TextEditAction,
    ) -> Result<Option<(TextEditEffects, ImeState)>> {
        let Some(id) = self.active_controller_id else {
            return Ok(None);
        };
        apply_host_edit_command(store, id, action)
    }

    pub(crate) fn cancel_composing(&self, store: &mut TextInputAdapterStore) -> Option<ImeState> {
        cancel_composing(store, self.active_controller_id?)
    }
}

/// Converts the authoritative [`TextEditingValue`] for controller `id` into a UTF-16
/// [`ImeState`] snapshot preserving selection direction, affinity, and composing range.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub(crate) fn to_ime_state(store: &TextInputAdapterStore, id: u32) -> Option<ImeState> {
    store.value(id).map(value_to_ime_state)
}

/// Applies an authoritative host [`ImeState`] update to controller `id` via
/// `TextEditingController::apply_ime_value`, returning the resulting effects (with
/// `sync_to_ime == false` unless config sanitization altered the input, preventing echo
/// loops) and the normalized [`ImeState`].
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn apply_host_ime_state(
    store: &mut TextInputAdapterStore,
    id: u32,
    state: ImeState,
) -> Result<Option<(TextEditEffects, ImeState)>> {
    let Some(ctrl) = store.get_mut(id) else {
        return Ok(None);
    };
    if ctrl.config().read_only {
        return Err(TextInputError::ReadOnly.into());
    }
    let selection = match state.selection {
        Some(sel) => {
            TextSelection::with_affinity(sel.base, sel.extent, from_input_affinity(sel.affinity))
        }
        None => TextSelection::collapsed(utf16_len(&state.text)),
    };
    let composing = match state.composing {
        Some(r) if r.is_collapsed() => {
            utf16_to_utf8(&state.text, r.start)?;
            None
        }
        Some(r) => Some(TextRange::new(r.start, r.end)),
        None => None,
    };
    let effects = ctrl.apply_ime_value(TextEditingValue {
        text: state.text,
        selection,
        composing,
    })?;
    let normalized = value_to_ime_state(ctrl.value());
    Ok(Some((effects, normalized)))
}

/// Applies a host-originated [`TextEditAction`] to controller `id` and returns the
/// resulting effects alongside the normalized [`ImeState`].
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn apply_host_edit_command(
    store: &mut TextInputAdapterStore,
    id: u32,
    action: TextEditAction,
) -> Result<Option<(TextEditEffects, ImeState)>> {
    let Some(ctrl) = store.get_mut(id) else {
        return Ok(None);
    };
    let effects = ctrl.apply_action(action)?;
    let normalized = value_to_ime_state(ctrl.value());
    Ok(Some((effects, normalized)))
}

/// Removes any uncommitted IME composing range on UTF-16 scalar boundaries and collapses
/// the caret back to the composing start offset (e.g. on blur or window occlusion).
///
/// Returns `Some(normalized_state)` when an active composing range was stripped, or `None`
/// if the controller does not exist, is read-only, or had no composing range.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn cancel_composing(store: &mut TextInputAdapterStore, id: u32) -> Option<ImeState> {
    let ctrl = store.get_mut(id)?;
    if ctrl.config().read_only {
        return None;
    }
    let comp = ctrl.value().composing?;
    let byte_range = utf16_range_to_utf8(&ctrl.value().text, comp).ok()?;
    let mut clean = ctrl.value().text.clone();
    clean.replace_range(byte_range, "");
    let next = TextEditingValue {
        text: clean,
        selection: TextSelection::collapsed(comp.start),
        composing: None,
    };
    ctrl.set_value(next).ok()?;
    Some(value_to_ime_state(ctrl.value()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};
    use lim_text_input::TextDocumentConfig;
    use lim_ui_core::UiEngine;

    fn setup_runtime() -> Result<(LimJsRuntime, Rc<RefCell<TextInputAdapterStore>>)> {
        let handle = EngineHandle::new(UiEngine::new());
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(TextInputAdapterStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install text_input failed: {e}"))?;
        }
        Ok((vm, store))
    }

    #[test]
    fn installs_lim_text_input_global_and_round_trips_js_and_host_state() -> Result<()> {
        let (vm, store) = setup_runtime()?;

        let id: u32 = vm.eval(
            r#"(() => {
                const id = __lim_text_input.create({ multiline: false, maxUtf16Len: 16 });
                __lim_text_input.setValue(id, '你好🌱', 4, 1, 'upstream', 1, 4);
                return id;
            })()"#,
        )?;
        assert_eq!(store.borrow().len(), 1);

        let ime = to_ime_state(&store.borrow(), id).expect("controller exists");
        assert_eq!(ime.text, "你好🌱");
        assert_eq!(
            ime.selection,
            Some(ImeSelection::with_affinity(
                4,
                1,
                lim_input::TextAffinity::Upstream
            ))
        );
        assert_eq!(ime.composing, Some(Utf16Range::new(1, 4)));

        let destroyed: bool = vm.eval(&format!("__lim_text_input.destroy({id})"))?;
        assert!(destroyed);
        assert!(store.borrow().is_empty());
        assert!(to_ime_state(&store.borrow(), id).is_none());
        Ok(())
    }

    #[test]
    fn host_ime_sync_prevents_echo_loops_and_sanitizes_single_line_and_max_len() -> Result<()> {
        let mut store = TextInputAdapterStore::new();
        let id = store.create(TextDocumentConfig {
            multiline: false,
            read_only: false,
            obscure: false,
            max_utf16_len: Some(6),
            max_undo_steps: 16,
        })?;
        let mut bridge = ActiveTextFieldBridge::new();
        assert_eq!(bridge.active(), None);
        assert!(bridge.to_ime_state(&store).is_none());

        bridge.set_active(Some(id));
        assert_eq!(bridge.active(), Some(id));

        // 1. Clean IME composing update must NOT set `sync_to_ime` (zero echo loop).
        let (fx, state) = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "你好🌱ni".to_owned(),
                    selection: Some(ImeSelection::collapsed(6)),
                    composing: Some(Utf16Range::new(4, 6)),
                },
            )?
            .expect("active controller");
        assert!(fx.text_changed);
        assert!(fx.composing_changed);
        assert!(!fx.sync_to_ime);
        assert_eq!(state.text, "你好🌱ni");
        assert_eq!(state.composing, Some(Utf16Range::new(4, 6)));

        // 2. Surrogate-splitting UTF-16 offset (3 lands inside '🌱' at 2..4) must be rejected.
        let err = bridge.apply_host_ime_state(
            &mut store,
            ImeState {
                text: "你好🌱".to_owned(),
                selection: Some(ImeSelection::collapsed(3)),
                composing: None,
            },
        );
        assert!(err.is_err());
        assert_eq!(bridge.to_ime_state(&store).unwrap().text, "你好🌱ni");

        // 3. Single-line newline sanitization remaps offsets and requests IME correction.
        let (fx, state) = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "你\n好🌱".to_owned(),
                    selection: Some(ImeSelection::new(5, 2)),
                    composing: None,
                },
            )?
            .expect("active controller");
        assert!(fx.sync_to_ime);
        assert_eq!(state.text, "你好🌱");
        assert_eq!(state.selection, Some(ImeSelection::new(4, 1)));
        assert_eq!(state.composing, None);

        // 4. Truncation at `max_utf16_len = 6` must never split a 2-unit emoji surrogate pair.
        let (fx, state) = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "abcde🌱".to_owned(),
                    selection: Some(ImeSelection::collapsed(7)),
                    composing: None,
                },
            )?
            .expect("active controller");
        assert!(fx.sync_to_ime);
        assert_eq!(state.text, "abcde");
        assert_eq!(state.selection, Some(ImeSelection::collapsed(5)));

        bridge.clear();
        assert_eq!(bridge.active(), None);
        assert!(
            bridge
                .apply_host_ime_state(&mut store, ImeState::from_text_end("ignored"))?
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn host_edit_commands_and_cancel_composing_preserve_utf16_boundaries() -> Result<()> {
        let mut store = TextInputAdapterStore::new();
        let id = store.create(TextDocumentConfig::default())?;
        let mut bridge = ActiveTextFieldBridge::new();
        bridge.set_active(Some(id));

        let (fx, state) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::InsertText("你好🌱".to_owned()))?
            .expect("active controller");
        assert!(fx.text_changed);
        assert!(fx.sync_to_ime);
        assert_eq!(state.text, "你好🌱");
        assert_eq!(state.selection, Some(ImeSelection::collapsed(4)));

        // Active IME composition after an emoji surrogate pair.
        let _ = bridge
            .apply_host_ime_state(
                &mut store,
                ImeState {
                    text: "你好🌱ni".to_owned(),
                    selection: Some(ImeSelection::collapsed(6)),
                    composing: Some(Utf16Range::new(4, 6)),
                },
            )?
            .expect("active controller");

        let cancelled = bridge
            .cancel_composing(&mut store)
            .expect("composing should be stripped");
        assert_eq!(cancelled.text, "你好🌱");
        assert_eq!(cancelled.selection, Some(ImeSelection::collapsed(4)));
        assert_eq!(cancelled.composing, None);
        // Second cancel when no composing is active returns None.
        assert!(bridge.cancel_composing(&mut store).is_none());

        // SelectAll + Copy + Undo / Redo round-trip.
        let (_, sel_all) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::SelectAll)?
            .expect("active controller");
        assert_eq!(sel_all.selection, Some(ImeSelection::new(0, 4)));

        let (copy_fx, _) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Copy)?
            .expect("active controller");
        assert_eq!(copy_fx.clipboard_write.as_deref(), Some("你好🌱"));

        let (cut_fx, after_cut) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Cut)?
            .expect("active controller");
        assert_eq!(cut_fx.clipboard_write.as_deref(), Some("你好🌱"));
        assert_eq!(after_cut.text, "");

        let (_, after_undo) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Undo)?
            .expect("active controller");
        assert_eq!(after_undo.text, "你好🌱");

        let (_, after_redo) = bridge
            .apply_host_edit_command(&mut store, TextEditAction::Redo)?
            .expect("active controller");
        assert_eq!(after_redo.text, "");

        // Read-only controller rejects mutating host IME and edit commands while permitting Copy.
        let ro_id = store.create(TextDocumentConfig {
            read_only: true,
            ..TextDocumentConfig::default()
        })?;
        store.get_mut(ro_id).unwrap().set_text("readonly");
        assert!(apply_host_ime_state(&mut store, ro_id, ImeState::from_text_end("edit")).is_err());
        assert!(
            apply_host_edit_command(&mut store, ro_id, TextEditAction::DeleteBackward).is_err()
        );
        let _ = apply_host_edit_command(&mut store, ro_id, TextEditAction::SelectAll)?;
        let (ro_copy, _) = apply_host_edit_command(&mut store, ro_id, TextEditAction::Copy)?
            .expect("read-only controller");
        assert_eq!(ro_copy.clipboard_write.as_deref(), Some("readonly"));
        assert!(cancel_composing(&mut store, ro_id).is_none());

        // Unknown controller IDs cleanly return None.
        assert!(apply_host_ime_state(&mut store, 9999, ImeState::empty())?.is_none());
        assert!(apply_host_edit_command(&mut store, 9999, TextEditAction::SelectAll)?.is_none());
        assert!(cancel_composing(&mut store, 9999).is_none());
        Ok(())
    }
}
