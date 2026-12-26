//! Android's Editable is authoritative during an edit. Keep one LIM input
//! connection per field, including across IME inset and viewport changes.
use super::*;
use lim_input::{
    ImeAction, ImeConfig, ImeConnectionId, ImeState, android_reconcile_editable_for_connection,
    utf16_to_utf8,
};
use lim_text_input::{
    TextDocumentConfig, TextEditingController, TextEditingValue, TextRange, TextSelection,
};

impl App {
    pub(super) fn input_connection(&mut self) -> Result<(u64, bool, bool)> {
        let search = self.modal.is_none() && self.screen.route.name == "search";
        let multiline = matches!(&self.modal,Some(Modal::Input(_, Action::Run("tracks.lyrics",p))) if p["op"]=="paste");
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
        if let Some(id) = self.ime.active_connection()
            && self.ime.config() == Some(&config)
            && self.ime.state().is_some_and(|s| s.text == self.editor.text)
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
        self.editor.document = doc;
        let id = self
            .ime
            .open(config, ImeState::from_text_end(self.editor.text.clone()))?;
        Ok((id.0, search, multiline))
    }

    pub(super) fn editable_snapshot(
        &mut self,
        id: u64,
        text: String,
        selection: [i32; 2],
        composing: [i32; 2],
    ) -> Result<Option<TextEditingValue>> {
        let conn = ImeConnectionId(id);
        if !self.editor.active || self.ime.active_connection() != Some(conn) {
            return Ok(None);
        }
        if android_reconcile_editable_for_connection(
            &mut self.ime,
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
        let state = self.ime.state().expect("active input connection");
        let pos = state
            .selection
            .expect("Editable always supplies a selection");
        let effects = self.editor.document.apply_ime_value(TextEditingValue {
            text: state.text.clone(),
            selection: TextSelection::new(pos.base, pos.extent),
            composing: state.composing.map(|r| TextRange::new(r.start, r.end)),
        })?;
        let state = self.editor.document.value();
        let correction = effects.sync_to_ime.then(|| state.clone());
        if effects.sync_to_ime {
            self.ime.set_state(
                conn,
                ImeState {
                    text: state.text.clone(),
                    selection: Some(lim_input::ImeSelection::new(
                        state.selection.base,
                        state.selection.extent,
                    )),
                    composing: state
                        .composing
                        .map(|r| lim_input::Utf16Range::new(r.start, r.end)),
                },
            )?;
        }
        let pos = state.selection;
        self.editor.cursor = utf16_to_utf8(&state.text, pos.extent)?;
        self.editor.all = pos.base != pos.extent
            && (pos.base == 0 || pos.extent == 0)
            && utf16_to_utf8(&state.text, pos.base.max(pos.extent))? == state.text.len();
        let composing = state.composing.is_some();
        if self.editor.text != state.text || self.editor.composing != composing {
            self.editor.text.clone_from(&state.text);
            self.editor.composing = composing;
            self.edited();
        }
        // Caret movement and selection alone never trigger a page re-layout.
        Ok(correction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn composing_and_selection_are_directional_surrogate_safe_and_session_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = App::new(dir.path().into(), true).unwrap();
        a.navigate(Route::root("search"), true);
        a.focus_search();
        let (id, search, multiline) = a.input_connection().unwrap();
        assert!(search && !multiline);
        a.editable_snapshot(id, "ni".into(), [2, 2], [0, 2])
            .unwrap();
        assert!(a.editor.composing && a.suggest_at.is_none());
        a.receive(Event::Suggested(
            a.generation,
            "ni".into(),
            json!(["stale"]),
        ));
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
        a.dispatch(Action::Input {
            label: "歌词".into(),
            initial: String::new(),
            submit: Box::new(Action::Run("tracks.lyrics", json!({"op":"paste"}))),
        });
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
        a.dispatch(run("ui.focus"));
        assert_eq!(a.input_text(), Some("甲\n乙"));
        assert_ne!(a.input_connection().unwrap().0, new_id);
    }
}
