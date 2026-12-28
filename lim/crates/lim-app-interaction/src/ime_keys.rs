//! Keyboard shortcut/editing routing, generational IME event coordination, and native text
//! context menu handling.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;

use lim_a11y::accesskit::{
    Action as A11yAction, ActionRequest as A11yActionRequest, TreeId as AkTreeId,
};
use lim_host::{EventResult, HostIo, TextMenuEvent, TextMenuToken};
use lim_input::{
    EditCommand, ImeCloseReason, ImeConnectionId, ImeEvent, KeyEvent, KeyPhase, LogicalKey,
};
use lim_scroll_store::ScrollStore;

use crate::AppInteraction;
use crate::sink::{
    A11yTreeAccess, EngineAccess, InteractionError, InteractionIntent, InteractionSink,
    TextEditCommand,
};

impl AppInteraction {
    /// Processes a raw hardware [`KeyEvent`] through [`lim_input::KeyboardState`] and dispatches
    /// every normalized event through [`Self::on_key_event`].
    pub fn push_raw_key_event<E, A, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        sink: &mut S,
        mut raw: KeyEvent,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        A: A11yTreeAccess,
        S: InteractionSink,
    {
        if raw.phase == KeyPhase::Repeat && !self.keyboard.is_physical_pressed(raw.physical) {
            raw.phase = KeyPhase::Down;
        }
        let events = self
            .keyboard
            .process(raw)
            .map_err(|e| InteractionError::Plugin(format!("KeyboardState::process: {e}")))?;
        let mut combined = EventResult::IGNORED;
        for kev in &events {
            let res = self.on_key_event(engine, host_io, scrolls, a11y, sink, kev)?;
            combined.handled |= res.handled;
            combined.needs_redraw |= res.needs_redraw;
        }
        Ok(combined)
    }

    /// Unified normalized hardware keyboard handler.
    ///
    /// - When an IME session is open and marked text composition is active, returns
    ///   [`EventResult::IGNORED`] so the native OS IME handles composition cleanly.
    /// - Otherwise routes desktop editing / navigation keys (`SelectAll`, `Copy`, `Cut`, `Paste`,
    ///   `Undo`/`Redo`, arrows, `Home`/`End`, `Backspace`/`Delete`, `Enter`) as typed
    ///   [`TextEditCommand`]s while letting printable typing pass through to the OS IME.
    /// - When no IME session is open, handles `Tab` focus traversal, focus-ring `Enter`/`Space`
    ///   activation, read-only selection `Escape`/`Copy`/`SelectAll`, and forwards remaining
    ///   keys as [`InteractionIntent::KeyShortcut`].
    pub fn on_key_event<E, A, S>(
        &mut self,
        engine: &E,
        host_io: &Rc<RefCell<HostIo>>,
        scrolls: &Rc<RefCell<ScrollStore>>,
        a11y: &A,
        sink: &mut S,
        event: &KeyEvent,
    ) -> Result<EventResult, InteractionError<S::Error>>
    where
        E: EngineAccess<Error = S::Error>,
        A: A11yTreeAccess,
        S: InteractionSink,
    {
        self.last_key_modifiers = event.modifiers;
        if !matches!(event.phase, KeyPhase::Down | KeyPhase::Repeat) {
            return Ok(EventResult::IGNORED);
        }

        let (ime_open, has_marked) = {
            let io = host_io.borrow();
            (io.is_ime_open(), io.ime_session().has_marked_text())
        };

        let meta = event.modifiers.meta();
        let ctrl = event.modifiers.control();
        let alt = event.modifiers.alt();
        let shift = event.modifiers.shift();
        let cmd = meta || ctrl;

        if ime_open {
            if has_marked {
                return Ok(EventResult::IGNORED);
            }
            self.reset_caret_blink();

            if event.logical == LogicalKey::TAB
                && event.phase == KeyPhase::Down
                && !meta
                && !ctrl
                && !alt
            {
                if self.move_a11y_focus(engine, scrolls, a11y, !shift)?.is_some() {
                    return Ok(EventResult::HANDLED_REDRAW);
                }
                return Ok(EventResult::IGNORED);
            }

            if event.logical == LogicalKey::ESCAPE {
                if event.phase != KeyPhase::Down {
                    return Ok(EventResult::IGNORED);
                }
                let handled = sink
                    .dispatch(InteractionIntent::KeyShortcut(event))
                    .map_err(InteractionError::Sink)?;
                return Ok(if handled {
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                });
            }

            if cmd
                && !alt
                && let Some(ch) = event.logical.as_char()
            {
                match ch.to_ascii_lowercase() {
                    'a' => return self.dispatch_text_edit(sink, TextEditCommand::SelectAll),
                    'c' => return self.dispatch_text_edit(sink, TextEditCommand::Copy),
                    'x' => return self.dispatch_text_edit(sink, TextEditCommand::Cut),
                    'v' => {
                        if let Some(clip) = sink.read_clipboard_text() {
                            return self.dispatch_text_edit(sink, TextEditCommand::Paste(&clip));
                        }
                        return Ok(EventResult::HANDLED);
                    }
                    'z' => {
                        let edit = if shift {
                            TextEditCommand::Redo
                        } else {
                            TextEditCommand::Undo
                        };
                        return self.dispatch_text_edit(sink, edit);
                    }
                    _ => {
                        if event.phase == KeyPhase::Down {
                            let handled = sink
                                .dispatch(InteractionIntent::KeyShortcut(event))
                                .map_err(InteractionError::Sink)?;
                            if handled {
                                return Ok(EventResult::HANDLED_REDRAW);
                            }
                        }
                        return Ok(EventResult::IGNORED);
                    }
                }
            }

            let edit_cmd = match event.logical {
                LogicalKey::ARROW_LEFT => Some(if meta {
                    TextEditCommand::MoveLineStart { select: shift }
                } else if alt || ctrl {
                    TextEditCommand::MoveWordLeft { select: shift }
                } else {
                    TextEditCommand::MoveLeft { select: shift }
                }),
                LogicalKey::ARROW_RIGHT => Some(if meta {
                    TextEditCommand::MoveLineEnd { select: shift }
                } else if alt || ctrl {
                    TextEditCommand::MoveWordRight { select: shift }
                } else {
                    TextEditCommand::MoveRight { select: shift }
                }),
                LogicalKey::HOME => Some(TextEditCommand::MoveLineStart { select: shift }),
                LogicalKey::END => Some(TextEditCommand::MoveLineEnd { select: shift }),
                LogicalKey::BACKSPACE => Some(if meta {
                    TextEditCommand::DeleteToLineStart
                } else if alt || ctrl {
                    TextEditCommand::DeleteWordBackward
                } else {
                    TextEditCommand::DeleteBackward
                }),
                LogicalKey::DELETE => Some(if alt || ctrl {
                    TextEditCommand::DeleteWordForward
                } else {
                    TextEditCommand::DeleteForward
                }),
                LogicalKey::ENTER => Some(TextEditCommand::Submit),
                _ => None,
            };

            if let Some(edit) = edit_cmd {
                return self.dispatch_text_edit(sink, edit);
            }
            return Ok(EventResult::IGNORED);
        }

        if event.phase != KeyPhase::Down {
            return Ok(EventResult::IGNORED);
        }

        if event.logical == LogicalKey::TAB && !meta && !ctrl && !alt {
            if self.move_a11y_focus(engine, scrolls, a11y, !shift)?.is_some() {
                return Ok(EventResult::HANDLED_REDRAW);
            }
            return Ok(EventResult::IGNORED);
        }

        if self.focus_ring_visible
            && !meta
            && !ctrl
            && !alt
            && (event.logical == LogicalKey::ENTER || event.logical == LogicalKey::SPACE)
            && let Some(ak_id) = self.focus_ring_target_ak
        {
            let req = A11yActionRequest {
                action: A11yAction::Click,
                target_tree: AkTreeId::ROOT,
                target_node: ak_id,
                data: None,
            };
            if self.on_a11y_action(engine, scrolls, a11y, sink, &req)? {
                return Ok(EventResult::HANDLED_REDRAW);
            }
        }

        if event.logical == LogicalKey::ESCAPE {
            if sink
                .dispatch(InteractionIntent::TextEdit(TextEditCommand::Cancel))
                .map_err(InteractionError::Sink)?
            {
                return Ok(EventResult::HANDLED_REDRAW);
            }
            let handled = sink
                .dispatch(InteractionIntent::KeyShortcut(event))
                .map_err(InteractionError::Sink)?;
            return Ok(if handled {
                EventResult::HANDLED_REDRAW
            } else {
                EventResult::IGNORED
            });
        }

        if cmd
            && !alt
            && let Some(ch) = event.logical.as_char()
        {
            let cmd_opt = match ch.to_ascii_lowercase() {
                'c' => Some(TextEditCommand::Copy),
                'a' => Some(TextEditCommand::SelectAll),
                _ => None,
            };
            if let Some(edit_cmd) = cmd_opt
                && sink
                    .dispatch(InteractionIntent::TextEdit(edit_cmd))
                    .map_err(InteractionError::Sink)?
            {
                return Ok(EventResult::HANDLED_REDRAW);
            }
        }

        let handled = sink
            .dispatch(InteractionIntent::KeyShortcut(event))
            .map_err(InteractionError::Sink)?;
        Ok(if handled {
            EventResult::HANDLED_REDRAW
        } else {
            EventResult::IGNORED
        })
    }

    /// Handles a normalized generational [`ImeEvent`] against the single authoritative `host_io`
    /// and dispatches typed state/edit intents to `sink`.
    pub fn on_ime_event<S: InteractionSink>(
        &mut self,
        host_io: &Rc<RefCell<HostIo>>,
        sink: &mut S,
        event: &ImeEvent,
    ) -> Result<EventResult, InteractionError<S::Error>> {
        self.reset_caret_blink();
        match event {
            ImeEvent::StateChanged { state, .. } => {
                host_io.borrow_mut().update_ime_mirror_silent(state.clone());
                let handled = sink
                    .dispatch(InteractionIntent::ImeState(state))
                    .map_err(InteractionError::Sink)?;
                Ok(if handled {
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::REDRAW
                })
            }
            ImeEvent::Command { command, .. } => match command {
                EditCommand::DeleteBackward => {
                    self.dispatch_text_edit(sink, TextEditCommand::DeleteBackward)
                }
                EditCommand::DeleteForward => {
                    self.dispatch_text_edit(sink, TextEditCommand::DeleteForward)
                }
                EditCommand::DeleteWordBackward => {
                    self.dispatch_text_edit(sink, TextEditCommand::DeleteWordBackward)
                }
                EditCommand::DeleteWordForward => {
                    self.dispatch_text_edit(sink, TextEditCommand::DeleteWordForward)
                }
                EditCommand::DeleteToLineStart => {
                    self.dispatch_text_edit(sink, TextEditCommand::DeleteToLineStart)
                }
                EditCommand::DeleteToLineEnd => {
                    self.dispatch_text_edit(sink, TextEditCommand::DeleteToLineEnd)
                }
                EditCommand::MoveLeft => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveLeft { select: false })
                }
                EditCommand::MoveRight => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveRight { select: false })
                }
                EditCommand::MoveLeftSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveLeft { select: true })
                }
                EditCommand::MoveRightSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveRight { select: true })
                }
                EditCommand::MoveWordLeft => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveWordLeft { select: false })
                }
                EditCommand::MoveWordRight => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveWordRight { select: false })
                }
                EditCommand::MoveWordLeftSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveWordLeft { select: true })
                }
                EditCommand::MoveWordRightSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveWordRight { select: true })
                }
                EditCommand::MoveLineStart => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveLineStart { select: false })
                }
                EditCommand::MoveLineEnd => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveLineEnd { select: false })
                }
                EditCommand::MoveLineStartSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveLineStart { select: true })
                }
                EditCommand::MoveLineEndSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveLineEnd { select: true })
                }
                EditCommand::MoveDocStart => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveDocStart { select: false })
                }
                EditCommand::MoveDocEnd => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveDocEnd { select: false })
                }
                EditCommand::MoveDocStartSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveDocStart { select: true })
                }
                EditCommand::MoveDocEndSelect => {
                    self.dispatch_text_edit(sink, TextEditCommand::MoveDocEnd { select: true })
                }
                EditCommand::SelectAll => self.dispatch_text_edit(sink, TextEditCommand::SelectAll),
                EditCommand::Copy => self.dispatch_text_edit(sink, TextEditCommand::Copy),
                EditCommand::Cut => self.dispatch_text_edit(sink, TextEditCommand::Cut),
                EditCommand::Paste => {
                    if let Some(clip) = sink.read_clipboard_text() {
                        self.dispatch_text_edit(sink, TextEditCommand::Paste(&clip))
                    } else {
                        Ok(EventResult::HANDLED)
                    }
                }
                EditCommand::Cancel => {
                    let handled = sink
                        .dispatch(InteractionIntent::TextEdit(TextEditCommand::Cancel))
                        .map_err(InteractionError::Sink)?;
                    Ok(if handled {
                        EventResult::HANDLED_REDRAW
                    } else {
                        EventResult::IGNORED
                    })
                }
                EditCommand::Action(_) => self.dispatch_text_edit(sink, TextEditCommand::Submit),
                _ => Ok(EventResult::IGNORED),
            },
            ImeEvent::Action { .. } => self.dispatch_text_edit(sink, TextEditCommand::Submit),
            ImeEvent::Closed {
                connection, reason, ..
            } => {
                if host_io.borrow().active_ime_connection() != Some(*connection) {
                    return Ok(EventResult::IGNORED);
                }
                host_io.borrow_mut().close_ime(*reason);
                self.registry.borrow_mut().clear_auto_scroll();
                self.reset_caret_blink();
                if *reason != ImeCloseReason::AppClosed {
                    let _ = sink
                        .dispatch(InteractionIntent::TextEdit(TextEditCommand::Blur))
                        .map_err(InteractionError::Sink)?;
                    host_io.borrow_mut().suppress_close_echo(*connection);
                    return Ok(EventResult::HANDLED_REDRAW);
                }
                Ok(EventResult::IGNORED)
            }
        }
    }

    /// Convenience wrapper for platform-initiated IME dismissal by numeric `connection_id`.
    pub fn on_platform_ime_closed<S: InteractionSink>(
        &mut self,
        host_io: &Rc<RefCell<HostIo>>,
        sink: &mut S,
        connection_id: u64,
        reason: ImeCloseReason,
    ) -> Result<EventResult, InteractionError<S::Error>> {
        if connection_id == 0 {
            return Ok(EventResult::IGNORED);
        }
        let ev = ImeEvent::Closed {
            connection: ImeConnectionId(connection_id),
            reason,
        };
        self.on_ime_event(host_io, sink, &ev)
    }

    /// Handles a native OS text context menu callback event (`Action`, `ReplaceSelection`, or
    /// `Dismissed`).
    pub fn on_text_menu_event<S: InteractionSink>(
        &mut self,
        host_io: &Rc<RefCell<HostIo>>,
        sink: &mut S,
        event: &TextMenuEvent,
    ) -> Result<bool, InteractionError<S::Error>> {
        if let TextMenuEvent::Dismissed { token } = event {
            host_io.borrow_mut().on_text_menu_dismissed(*token);
        }
        sink.dispatch(InteractionIntent::TextMenu(event))
            .map_err(InteractionError::Sink)
    }

    /// Hides any active native OS text context menu and notifies `sink` of its dismissal.
    pub(crate) fn hide_active_text_menu<S: InteractionSink>(
        &mut self,
        host_io: &Rc<RefCell<HostIo>>,
        sink: &mut S,
    ) {
        let tok = host_io.borrow().active_text_menu_token();
        if tok == 0 {
            return;
        }
        host_io.borrow_mut().hide_text_menu(TextMenuToken(tok));
        let _ = sink.dispatch(InteractionIntent::TextMenu(&TextMenuEvent::Dismissed {
            token: TextMenuToken(tok),
        }));
    }

    /// Injects pasted UTF-8 text via [`TextEditCommand::Paste`].
    pub fn inject_clipboard_paste<S: InteractionSink>(
        &mut self,
        sink: &mut S,
        text: &str,
    ) -> Result<bool, InteractionError<S::Error>> {
        sink.dispatch(InteractionIntent::TextEdit(TextEditCommand::Paste(text)))
            .map_err(InteractionError::Sink)
    }

    /// Injects direct UTF-8 text insertion (e.g. Android hardware keyboard) via
    /// [`TextEditCommand::InsertText`].
    pub fn inject_text_insert<S: InteractionSink>(
        &mut self,
        sink: &mut S,
        text: &str,
    ) -> Result<bool, InteractionError<S::Error>> {
        if text.is_empty() {
            return Ok(false);
        }
        sink.dispatch(InteractionIntent::TextEdit(TextEditCommand::InsertText(
            text,
        )))
        .map_err(InteractionError::Sink)
    }

    fn dispatch_text_edit<S: InteractionSink>(
        &mut self,
        sink: &mut S,
        cmd: TextEditCommand<'_>,
    ) -> Result<EventResult, InteractionError<S::Error>> {
        let handled = sink
            .dispatch(InteractionIntent::TextEdit(cmd))
            .map_err(InteractionError::Sink)?;
        Ok(if handled {
            EventResult::HANDLED_REDRAW
        } else {
            EventResult::HANDLED
        })
    }
}
