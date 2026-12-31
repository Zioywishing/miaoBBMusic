//! Authoritative cross-platform IME reconciliation backed by `HostIo` and
//! `lim_text_input::TextEditingController`. Keeps one generational LIM input
//! connection per editing field across desktop (Winit/macOS) and Android.
use super::*;
use lim_input::{
    EditCommand, ImeAction, ImeCloseReason, ImeConfig, ImeConnectionId, ImeEvent, ImeGeometry,
    ImeSelection, ImeState, InputRect, Utf16Range, android_reconcile_editable_for_connection,
    utf8_to_utf16, utf16_to_utf8,
};
use lim_text_input::{
    TextDocumentConfig, TextEditAction, TextEditingController, TextEditingValue, TextRange,
    TextSelection,
};
use lim_ui_core::UiEngine;

#[derive(PartialEq, Eq, serde::Serialize)]
pub(super) struct Field {
    route: &'static str,
    modal: bool,
    composer: bool,
    field: &'static str,
    operation: String,
}
#[derive(serde::Deserialize)]
enum Primary {
    Search,
    Newline,
    Done,
}
#[derive(serde::Deserialize)]
struct Policy {
    action: Primary,
    multiline: bool,
}
#[derive(serde::Deserialize)]
enum Edit {
    Key(Key),
    Newline,
    Submit,
    Blur,
    Copy,
    Cut,
    Paste,
}

impl App {
    pub(super) fn legacy_editor_owns_focus(&self) -> bool {
        self.discussion.composer.is_some()
            || matches!(self.modal, Some(Modal::Input(..)))
            || self.shortcuts.palette.is_some()
    }

    pub(super) fn active_ts_text_target(
        &self,
    ) -> Option<crate::bindings::text_input::ActiveTextFieldTarget> {
        if self.legacy_editor_owns_focus() {
            return None;
        }
        let bridge = self.scene.script.text_input_bridge().borrow();
        let target = bridge.active_target()?.clone();
        let store = self.scene.script.text_input_store().borrow();
        store.get(target.controller_id).map(|_| target)
    }

    pub(super) fn is_composing(&self) -> bool {
        if let Some(target) = self.active_ts_text_target() {
            return self
                .scene
                .script
                .text_input_store()
                .borrow()
                .value(target.controller_id)
                .is_some_and(|v| v.composing.is_some());
        }
        self.editor.composing
    }

    pub(super) fn active_input_text(&self) -> Option<String> {
        if let Some(target) = self.active_ts_text_target() {
            return self
                .scene
                .script
                .text_input_store()
                .borrow()
                .value(target.controller_id)
                .map(|v| v.text.clone());
        }
        self.editor.active.then(|| self.editor.text.clone())
    }

    pub(super) fn detach_ts_text_input(&mut self) {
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
                self.editor.composing = false;
                self.editor.preedit.clear();
            }
            self.dirty = true;
        }
    }

    pub(super) fn blur_ts_text_input(&mut self, engine: &mut UiEngine) -> bool {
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
            self.editor.active = false;
            self.editor.composing = false;
            self.editor.preedit.clear();
            self.editor.all = false;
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
            self.editor.composing = false;
            self.editor.preedit.clear();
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

    fn ts_ime_geometry(
        &self,
        engine: &mut UiEngine,
        target: &crate::bindings::text_input::ActiveTextFieldTarget,
    ) -> ImeGeometry {
        if let Some(rect) = self.scene.bounds(engine, target.node_id) {
            return ImeGeometry::new(InputRect::new(
                rect.left,
                rect.top,
                rect.width().max(1.0),
                rect.height().max(22.0),
            ));
        }
        let (x, y) = self.shortcuts.ime_position(self, engine);
        ImeGeometry::new(InputRect::new(x, y, 1.0, 22.0))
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
        if self.modal.is_some()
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
        if self.platform.uses_native_editor() {
            return;
        }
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
        if target.connection_id.is_some()
            && self.host_io.is_ime_open()
            && self.host_io.active_ime_connection() == target.connection_id
        {
            let _ = self.host_io.sync_ime_state(state);
            let geom = self.ts_ime_geometry(engine, &target);
            let _ = self.host_io.set_ime_geometry(geom);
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

    fn ime_config(&mut self) -> Result<(ImeConfig, bool, bool)> {
        let (field, operation) = match &self.modal {
            Some(Modal::Input(_, Action::Run(key, v))) => (*key, s(&v["op"]).to_owned()),
            _ => ("", String::new()),
        };
        let facts = Field {
            route: self.screen.route.name,
            modal: self.modal.is_some(),
            composer: self.discussion.composer.is_some(),
            field,
            operation,
        };
        let config = match &self.editor.ime_policy {
            Some((old, config)) if *old == facts => *config,
            _ => {
                let mut input = serde_json::to_value(&facts)?;
                input["op"] = json!("imeConfig");
                let Policy { action, multiline } = self.scene.script.program().keyboard(&input)?;
                let config = ImeConfig {
                    action: match action {
                        Primary::Search => ImeAction::Search,
                        Primary::Newline => ImeAction::Newline,
                        Primary::Done => ImeAction::Done,
                    },
                    multiline,
                    ..Default::default()
                };
                self.editor.ime_policy = Some((facts, config));
                config
            }
        };
        Ok((config, config.action == ImeAction::Search, config.multiline))
    }

    fn current_ime_state(&self) -> ImeState {
        let text = self.editor.text.clone();
        let extent = utf8_to_utf16(&text, self.editor.cursor.min(text.len())).unwrap_or(0);
        let base = if self.editor.all {
            0
        } else if let Some(anchor) = self.editor.anchor {
            utf8_to_utf16(&text, anchor.min(text.len())).unwrap_or(extent)
        } else {
            extent
        };
        let end_extent = if self.editor.all {
            utf8_to_utf16(&text, text.len()).unwrap_or(extent)
        } else {
            extent
        };
        let composing = if self.editor.composing {
            let doc_val = self.editor.document.value();
            if doc_val.text == text {
                doc_val.composing.map(|r| Utf16Range::new(r.start, r.end))
            } else {
                self.host_io
                    .ime_session()
                    .state()
                    .filter(|s| s.text == text)
                    .and_then(|s| s.composing)
            }
        } else {
            None
        };
        ImeState {
            text,
            selection: Some(ImeSelection::new(base, end_extent)),
            composing,
        }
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
                if let Ok(conn) = self.host_io.open_ime(config, state, Some(geom)) {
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
                let _ = self.host_io.set_ime_geometry(geom);
            }
            return;
        }
        if !self.editor.active {
            if self.host_io.is_ime_open() {
                let _ = self.host_io.close_ime(ImeCloseReason::AppClosed);
            }
            return;
        }
        let (config, _, multiline) = match self.ime_config() {
            Ok(c) => c,
            Err(e) => {
                self.notify(e.to_string());
                return;
            }
        };
        let (x, y) = self.shortcuts.ime_position(self, engine);
        let geom = ImeGeometry::new(InputRect::new(x, y, 1.0, 22.0));
        if !self.host_io.is_ime_open() || self.host_io.ime_session().config() != Some(&config) {
            let mut doc = TextEditingController::new(TextDocumentConfig {
                multiline,
                max_utf16_len: Some(65536),
                max_undo_steps: 0,
                ..Default::default()
            });
            doc.set_text(&self.editor.text);
            self.editor.text.clone_from(&doc.value().text);
            self.editor.cursor = self.editor.cursor.min(self.editor.text.len());
            self.editor.document = doc;
            let state = self.current_ime_state();
            let _ = self.host_io.open_ime(config, state, Some(geom));
        } else {
            let state = self.current_ime_state();
            let _ = self.host_io.sync_ime_state(state);
            let _ = self.host_io.set_ime_geometry(geom);
        }
    }

    pub(crate) fn input_connection(&mut self) -> Result<(u64, bool, bool)> {
        if let Some(target) = self.active_ts_text_target() {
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
            return Ok((conn.0, target.search, target.multiline));
        }
        let (config, search, multiline) = self.ime_config()?;
        if let Some(id) = self.host_io.active_ime_connection()
            && self.host_io.ime_session().config() == Some(&config)
            && self
                .host_io
                .ime_session()
                .state()
                .is_some_and(|s| s.text == self.editor.text)
        {
            return Ok((id.0, search, multiline));
        }
        let mut doc = TextEditingController::new(TextDocumentConfig {
            multiline,
            max_utf16_len: Some(65536),
            max_undo_steps: 0,
            ..Default::default()
        });
        doc.set_text(&self.editor.text);
        self.editor.text.clone_from(&doc.value().text);
        self.editor.cursor = self.editor.cursor.min(self.editor.text.len());
        self.editor.document = doc;
        let id = self.host_io.open_ime(
            config,
            ImeState::from_text_end(self.editor.text.clone()),
            None,
        )?;
        Ok((id.0, search, multiline))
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
        if let Some(target) = self.active_ts_text_target() {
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
            return Ok(correction);
        }
        if !self.editor.active || self.host_io.active_ime_connection() != Some(conn) {
            return Ok(None);
        }
        // Some IMEs issue deleteSurroundingText(1, 0) even over a
        // ReplacementSpan. Normalize that exact edit before reconciliation.
        let mut text = text;
        let mut selection = selection;
        let mut fix = false;
        if self.discussion.composer.is_some() && self.discussion.sending {
            return Ok(Some(self.editor.document.value().clone()));
        }
        let old = &self.editor.text;
        if self.discussion.composer.is_some()
            && self.editor.anchor.is_none()
            && composing[0] < 0
            && selection[0] == selection[1]
            && text.len() + 1 == old.len()
            && let Ok(at) = utf16_to_utf8(&text, selection[1].max(0) as u32)
            && let Some(end) = at
                .checked_add(1)
                .filter(|&v| v <= old.len() && old.is_char_boundary(v))
            && let Some(start) = self.discussion.emotes.before(old, end)
            && old.get(..at) == text.get(..at)
            && old[end..] == text[at..]
        {
            text.replace_range(start..at, "");
            selection = [text[..start].encode_utf16().count() as i32; 2];
            fix = true;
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
        self.apply_reconciled_ime_state(conn, state, fix)
    }

    fn apply_reconciled_ime_state(
        &mut self,
        conn: ImeConnectionId,
        state: ImeState,
        fix: bool,
    ) -> Result<Option<TextEditingValue>> {
        let pos = state.selection.unwrap_or_else(|| {
            ImeSelection::collapsed(utf8_to_utf16(&state.text, state.text.len()).unwrap_or(0))
        });
        let effects = self.editor.document.apply_ime_value(TextEditingValue {
            text: state.text,
            selection: TextSelection::new(pos.base, pos.extent),
            composing: state.composing.map(|r| TextRange::new(r.start, r.end)),
        })?;
        let doc_val = self.editor.document.value().clone();
        let correction = (fix || effects.sync_to_ime).then(|| doc_val.clone());
        let mirror_state = ImeState {
            text: doc_val.text.clone(),
            selection: Some(ImeSelection::new(
                doc_val.selection.base,
                doc_val.selection.extent,
            )),
            composing: doc_val.composing.map(|r| Utf16Range::new(r.start, r.end)),
        };
        if effects.sync_to_ime {
            self.host_io
                .ime_session_mut()
                .set_state(conn, mirror_state.clone())?;
            self.host_io.push_ime_set_state_command(conn, mirror_state);
        } else {
            self.host_io.update_ime_mirror_silent(mirror_state);
        }
        let pos = doc_val.selection;
        let composing = doc_val.composing.is_some();
        self.editor.cursor = utf16_to_utf8(&doc_val.text, pos.extent)?;
        self.editor.all = !composing
            && pos.base != pos.extent
            && (pos.base == 0 || pos.extent == 0)
            && utf16_to_utf8(&doc_val.text, pos.base.max(pos.extent))? == doc_val.text.len();
        self.editor.anchor = if pos.base != pos.extent {
            Some(utf16_to_utf8(&doc_val.text, pos.base)?)
        } else {
            None
        };
        self.editor.preedit.clear();
        if self.editor.text != doc_val.text || self.editor.composing != composing {
            if self.discussion.composer.is_some() {
                self.discussion.emotes.decorated.retain(|token| {
                    correction.is_none()
                        && self.editor.text.matches(token.as_str()).count()
                            == doc_val.text.matches(token.as_str()).count()
                });
            }
            self.editor.text.clone_from(&doc_val.text);
            self.editor.composing = composing;
            self.edited();
        }
        // Caret movement and selection alone never trigger a page re-layout.
        Ok(correction)
    }

    /// Strips any uncommitted IME composition range from the active TS text field or
    /// legacy `editor.document` when focus is lost or the window is occluded.
    #[cfg(test)]
    pub(super) fn cancel_composition(&mut self) {
        self.cancel_composition_with_engine(None);
    }

    pub(super) fn cancel_composition_with_engine(&mut self, engine: Option<&mut UiEngine>) {
        // Android's native `LimEditText` owns its Editable and survives
        // `onPause` (`Occluded(true)`). Silently stripping composing text in
        // Rust would desync Rust state from the visible `LimEditText`.
        if self.platform.uses_native_editor() {
            return;
        }
        if let Some(target) = self.active_ts_text_target() {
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
            return;
        }
        if !self.editor.composing && self.editor.preedit.is_empty() {
            return;
        }
        self.editor.composing = false;
        self.editor.preedit.clear();
        let doc_val = self.editor.document.value().clone();
        if let Some(comp) = doc_val.composing
            && doc_val.text == self.editor.text
            && let (Ok(start), Ok(end)) = (
                utf16_to_utf8(&doc_val.text, comp.start),
                utf16_to_utf8(&doc_val.text, comp.end),
            )
            && start <= end
            && end <= doc_val.text.len()
        {
            let mut clean = doc_val.text;
            clean.replace_range(start..end, "");
            let next = TextEditingValue {
                text: clean.clone(),
                selection: TextSelection::collapsed(comp.start),
                composing: None,
            };
            let _ = self.editor.document.apply_ime_value(next);
            self.editor.text = clean;
            self.editor.cursor = start.min(self.editor.text.len());
            self.editor.anchor = None;
            self.editor.all = false;
            self.edited();
        } else {
            self.invalidate();
        }
        if !self.platform.uses_native_editor() && self.host_io.is_ime_open() {
            let state = self.current_ime_state();
            let _ = self.host_io.sync_ime_state(state);
        }
    }

    /// Pushes programmatic comment edits (`watch.emote`, `watch.erase`) to the
    /// active native editor via `CorrectEditor(revision = 0)` so Android keeps
    /// the existing `LimEditText` connection alive instead of recreating it.
    pub(super) fn sync_native_programmatic_edit(&mut self) {
        if !self.platform.uses_native_editor() {
            return;
        }
        let Some(conn) = self.host_io.active_ime_connection() else {
            return;
        };
        self.editor.composing = false;
        self.editor.preedit.clear();
        let state = self.current_ime_state();
        let pos = state.selection.unwrap_or_else(|| {
            ImeSelection::collapsed(utf8_to_utf16(&state.text, state.text.len()).unwrap_or(0))
        });
        let _ = self.editor.document.apply_ime_value(TextEditingValue {
            text: state.text.clone(),
            selection: TextSelection::new(pos.base, pos.extent),
            composing: None,
        });
        let mirror = ImeState {
            text: state.text.clone(),
            selection: Some(pos),
            composing: None,
        };
        let _ = self.host_io.ime_session_mut().set_state(conn, mirror);
        if self.discussion.composer.is_some() {
            self.discussion.emotes.decorated.clear();
        }
        self.platform.push_command(PlatformCommand::CorrectEditor {
            id: conn.0,
            revision: 0,
            text: state.text,
            base: pos.base as i32,
            extent: pos.extent as i32,
            comp_start: -1,
            comp_end: -1,
        });
    }

    fn apply_edit(
        &mut self,
        engine: &mut UiEngine,
        action: Option<ImeAction>,
        command: Option<EditCommand>,
    ) -> Result<bool> {
        let name = match command {
            None => None,
            Some(EditCommand::Action(_)) => Some("Action".to_string()),
            Some(cmd) => Some(format!("{cmd:?}")),
        };
        let input = json!({"op":"ime","action":action.map(|a|format!("{a:?}")),"command":name});
        match self
            .scene
            .script
            .program()
            .keyboard::<Option<Edit>>(&input)?
        {
            None => return Ok(false),
            Some(Edit::Newline) => self.text("\n"),
            Some(Edit::Submit) => self.submit(engine),
            Some(Edit::Blur) => self.blur(),
            Some(Edit::Key(k)) => {
                self.key(engine, k);
            }
            Some(edit @ (Edit::Copy | Edit::Cut)) => {
                if let Some(text) = self.input_text().map(str::to_owned)
                    && self.platform.clipboard().write_text(&text).is_ok()
                    && matches!(edit, Edit::Cut)
                {
                    self.editor.all = true;
                    self.key(engine, Key::Backspace);
                }
            }
            Some(Edit::Paste) => {
                if let Ok(Some(t)) = self.platform.clipboard().read_text() {
                    self.text(&t);
                }
            }
        }
        Ok(true)
    }

    pub(super) fn handle_ime_event(&mut self, engine: &mut UiEngine, ev: ImeEvent) -> Result<bool> {
        self.flush_pending_ts_text_events(engine);
        if let Some(target) = self.active_ts_text_target() {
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
                    return Ok(true);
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
                    return self.apply_ts_ime_action(engine, action);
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
                    return self.apply_ts_edit_command(engine, command);
                }
                ImeEvent::Closed { connection, reason } => {
                    if self.host_io.active_ime_connection() == Some(connection) {
                        let _ = self.host_io.close_ime(reason);
                        self.host_io.suppress_close_echo(connection);
                        self.scene
                            .script
                            .text_input_bridge()
                            .borrow_mut()
                            .set_connection_id(
                                target.controller_id,
                                target.page_generation,
                                None,
                            );
                        let cleaned = {
                            let bridge = self.scene.script.text_input_bridge().borrow();
                            let mut store = self.scene.script.text_input_store().borrow_mut();
                            bridge.cancel_composing(&mut store)
                        };
                        if let Some(state) = cleaned {
                            self.notify_ts_search_text_change(&target, &state);
                            self.dispatch_ts_text_host_event(
                                engine,
                                "imeSync",
                                target.controller_id,
                            );
                        }
                        self.dirty = true;
                        return Ok(true);
                    }
                    return Ok(false);
                }
            }
        }
        match ev {
            ImeEvent::StateChanged { connection, state } => {
                if !self.editor.active || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                if self.discussion.composer.is_some() && self.discussion.sending {
                    let doc = self.editor.document.value();
                    let _ = self.host_io.sync_ime_state(ImeState {
                        text: doc.text.clone(),
                        selection: Some(ImeSelection::new(
                            doc.selection.base,
                            doc.selection.extent,
                        )),
                        composing: doc.composing.map(|r| Utf16Range::new(r.start, r.end)),
                    });
                    return Ok(false);
                }
                let _ = self.apply_reconciled_ime_state(connection, state, false)?;
                Ok(true)
            }
            ImeEvent::Action { connection, action } => {
                if !self.editor.active || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                self.apply_edit(engine, Some(action), None)
            }
            ImeEvent::Command {
                connection,
                command,
            } => {
                if !self.editor.active || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                let action = if let EditCommand::Action(action) = command {
                    Some(action)
                } else {
                    None
                };
                self.apply_edit(engine, action, Some(command))
            }
            ImeEvent::Closed { connection, reason } => {
                if self.host_io.active_ime_connection() == Some(connection) {
                    let was_composing = self.editor.composing || !self.editor.preedit.is_empty();
                    let _ = self.host_io.close_ime(reason);
                    self.host_io.suppress_close_echo(connection);
                    self.editor.composing = false;
                    self.editor.preedit.clear();
                    if was_composing {
                        self.invalidate();
                    }
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn composing_and_selection_are_directional_surrogate_safe_and_session_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = UiEngine::new();
        let mut a = App::new_for_test(dir.path().into(), true, &mut engine).unwrap();
        a.navigate(&mut engine, Route::root("search"), true);
        a.focus_search();
        let (id, search, multiline) = a.input_connection().unwrap();
        assert!(search && !multiline);
        a.editable_snapshot(id, "ni".into(), [2, 2], [0, 2])
            .unwrap();
        assert!(a.editor.composing && a.suggest_at.is_none());
        a.publish_suggestions(a.generation, "ni", json!(["stale"]));
        assert!(a.screen.route.params["_suggestions"].is_null());
        a.editable_snapshot(id, "你好🌱".into(), [4, 4], [0, 4])
            .unwrap();
        a.editable_snapshot(id, "你好🌱".into(), [4, 4], [-1, -1])
            .unwrap();
        assert!(!a.editor.composing && a.suggest_at.is_some());
        let deadline = a.suggest_at;
        a.rebuild = false;
        a.editable_snapshot(id, "你好🌱".into(), [4, 1], [-1, -1])
            .unwrap();
        assert_eq!(a.editor.cursor, "你".len());
        assert_eq!(a.suggest_at, deadline);
        assert!(!a.rebuild);
        assert!(
            a.editable_snapshot(id, "你好🌱".into(), [3, 3], [-1, -1])
                .is_err()
        );
        assert_eq!(a.editor.cursor, "你".len());
        assert_eq!(a.input_connection().unwrap().0, id);
        let c = a
            .editable_snapshot(id, "你\n好🌱".into(), [5, 2], [-1, -1])
            .unwrap()
            .unwrap();
        assert_eq!(
            (c.text.as_str(), c.selection.base, c.selection.extent),
            ("你好🌱", 4, 1)
        );
        assert_eq!(a.input_connection().unwrap().0, id);
        a.dispatch(
            &mut engine,
            Action::Input {
                label: "歌词".into(),
                initial: String::new(),
                submit: Box::new(Action::Run("tracks.lyrics", json!({"op":"paste"}))),
            },
        );
        let (new_id, false, true) = a.input_connection().unwrap() else {
            panic!()
        };
        assert_ne!(new_id, id);
        a.editable_snapshot(id, "late".into(), [4, 4], [-1, -1])
            .unwrap();
        assert_eq!(a.input_text(), Some(""));
        a.editable_snapshot(new_id, "甲\n乙".into(), [3, 3], [-1, -1])
            .unwrap();
        assert_eq!(a.input_text(), Some("甲\n乙"));
        a.blur();
        a.dispatch(&mut engine, run("ui.focus"));
        assert_eq!(a.input_text(), Some("甲\n乙"));
        assert_ne!(a.input_connection().unwrap().0, new_id);
    }
}
