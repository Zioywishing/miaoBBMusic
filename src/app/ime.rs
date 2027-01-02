//! Authoritative cross-platform IME reconciliation backed by `HostIo` and
//! `ActiveTextFieldBridge` (`lim_text_input::TextEditingController`).
//! Keeps one generational LIM input connection per pure-TS `<TextInput>` across
//! desktop (Winit/macOS) and Android.

use super::*;
use lim_input::{
    EditCommand, ImeAction, ImeCloseReason, ImeConfig, ImeConnectionId, ImeEvent, ImeGeometry,
    ImeSelection, ImeState, InputRect, android_reconcile_editable_for_connection, utf8_to_utf16,
};
use lim_text_input::{TextEditAction, TextEditingValue};
use lim_ui_core::UiEngine;

impl App {
    pub(super) fn active_ts_text_target(
        &self,
    ) -> Option<crate::bindings::text_input::ActiveTextFieldTarget> {
        let bridge = self.scene.script.text_input_bridge().borrow();
        let target = bridge.active_target()?.clone();
        let store = self.scene.script.text_input_store().borrow();
        store.get(target.controller_id).map(|_| target)
    }

    pub(super) fn is_composing(&self) -> bool {
        self.active_ts_text_target().is_some_and(|target| {
            self.scene
                .script
                .text_input_store()
                .borrow()
                .value(target.controller_id)
                .is_some_and(|v| v.composing.is_some())
        })
    }

    pub(super) fn active_input_text(&self) -> Option<String> {
        let target = self.active_ts_text_target()?;
        self.scene
            .script
            .text_input_store()
            .borrow()
            .value(target.controller_id)
            .map(|v| v.text.clone())
    }

    pub(super) fn detach_ts_text_input(&mut self) {
        self.search_focus_pending = false;
        let detached = self
            .scene
            .script
            .text_input_bridge()
            .borrow_mut()
            .detach(None);
        self.pending_ts_text_host_sync = None;
        self.ts_input_text_cache = None;
        if let Some(target) = detached {
            self.pending_ts_text_blur = Some(target.controller_id);
            if let Some(conn) = target.connection_id
                && self.host_io.active_ime_connection() == Some(conn)
            {
                let _ = self.host_io.close_ime(ImeCloseReason::AppClosed);
            }
            if target.search {
                self.search_suggest_composing = false;
                self.search_suggest_synced = false;
                self.search_suggest_direct = false;
            }
            self.dirty = true;
        }
    }

    pub(super) fn blur_ts_text_input(&mut self, engine: &mut UiEngine) -> bool {
        self.search_focus_pending = false;
        let Some(target) = self.active_ts_text_target() else {
            return false;
        };
        let blurred = self
            .scene
            .script
            .text_input_bridge()
            .borrow_mut()
            .blur(target.controller_id);
        self.pending_ts_text_host_sync = None;
        self.pending_ts_text_blur = None;
        self.ts_input_text_cache = None;
        if let Some(conn) = target.connection_id
            && self.host_io.active_ime_connection() == Some(conn)
        {
            let _ = self.host_io.close_ime(ImeCloseReason::AppClosed);
        }
        if target.search {
            self.cancel_suggestions();
            self.search_suggest_composing = false;
            self.search_suggest_synced = false;
            self.search_suggest_direct = false;
        }
        if blurred {
            self.dispatch_ts_text_host_event(engine, "blur", target.controller_id);
            self.invalidate();
        }
        blurred
    }

    pub(super) fn sync_ts_text_input_generation(&mut self) {
        self.search_suggest_composing = false;
        self.search_suggest_synced = false;
        let old_conn = {
            let bridge = self.scene.script.text_input_bridge().borrow();
            bridge.active_target().and_then(|t| t.connection_id)
        };
        let detached_id = self
            .scene
            .script
            .text_input_bridge()
            .borrow_mut()
            .set_page_generation(self.generation);
        if let Some(old_id) = detached_id {
            self.pending_ts_text_host_sync = None;
            self.pending_ts_text_blur = Some(old_id);
            if let Some(conn) = old_conn
                && self.host_io.active_ime_connection() == Some(conn)
            {
                let _ = self.host_io.close_ime(ImeCloseReason::AppClosed);
            }
            self.dirty = true;
        }
    }

    fn ts_ime_config(target: &crate::bindings::text_input::ActiveTextFieldTarget) -> ImeConfig {
        ImeConfig {
            action: if target.search {
                ImeAction::Search
            } else if target.multiline {
                ImeAction::Newline
            } else {
                ImeAction::Done
            },
            multiline: target.multiline,
            ..Default::default()
        }
    }

    pub(super) fn ts_ime_geometry(
        &self,
        engine: &mut UiEngine,
        target: &crate::bindings::text_input::ActiveTextFieldTarget,
    ) -> Option<ImeGeometry> {
        let active = self.active_ts_text_target()?;
        if (active.page_generation, active.controller_id, active.node_id)
            != (target.page_generation, target.controller_id, target.node_id)
        {
            return None;
        }
        let [x, y, w, h] = *engine.get_slot(active.caret?).ok()?;
        if w <= 0. || h <= 0. {
            return None;
        }
        let r = engine
            .spatial_snapshot(self.scene.viewport)
            .ok()?
            .map_rect(Some(active.node_id), None, Rect::from_xywh(x, y, w, h))
            .ok()?;
        Some(ImeGeometry::new(InputRect::new(
            r.left,
            r.top,
            r.width(),
            r.height(),
        )))
    }
    pub(super) fn emit_search_suggest_edit(&mut self, text: &str, composing: bool) {
        if self.screen.route.name != "search" || self.has_active_modal() {
            return;
        }
        if self.search_suggest_synced
            && self.search_suggest_query == text
            && self.search_suggest_composing == composing
        {
            return;
        }
        let direct = crate::projections::search::is_jump(text);
        let direct_changed = direct || self.search_suggest_direct;
        self.suggest_at = None;
        self.search_suggest_query.clear();
        self.search_suggest_query.push_str(text);
        self.search_suggest_composing = composing;
        self.search_suggest_synced = true;
        self.search_suggest_direct = direct;
        self.program_event(json!({
            "type": "edit",
            "page": self.generation,
            "text": text,
            "composing": composing,
            "direct": direct,
        }));
        if direct_changed {
            self.invalidate();
        }
    }

    pub(super) fn notify_ts_search_text_change(
        &mut self,
        target: &crate::bindings::text_input::ActiveTextFieldTarget,
        state: &ImeState,
    ) {
        self.ts_input_text_cache = Some(state.text.clone());
        if target.search {
            self.emit_search_suggest_edit(&state.text, state.composing.is_some());
        }
    }

    pub(super) fn ts_text_target_in_active_modal(&self, engine: &UiEngine) -> bool {
        if !self.has_active_modal() {
            return true;
        }
        if self.updater_modal.is_some()
            || !self.scene.script.ts_overlay_open()
            || !self
                .scene
                .script
                .ts_overlay_kind()
                .is_some_and(crate::script::TsOverlayKind::is_text_input)
        {
            return false;
        }
        let Some(target) = self.active_ts_text_target() else {
            return false;
        };
        let Some(root) = self.scene.script.ts_overlay_modal_root() else {
            return false;
        };
        let mut cursor = Some(target.node_id);
        while let Some(node) = cursor {
            if node == root {
                return true;
            }
            cursor = engine.parent(node).ok().flatten();
        }
        false
    }

    pub(super) fn flush_ts_programmatic_sync(&mut self, engine: &mut UiEngine) {
        let Some(target) = self.active_ts_text_target() else {
            return;
        };
        let dirty = self
            .scene
            .script
            .text_input_bridge()
            .borrow_mut()
            .take_programmatic_dirty();
        if !dirty {
            return;
        }
        let state = {
            let bridge = self.scene.script.text_input_bridge().borrow();
            let store = self.scene.script.text_input_store().borrow();
            bridge.to_ime_state(&store)
        };
        let Some(state) = state else {
            return;
        };
        self.ts_input_text_cache = Some(state.text.clone());
        if self.platform.uses_native_editor() {
            self.push_ts_text_state_to_host(&target, state);
            return;
        }
        if target.connection_id.is_some()
            && self.host_io.is_ime_open()
            && self.host_io.active_ime_connection() == target.connection_id
        {
            let _ = self.host_io.sync_ime_state(state);
            let geom = self.ts_ime_geometry(engine, &target);
            if let Some(geom) = geom {
                let _ = self.host_io.set_ime_geometry(geom);
            }
        } else {
            self.sync_ime_host(engine);
        }
    }

    pub(super) fn dispatch_ts_text_host_event(
        &mut self,
        engine: &mut UiEngine,
        kind: &str,
        controller_id: u32,
    ) {
        if let Err(e) =
            self.scene
                .script
                .dispatch_text_input_host_event(engine, kind, controller_id)
        {
            self.scene.error = Some(e);
        }
        self.flush_ts_intents(engine);
        if kind == "imeSync" {
            self.flush_ts_programmatic_sync(engine);
        }
    }

    pub(super) fn flush_pending_ts_text_events(&mut self, engine: &mut UiEngine) {
        let replaced = self
            .scene
            .script
            .text_input_bridge()
            .borrow_mut()
            .take_replaced_controller();
        if let Some(old_id) = replaced {
            self.dispatch_ts_text_host_event(engine, "blur", old_id);
        }
        if let Some(blur_id) = self.pending_ts_text_blur.take()
            && Some(blur_id) != replaced
        {
            self.dispatch_ts_text_host_event(engine, "blur", blur_id);
        }
        if let Some(sync_id) = self.pending_ts_text_host_sync.take() {
            self.dispatch_ts_text_host_event(engine, "imeSync", sync_id);
        }
    }

    pub(super) fn push_ts_text_state_to_host(
        &mut self,
        target: &crate::bindings::text_input::ActiveTextFieldTarget,
        state: ImeState,
    ) {
        let Some(conn) = target.connection_id else {
            return;
        };
        if self.host_io.active_ime_connection() != Some(conn) {
            return;
        }
        if self.platform.uses_native_editor() {
            let pos = state.selection.unwrap_or_else(|| {
                ImeSelection::collapsed(utf8_to_utf16(&state.text, state.text.len()).unwrap_or(0))
            });
            let _ = self.host_io.ime_session_mut().set_state(conn, state.clone());
            self.platform.push_command(PlatformCommand::CorrectEditor {
                id: conn.0,
                revision: 0,
                text: state.text,
                base: pos.base as i32,
                extent: pos.extent as i32,
                comp_start: state.composing.map_or(-1, |r| r.start as i32),
                comp_end: state.composing.map_or(-1, |r| r.end as i32),
            });
        } else {
            let _ = self.host_io.sync_ime_state(state);
        }
    }

    pub(super) fn apply_ts_edit_action(
        &mut self,
        engine: &mut UiEngine,
        action: TextEditAction,
    ) -> Result<bool> {
        let Some(target) = self.active_ts_text_target() else {
            return Ok(false);
        };
        self.flush_pending_ts_text_events(engine);
        let applied = {
            let bridge = self.scene.script.text_input_bridge().borrow();
            let mut store = self.scene.script.text_input_store().borrow_mut();
            bridge.apply_host_edit_command(&mut store, action)?
        };
        let Some((effects, normalized)) = applied else {
            return Ok(false);
        };
        if let Some(clip) = effects.clipboard_write.as_deref() {
            let _ = self.platform.clipboard().write_text(clip);
        }
        if effects.has_any() {
            self.notify_ts_search_text_change(&target, &normalized);
            if effects.sync_to_ime {
                self.push_ts_text_state_to_host(&target, normalized);
            }
            self.dispatch_ts_text_host_event(engine, "imeSync", target.controller_id);
            self.dirty = true;
        }
        Ok(true)
    }

    pub(super) fn apply_ts_text_key(&mut self, engine: &mut UiEngine, key: Key) -> bool {
        let Some(target) = self.active_ts_text_target() else {
            return false;
        };
        self.flush_pending_ts_text_events(engine);
        let action = match key {
            Key::Enter => {
                if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette)
                {
                    let handled = self
                        .scene
                        .script
                        .dispatch_menu_key(engine, "Enter")
                        .unwrap_or(false);
                    self.flush_ts_intents(engine);
                    return handled;
                }
                if target.multiline {
                    TextEditAction::InsertText("\n".into())
                } else {
                    self.dispatch_ts_text_host_event(engine, "submit", target.controller_id);
                    return true;
                }
            }
            Key::Backspace => TextEditAction::DeleteBackward,
            Key::Delete => TextEditAction::DeleteForward,
            Key::Left => TextEditAction::MoveLeft { select: false },
            Key::Right => TextEditAction::MoveRight { select: false },
            Key::Home => TextEditAction::MoveLineStart { select: false },
            Key::End => TextEditAction::MoveLineEnd { select: false },
            Key::SelectAll => TextEditAction::SelectAll,
            Key::Up | Key::Down => {
                if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette)
                {
                    let name = if key == Key::Up { "Up" } else { "Down" };
                    let handled = self
                        .scene
                        .script
                        .dispatch_menu_key(engine, name)
                        .unwrap_or(false);
                    self.flush_ts_intents(engine);
                    return handled;
                }
                if target.search && self.screen.route.name == "search" && !self.has_active_modal() {
                    self.program_event(json!({
                        "type": "moveSuggestion",
                        "page": self.generation,
                        "down": key == Key::Down
                    }));
                }
                return true;
            }
            Key::Tab | Key::ShiftTab => {
                if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette)
                {
                    let name = if key == Key::ShiftTab { "ShiftTab" } else { "Tab" };
                    let handled = self
                        .scene
                        .script
                        .dispatch_menu_key(engine, name)
                        .unwrap_or(false);
                    self.flush_ts_intents(engine);
                    return handled;
                }
                self.blur_ts_text_input(engine);
                return true;
            }
            _ => return false,
        };
        match self.apply_ts_edit_action(engine, action) {
            Ok(handled) => handled,
            Err(e) => {
                self.scene.error = Some(e);
                false
            }
        }
    }

    fn apply_ts_ime_action(&mut self, engine: &mut UiEngine, action: ImeAction) -> Result<bool> {
        let Some(target) = self.active_ts_text_target() else {
            return Ok(false);
        };
        if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette) {
            let handled = self.scene.script.dispatch_menu_key(engine, "Enter")?;
            self.flush_ts_intents(engine);
            return Ok(handled);
        }
        if action == ImeAction::Newline && target.multiline {
            return self.apply_ts_edit_action(engine, TextEditAction::InsertText("\n".into()));
        }
        self.dispatch_ts_text_host_event(engine, "submit", target.controller_id);
        Ok(true)
    }

    fn apply_ts_edit_command(
        &mut self,
        engine: &mut UiEngine,
        command: EditCommand,
    ) -> Result<bool> {
        let Some(target) = self.active_ts_text_target() else {
            return Ok(false);
        };
        let action = match command {
            EditCommand::Action(action) => return self.apply_ts_ime_action(engine, action),
            EditCommand::InsertTab | EditCommand::InsertBacktab | EditCommand::Cancel => {
                if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette)
                {
                    let key = match command {
                        EditCommand::InsertTab => "Tab",
                        EditCommand::InsertBacktab => "ShiftTab",
                        _ => "Escape",
                    };
                    let handled = self.scene.script.dispatch_menu_key(engine, key)?;
                    self.flush_ts_intents(engine);
                    return Ok(handled);
                }
                self.blur_ts_text_input(engine);
                return Ok(true);
            }
            EditCommand::DeleteBackward => TextEditAction::DeleteBackward,
            EditCommand::DeleteForward => TextEditAction::DeleteForward,
            EditCommand::DeleteWordBackward => TextEditAction::DeleteWordBackward,
            EditCommand::DeleteWordForward => TextEditAction::DeleteWordForward,
            EditCommand::DeleteToLineStart => TextEditAction::DeleteToLineStart,
            EditCommand::DeleteToLineEnd => TextEditAction::DeleteToLineEnd,
            EditCommand::MoveLeft => TextEditAction::MoveLeft { select: false },
            EditCommand::MoveRight => TextEditAction::MoveRight { select: false },
            EditCommand::MoveWordLeft => TextEditAction::MoveWordLeft { select: false },
            EditCommand::MoveWordRight => TextEditAction::MoveWordRight { select: false },
            EditCommand::MoveLeftSelect => TextEditAction::MoveLeft { select: true },
            EditCommand::MoveRightSelect => TextEditAction::MoveRight { select: true },
            EditCommand::MoveWordLeftSelect => TextEditAction::MoveWordLeft { select: true },
            EditCommand::MoveWordRightSelect => TextEditAction::MoveWordRight { select: true },
            EditCommand::MoveLineStart => TextEditAction::MoveLineStart { select: false },
            EditCommand::MoveLineEnd => TextEditAction::MoveLineEnd { select: false },
            EditCommand::MoveLineStartSelect => TextEditAction::MoveLineStart { select: true },
            EditCommand::MoveLineEndSelect => TextEditAction::MoveLineEnd { select: true },
            EditCommand::MoveDocStart => TextEditAction::MoveDocStart { select: false },
            EditCommand::MoveDocEnd => TextEditAction::MoveDocEnd { select: false },
            EditCommand::MoveDocStartSelect => TextEditAction::MoveDocStart { select: true },
            EditCommand::MoveDocEndSelect => TextEditAction::MoveDocEnd { select: true },
            EditCommand::MoveUp | EditCommand::MoveDown => {
                if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Palette)
                {
                    let key = if matches!(command, EditCommand::MoveUp) {
                        "Up"
                    } else {
                        "Down"
                    };
                    let handled = self.scene.script.dispatch_menu_key(engine, key)?;
                    self.flush_ts_intents(engine);
                    return Ok(handled);
                }
                if target.search && self.screen.route.name == "search" && !self.has_active_modal() {
                    self.program_event(json!({
                        "type": "moveSuggestion",
                        "page": self.generation,
                        "down": matches!(command, EditCommand::MoveDown)
                    }));
                }
                return Ok(true);
            }
            EditCommand::SelectAll => TextEditAction::SelectAll,
            EditCommand::Copy => TextEditAction::Copy,
            EditCommand::Cut => TextEditAction::Cut,
            EditCommand::Paste => {
                if let Ok(Some(text)) = self.platform.clipboard().read_text() {
                    TextEditAction::Paste(text)
                } else {
                    return Ok(true);
                }
            }
            EditCommand::Other(_) => return Ok(false),
        };
        self.apply_ts_edit_action(engine, action)
    }

    pub(super) fn sync_ime_host(&mut self, engine: &mut UiEngine) {
        self.flush_pending_ts_text_events(engine);
        if self.platform.uses_native_editor() {
            return;
        }
        if let Some(target) = self.active_ts_text_target() {
            let config = Self::ts_ime_config(&target);
            let geom = self.ts_ime_geometry(engine, &target);
            let state = {
                let bridge = self.scene.script.text_input_bridge().borrow();
                let store = self.scene.script.text_input_store().borrow();
                bridge.to_ime_state(&store)
            };
            let Some(state) = state else {
                return;
            };
            self.ts_input_text_cache = Some(state.text.clone());
            let prog_dirty = {
                let mut bridge = self.scene.script.text_input_bridge().borrow_mut();
                let _ = bridge.take_focus_changed();
                bridge.take_programmatic_dirty()
            };
            let need_open = !self.host_io.is_ime_open()
                || target.connection_id.is_none()
                || self.host_io.active_ime_connection() != target.connection_id
                || self.host_io.ime_session().config() != Some(&config);
            if need_open {
                if let Ok(conn) = self.host_io.open_ime(config, state, geom) {
                    self.scene
                        .script
                        .text_input_bridge()
                        .borrow_mut()
                        .set_connection_id(
                            target.controller_id,
                            target.page_generation,
                            Some(conn),
                        );
                }
            } else {
                if prog_dirty {
                    let _ = self.host_io.sync_ime_state(state);
                }
                if let Some(geom) = geom {
                    let _ = self.host_io.set_ime_geometry(geom);
                }
            }
            return;
        }
        if self.host_io.is_ime_open() {
            let _ = self.host_io.close_ime(ImeCloseReason::AppClosed);
        }
    }

    pub(crate) fn input_connection(&mut self) -> Result<(u64, bool, bool)> {
        let Some(target) = self.active_ts_text_target() else {
            anyhow::bail!("no active text input target");
        };
        let config = Self::ts_ime_config(&target);
        let state = {
            let bridge = self.scene.script.text_input_bridge().borrow();
            let store = self.scene.script.text_input_store().borrow();
            bridge
                .to_ime_state(&store)
                .unwrap_or_else(|| ImeState::from_text_end(String::new()))
        };
        self.ts_input_text_cache = Some(state.text.clone());
        if let Some(conn) = target.connection_id
            && self.host_io.active_ime_connection() == Some(conn)
            && self.host_io.ime_session().config() == Some(&config)
        {
            return Ok((conn.0, target.search, target.multiline));
        }
        let conn = self.host_io.open_ime(config, state, None)?;
        {
            let mut bridge = self.scene.script.text_input_bridge().borrow_mut();
            bridge.set_connection_id(target.controller_id, target.page_generation, Some(conn));
            let _ = bridge.take_programmatic_dirty();
        }
        Ok((conn.0, target.search, target.multiline))
    }

    #[cfg(test)]
    pub(crate) fn editable_snapshot(
        &mut self,
        id: u64,
        text: String,
        selection: [i32; 2],
        composing: [i32; 2],
    ) -> Result<Option<TextEditingValue>> {
        self.editable_snapshot_with_engine(None, id, text, selection, composing)
    }

    pub(crate) fn editable_snapshot_with_engine(
        &mut self,
        engine: Option<&mut UiEngine>,
        id: u64,
        text: String,
        selection: [i32; 2],
        composing: [i32; 2],
    ) -> Result<Option<TextEditingValue>> {
        let conn = ImeConnectionId(id);
        let Some(target) = self.active_ts_text_target() else {
            return Ok(None);
        };
        let valid_conn = self
            .scene
            .script
            .text_input_bridge()
            .borrow()
            .matches_connection(conn)
            .is_some_and(|t| t.controller_id == target.controller_id);
        if !valid_conn || self.host_io.active_ime_connection() != Some(conn) {
            return Ok(None);
        }
        if android_reconcile_editable_for_connection(
            self.host_io.ime_session_mut(),
            conn,
            text,
            selection[0],
            selection[1],
            composing[0],
            composing[1],
        )?
        .is_none()
        {
            return Ok(None);
        }
        let state = self
            .host_io
            .ime_session()
            .state()
            .expect("active input connection")
            .clone();
        let applied = {
            let bridge = self.scene.script.text_input_bridge().borrow();
            let mut store = self.scene.script.text_input_store().borrow_mut();
            let res = bridge.apply_host_ime_state(&mut store, state)?;
            res.map(|(effects, normalized)| {
                let doc_val = store
                    .value(target.controller_id)
                    .cloned()
                    .expect("active TS text controller");
                (effects, normalized, doc_val)
            })
        };
        let Some((effects, normalized, doc_val)) = applied else {
            return Ok(None);
        };
        let correction = effects.sync_to_ime.then_some(doc_val);
        if effects.sync_to_ime {
            self.host_io
                .ime_session_mut()
                .set_state(conn, normalized.clone())?;
            self.host_io
                .push_ime_set_state_command(conn, normalized.clone());
        } else {
            self.host_io.update_ime_mirror_silent(normalized.clone());
        }
        self.notify_ts_search_text_change(&target, &normalized);
        if let Some(engine) = engine {
            self.dispatch_ts_text_host_event(engine, "imeSync", target.controller_id);
        } else {
            self.pending_ts_text_host_sync = Some(target.controller_id);
        }
        self.dirty = true;
        Ok(correction)
    }

    /// Strips any uncommitted IME composition range from the active TS text field
    /// when focus is lost or the window is occluded (desktop only; Android preserves native EditText).
    pub(super) fn cancel_composition_with_engine(&mut self, engine: Option<&mut UiEngine>) {
        if self.platform.uses_native_editor() {
            return;
        }
        let Some(target) = self.active_ts_text_target() else {
            return;
        };
        let cleaned = {
            let bridge = self.scene.script.text_input_bridge().borrow();
            let mut store = self.scene.script.text_input_store().borrow_mut();
            bridge.cancel_composing(&mut store)
        };
        if let Some(state) = cleaned {
            self.notify_ts_search_text_change(&target, &state);
            if self.host_io.is_ime_open()
                && self.host_io.active_ime_connection() == target.connection_id
            {
                let _ = self.host_io.sync_ime_state(state);
            }
            if let Some(engine) = engine {
                self.dispatch_ts_text_host_event(engine, "imeSync", target.controller_id);
            } else {
                self.pending_ts_text_host_sync = Some(target.controller_id);
            }
            self.dirty = true;
        }
    }

    pub(super) fn handle_ime_event(&mut self, engine: &mut UiEngine, ev: ImeEvent) -> Result<bool> {
        self.flush_pending_ts_text_events(engine);
        let Some(target) = self.active_ts_text_target() else {
            return Ok(false);
        };
        match ev {
            ImeEvent::StateChanged { connection, state } => {
                let valid = self
                    .scene
                    .script
                    .text_input_bridge()
                    .borrow()
                    .matches_connection(connection)
                    .is_some_and(|t| t.controller_id == target.controller_id);
                if !valid || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                let applied = {
                    let bridge = self.scene.script.text_input_bridge().borrow();
                    let mut store = self.scene.script.text_input_store().borrow_mut();
                    bridge.apply_host_ime_state(&mut store, state)?
                };
                let Some((effects, normalized)) = applied else {
                    return Ok(false);
                };
                if effects.sync_to_ime {
                    self.host_io
                        .ime_session_mut()
                        .set_state(connection, normalized.clone())?;
                    self.host_io
                        .push_ime_set_state_command(connection, normalized.clone());
                } else {
                    self.host_io.update_ime_mirror_silent(normalized.clone());
                }
                self.notify_ts_search_text_change(&target, &normalized);
                self.dispatch_ts_text_host_event(engine, "imeSync", target.controller_id);
                self.dirty = true;
                Ok(true)
            }
            ImeEvent::Action { connection, action } => {
                let valid = self
                    .scene
                    .script
                    .text_input_bridge()
                    .borrow()
                    .matches_connection(connection)
                    .is_some_and(|t| t.controller_id == target.controller_id);
                if !valid || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                self.apply_ts_ime_action(engine, action)
            }
            ImeEvent::Command {
                connection,
                command,
            } => {
                let valid = self
                    .scene
                    .script
                    .text_input_bridge()
                    .borrow()
                    .matches_connection(connection)
                    .is_some_and(|t| t.controller_id == target.controller_id);
                if !valid || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                self.apply_ts_edit_command(engine, command)
            }
            ImeEvent::Closed { connection, reason } => {
                if self.host_io.active_ime_connection() == Some(connection) {
                    let _ = self.host_io.close_ime(reason);
                    self.host_io.suppress_close_echo(connection);
                    self.scene
                        .script
                        .text_input_bridge()
                        .borrow_mut()
                        .set_connection_id(target.controller_id, target.page_generation, None);
                    let cleaned = {
                        let bridge = self.scene.script.text_input_bridge().borrow();
                        let mut store = self.scene.script.text_input_store().borrow_mut();
                        bridge.cancel_composing(&mut store)
                    };
                    if let Some(state) = cleaned {
                        self.notify_ts_search_text_change(&target, &state);
                        self.dispatch_ts_text_host_event(engine, "imeSync", target.controller_id);
                    }
                    self.dirty = true;
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }
}
