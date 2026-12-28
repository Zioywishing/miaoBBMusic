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
    TextDocumentConfig, TextEditingController, TextEditingValue, TextRange, TextSelection,
};
use lim_ui_core::UiEngine;

impl App {
    fn ime_config(&self) -> (ImeConfig, bool, bool) {
        let search = self.modal.is_none() && self.screen.route.name == "search";
        let multiline = self.discussion.composer.is_some()
            || matches!(&self.modal, Some(Modal::Input(_, Action::Run("tracks.lyrics", p))) if p["op"] == "paste");
        let config = ImeConfig {
            action: if search {
                ImeAction::Search
            } else if multiline {
                ImeAction::Newline
            } else {
                ImeAction::Done
            },
            multiline,
            ..Default::default()
        };
        (config, search, multiline)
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
                doc_val
                    .composing
                    .map(|r| Utf16Range::new(r.start, r.end))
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

    pub(super) fn sync_ime_host(&mut self, engine: &UiEngine) {
        if self.platform.uses_native_editor() {
            return;
        }
        if !self.editor.active {
            if self.host_io.is_ime_open() {
                let _ = self.host_io.close_ime(ImeCloseReason::AppClosed);
            }
            return;
        }
        let (config, _, multiline) = self.ime_config();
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
        let (config, search, multiline) = self.ime_config();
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

    pub(crate) fn editable_snapshot(
        &mut self,
        id: u64,
        text: String,
        selection: [i32; 2],
        composing: [i32; 2],
    ) -> Result<Option<TextEditingValue>> {
        let conn = ImeConnectionId(id);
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
            composing: doc_val
                .composing
                .map(|r| Utf16Range::new(r.start, r.end)),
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

    /// Strips any uncommitted IME composition range from `editor.document` and
    /// `editor.text` when focus is lost or the window is occluded.
    pub(super) fn cancel_composition(&mut self) {
        // Android's native `LimEditText` owns its Editable and survives
        // `onPause` (`Occluded(true)`). Silently stripping composing text in
        // Rust would desync Rust state from the visible `LimEditText`.
        if self.platform.uses_native_editor() {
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

    pub(super) fn handle_ime_event(
        &mut self,
        engine: &mut UiEngine,
        ev: ImeEvent,
    ) -> Result<bool> {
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
                match action {
                    ImeAction::Newline => {
                        self.text("\n");
                        Ok(true)
                    }
                    ImeAction::Search | ImeAction::Done | ImeAction::Go | ImeAction::Send => {
                        self.submit(engine);
                        Ok(true)
                    }
                    ImeAction::Next => {
                        self.blur();
                        Ok(true)
                    }
                    _ => Ok(false),
                }
            }
            ImeEvent::Command {
                connection,
                command,
            } => {
                if !self.editor.active || self.host_io.active_ime_connection() != Some(connection) {
                    return Ok(false);
                }
                match command {
                    EditCommand::Action(ImeAction::Newline) => self.text("\n"),
                    EditCommand::Action(_) => self.submit(engine),
                    EditCommand::DeleteBackward => {
                        self.key(engine, Key::Backspace);
                    }
                    EditCommand::DeleteForward => {
                        self.key(engine, Key::Delete);
                    }
                    EditCommand::MoveLeft => {
                        self.key(engine, Key::Left);
                    }
                    EditCommand::MoveRight => {
                        self.key(engine, Key::Right);
                    }
                    EditCommand::MoveUp => {
                        self.key(engine, Key::Up);
                    }
                    EditCommand::MoveDown => {
                        self.key(engine, Key::Down);
                    }
                    EditCommand::MoveLineStart | EditCommand::MoveDocStart => {
                        self.key(engine, Key::Home);
                    }
                    EditCommand::MoveLineEnd | EditCommand::MoveDocEnd => {
                        self.key(engine, Key::End);
                    }
                    EditCommand::InsertTab => {
                        self.key(engine, Key::Tab);
                    }
                    EditCommand::InsertBacktab => {
                        self.key(engine, Key::ShiftTab);
                    }
                    EditCommand::SelectAll => {
                        self.key(engine, Key::SelectAll);
                    }
                    EditCommand::Cancel => {
                        self.key(engine, Key::Escape);
                    }
                    EditCommand::Copy => {
                        if let Some(t) = self.input_text() {
                            let t = t.to_owned();
                            let _ = self.platform.clipboard().write_text(&t);
                        }
                    }
                    EditCommand::Cut => {
                        if let Some(t) = self.input_text() {
                            let t = t.to_owned();
                            if self.platform.clipboard().write_text(&t).is_ok() {
                                self.editor.all = true;
                                self.key(engine, Key::Backspace);
                            }
                        }
                    }
                    EditCommand::Paste => {
                        if let Ok(Some(t)) = self.platform.clipboard().read_text() {
                            self.text(&t);
                        }
                    }
                    _ => return Ok(false),
                }
                Ok(true)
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
        a.receive(
            &mut engine,
            Event::Suggested(a.generation, "ni".into(), json!(["stale"])),
        );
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
