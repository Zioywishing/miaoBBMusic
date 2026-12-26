//! Lean, pure-Rust Flutter-style [`TextEditingController`] for editable inputs and read-only
//! selectable text.
//!
//! Contains zero gesture-recognition slop/timers, zero caret-blink timers, and zero UI chrome
//! state (handles/toolbars/cursor shapes). Gesture recognizers (`lim-gestures`) and UI chrome
//! layers drive this model through its pure editing, selection, handle-drag, and viewport-scroll
//! methods.

use std::collections::VecDeque;

use crate::TextInputError;
use crate::utf16::{
    TextPosition, TextRange, TextSelection, clamp_utf16_ceil, clamp_utf16_floor, line_end_utf16,
    line_start_utf16, next_char_utf16, next_word_utf16, prev_char_utf16, prev_word_utf16,
    slice_utf16, truncate_utf16, utf16_len, utf16_range_to_utf8, word_range_at_utf16,
};
use crate::value::{TextEditingDelta, TextEditingValue};

/// Edge threshold (in logical dp/px) that triggers horizontal auto-scroll while drag-selecting.
const AUTO_SCROLL_EDGE_DP: f32 = 14.0;
/// Margin (in logical dp/px) kept around the caret when clamping horizontal viewport scroll.
const CARET_SCROLL_MARGIN_DP: f32 = 4.0;

/// Configuration for a [`TextEditingController`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDocumentConfig {
    /// Whether newlines (`\n`) are permitted. When `false`, `\r` and `\n` are stripped on input.
    pub multiline: bool,
    /// When `true`, selection, navigation, `SelectAll`, `CollapseSelection`, `Copy`, handle drag,
    /// and selection drag work cleanly for read-only selectable text, while mutating actions and
    /// IME updates return [`TextInputError::ReadOnly`].
    pub read_only: bool,
    /// When `true` (e.g., password input), `Copy` and `Cut` produce no clipboard output.
    pub obscure: bool,
    /// Optional maximum text length in UTF-16 code units (enforced without splitting surrogates).
    pub max_utf16_len: Option<u32>,
    /// Maximum number of snapshots retained in the undo/redo history stacks.
    pub max_undo_steps: usize,
}

impl Default for TextDocumentConfig {
    fn default() -> Self {
        Self {
            multiline: false,
            read_only: false,
            obscure: false,
            max_utf16_len: None,
            max_undo_steps: 64,
        }
    }
}

/// Selection handle being dragged by an external touch/pointer gesture recognizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectionHandle {
    /// Single collapsed-caret drag handle.
    Caret,
    /// Leading (`start`) handle of a range selection.
    Start,
    /// Trailing (`end`) handle of a range selection.
    End,
}

/// High-level editing, navigation, selection, clipboard, and undo/redo actions accepted by
/// [`TextEditingController::apply_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextEditAction {
    /// Inserts text at the active selection or composing range.
    InsertText(String),
    /// Deletes the active selection or one Unicode scalar backward.
    DeleteBackward,
    /// Deletes the active selection or one Unicode scalar forward.
    DeleteForward,
    /// Deletes the active selection or back to the previous word boundary.
    DeleteWordBackward,
    /// Deletes the active selection or forward to the next word boundary.
    DeleteWordForward,
    /// Deletes the active selection or back to the start of the current line.
    DeleteToLineStart,
    /// Deletes the active selection or forward to the end of the current line.
    DeleteToLineEnd,
    /// Moves the caret one scalar left, or collapses a selection to its start when `!select`.
    MoveLeft {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves the caret one scalar right, or collapses a selection to its end when `!select`.
    MoveRight {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves to the previous word boundary.
    MoveWordLeft {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves to the next word boundary.
    MoveWordRight {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves to the start of the current line.
    MoveLineStart {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves to the end of the current line.
    MoveLineEnd {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves to the start of the document (`0`).
    MoveDocStart {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Moves to the end of the document (`utf16_len`).
    MoveDocEnd {
        /// When `true`, anchors `base` and extends `extent`.
        select: bool,
    },
    /// Selects the entire document `[0, utf16_len)`.
    SelectAll,
    /// Collapses the current selection to its start (`to_end: false`) or end (`to_end: true`).
    CollapseSelection {
        /// When `true`, collapses to `selection.end()`; otherwise collapses to `selection.start()`.
        to_end: bool,
    },
    /// Copies the selected slice into [`TextEditEffects::clipboard_write`] (no-op if collapsed or obscure).
    Copy,
    /// Cuts the selected slice into [`TextEditEffects::clipboard_write`] (returns
    /// [`TextInputError::ReadOnly`] if read-only; no-op if collapsed or obscure).
    Cut,
    /// Replaces the active selection or composing range with sanitized clipboard text.
    Paste(String),
    /// Restores the previous snapshot from the undo stack.
    Undo,
    /// Re-applies the next snapshot from the redo stack.
    Redo,
}

/// Pure side-effect flags returned by [`TextEditingController`] operations for the host/app layer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextEditEffects {
    /// `true` if the text content changed.
    pub text_changed: bool,
    /// `true` if the selection (including affinity) changed.
    pub selection_changed: bool,
    /// `true` if the IME composing range changed.
    pub composing_changed: bool,
    /// `true` when the edit originated inside the app/controller and must be pushed to the OS IME;
    /// strictly `false` on `apply_ime_value` / `apply_ime_delta` unless config sanitization altered it,
    /// and always `false` when `read_only` is enabled.
    pub sync_to_ime: bool,
    /// Text that the host should write to the system clipboard (from `Copy` or `Cut`).
    pub clipboard_write: Option<String>,
    /// `true` when the host should read the system clipboard and dispatch `Paste`.
    pub request_paste: bool,
}

impl TextEditEffects {
    /// Returns `true` if any observable effect flag or payload is set.
    #[inline]
    #[must_use]
    pub fn has_any(&self) -> bool {
        self.text_changed
            || self.selection_changed
            || self.composing_changed
            || self.sync_to_ime
            || self.clipboard_write.is_some()
            || self.request_paste
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UndoEntry {
    text: String,
    selection: TextSelection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionDragMode {
    Character { anchor: TextPosition },
    Word { anchor_word: TextRange },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HandleDragMode {
    Caret,
    Range { fixed_anchor: u32 },
}

/// Pure, single-source-of-truth text editing & selection controller usable for both editable
/// text inputs and read-only selectable text.
#[derive(Debug, Clone)]
pub struct TextEditingController {
    config: TextDocumentConfig,
    value: TextEditingValue,
    scroll_x: f32,
    revision: u64,
    undo_stack: VecDeque<UndoEntry>,
    redo_stack: VecDeque<UndoEntry>,
    pre_composing_undo: Option<UndoEntry>,
    selection_drag: Option<SelectionDragMode>,
    handle_drag: Option<HandleDragMode>,
}

impl Default for TextEditingController {
    fn default() -> Self {
        Self::new(TextDocumentConfig::default())
    }
}

impl TextEditingController {
    /// Creates a new empty [`TextEditingController`] with the given `config`.
    #[must_use]
    pub fn new(config: TextDocumentConfig) -> Self {
        Self {
            config,
            value: TextEditingValue::empty(),
            scroll_x: 0.0,
            revision: 0,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            pre_composing_undo: None,
            selection_drag: None,
            handle_drag: None,
        }
    }

    /// Returns the authoritative [`TextEditingValue`].
    #[inline]
    #[must_use]
    pub fn value(&self) -> &TextEditingValue {
        &self.value
    }

    /// Returns the controller's [`TextDocumentConfig`].
    #[inline]
    #[must_use]
    pub fn config(&self) -> &TextDocumentConfig {
        &self.config
    }

    /// Returns the monotonically increasing state revision counter.
    #[inline]
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns `true` if at least one undo snapshot is available.
    #[inline]
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns `true` if at least one redo snapshot is available.
    #[inline]
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns the current horizontal viewport scroll offset in logical px/dp (`>= 0`).
    #[inline]
    #[must_use]
    pub const fn scroll_x(&self) -> f32 {
        self.scroll_x
    }

    /// Programmatically replaces the text buffer (applying `multiline` and `max_utf16_len`
    /// sanitization), clears any active composing range, and collapses selection to the end of
    /// the sanitized text.
    ///
    /// Allowed even when `read_only` is `true` so callers can populate read-only selectable text.
    pub fn set_text(&mut self, text: &str) -> TextEditEffects {
        let sanitized = self.sanitize_full_text(text);
        let next_sel = TextSelection::collapsed(utf16_len(&sanitized));

        let text_changed = sanitized != self.value.text;
        let selection_changed = next_sel != self.value.selection;
        let composing_changed = self.value.composing.is_some();
        let changed = text_changed || selection_changed || composing_changed;

        self.selection_drag = None;
        self.handle_drag = None;

        if !changed {
            return TextEditEffects::default();
        }

        self.value.text = sanitized;
        self.value.selection = next_sel;
        self.value.composing = None;
        self.pre_composing_undo = None;
        self.revision = self.revision.saturating_add(1);

        TextEditEffects {
            text_changed,
            selection_changed,
            composing_changed,
            sync_to_ime: !self.config.read_only,
            ..TextEditEffects::default()
        }
    }

    /// Programmatically replaces the full [`TextEditingValue`] after strictly validating all
    /// UTF-16 selection and composing boundaries.
    pub fn set_value(&mut self, value: TextEditingValue) -> Result<TextEditEffects, TextInputError> {
        value.validate()?;

        let text_changed = value.text != self.value.text;
        let selection_changed = value.selection != self.value.selection;
        let composing_changed = value.composing != self.value.composing;
        let changed = text_changed || selection_changed || composing_changed;

        self.selection_drag = None;
        self.handle_drag = None;

        if !changed {
            return Ok(TextEditEffects::default());
        }

        self.value = value;
        if self.value.composing.is_none() {
            self.pre_composing_undo = None;
        }
        self.revision = self.revision.saturating_add(1);

        Ok(TextEditEffects {
            text_changed,
            selection_changed,
            composing_changed,
            sync_to_ime: !self.config.read_only,
            ..TextEditEffects::default()
        })
    }

    /// Applies an authoritative platform IME [`TextEditingValue`] update.
    ///
    /// Rejects with [`TextInputError::ReadOnly`] when `read_only` is enabled, strictly validates
    /// UTF-16 boundaries, enforces `multiline` and `max_utf16_len` sanitization, pushes an undo
    /// snapshot when committed text changes, and sets [`TextEditEffects::sync_to_ime`] to `true`
    /// ONLY if config sanitization altered the incoming IME value (preventing echo loops).
    pub fn apply_ime_value(
        &mut self,
        value: TextEditingValue,
    ) -> Result<TextEditEffects, TextInputError> {
        if self.config.read_only {
            return Err(TextInputError::ReadOnly);
        }
        value.validate()?;

        let (sanitized, modified_by_config) = self.sanitize_value(value);

        let text_changed = sanitized.text != self.value.text;
        let selection_changed = sanitized.selection != self.value.selection;
        let composing_changed = sanitized.composing != self.value.composing;

        if sanitized.composing.is_some() {
            if self.value.composing.is_none() {
                self.pre_composing_undo = Some(UndoEntry {
                    text: self.value.text.clone(),
                    selection: self.value.selection,
                });
            }
        } else if text_changed || self.pre_composing_undo.is_some() {
            let entry = self.pre_composing_undo.take().unwrap_or_else(|| UndoEntry {
                text: self.value.text.clone(),
                selection: self.value.selection,
            });
            if entry.text != sanitized.text {
                Self::push_bounded(&mut self.undo_stack, entry, self.config.max_undo_steps);
                self.redo_stack.clear();
            }
        }

        if text_changed {
            self.selection_drag = None;
            self.handle_drag = None;
        }

        self.value = sanitized;
        if self.value.composing.is_none() {
            self.pre_composing_undo = None;
        }

        if text_changed || selection_changed || composing_changed {
            self.revision = self.revision.saturating_add(1);
        }

        Ok(TextEditEffects {
            text_changed,
            selection_changed,
            composing_changed,
            sync_to_ime: modified_by_config,
            ..TextEditEffects::default()
        })
    }

    /// Applies a granular platform IME [`TextEditingDelta`] atomically via [`Self::apply_ime_value`].
    pub fn apply_ime_delta(
        &mut self,
        delta: &TextEditingDelta,
    ) -> Result<TextEditEffects, TextInputError> {
        if self.config.read_only {
            return Err(TextInputError::ReadOnly);
        }
        let mut candidate = self.value.clone();
        delta.apply(&mut candidate)?;
        self.apply_ime_value(candidate)
    }

    /// Applies a high-level [`TextEditAction`] and returns resulting [`TextEditEffects`].
    pub fn apply_action(
        &mut self,
        action: TextEditAction,
    ) -> Result<TextEditEffects, TextInputError> {
        match action {
            TextEditAction::InsertText(text) | TextEditAction::Paste(text) => {
                if self.config.read_only {
                    return Err(TextInputError::ReadOnly);
                }
                let target = if !self.value.selection.is_collapsed() {
                    self.value.selection.range()
                } else if let Some(comp) = self.value.composing {
                    comp
                } else {
                    self.value.selection.range()
                };
                self.replace_range_action(target, &text)
            }
            TextEditAction::DeleteBackward => self.apply_delete(|text, pos| {
                TextRange::new(prev_char_utf16(text, pos), pos)
            }),
            TextEditAction::DeleteForward => self.apply_delete(|text, pos| {
                TextRange::new(pos, next_char_utf16(text, pos))
            }),
            TextEditAction::DeleteWordBackward => self.apply_delete(|text, pos| {
                TextRange::new(prev_word_utf16(text, pos), pos)
            }),
            TextEditAction::DeleteWordForward => self.apply_delete(|text, pos| {
                TextRange::new(pos, next_word_utf16(text, pos))
            }),
            TextEditAction::DeleteToLineStart => self.apply_delete(|text, pos| {
                TextRange::new(line_start_utf16(text, pos), pos)
            }),
            TextEditAction::DeleteToLineEnd => self.apply_delete(|text, pos| {
                TextRange::new(pos, line_end_utf16(text, pos))
            }),
            TextEditAction::MoveLeft { select } => {
                let next_sel = if select {
                    let next_ext = prev_char_utf16(&self.value.text, self.value.selection.extent);
                    TextSelection::new(self.value.selection.base, next_ext)
                } else if !self.value.selection.is_collapsed() {
                    TextSelection::collapsed(self.value.selection.start())
                } else {
                    TextSelection::collapsed(prev_char_utf16(
                        &self.value.text,
                        self.value.selection.start(),
                    ))
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveRight { select } => {
                let next_sel = if select {
                    let next_ext = next_char_utf16(&self.value.text, self.value.selection.extent);
                    TextSelection::new(self.value.selection.base, next_ext)
                } else if !self.value.selection.is_collapsed() {
                    TextSelection::collapsed(self.value.selection.end())
                } else {
                    TextSelection::collapsed(next_char_utf16(
                        &self.value.text,
                        self.value.selection.start(),
                    ))
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveWordLeft { select } => {
                let next_sel = if select {
                    let target = prev_word_utf16(&self.value.text, self.value.selection.extent);
                    TextSelection::new(self.value.selection.base, target)
                } else {
                    let anchor = self.value.selection.start();
                    TextSelection::collapsed(prev_word_utf16(&self.value.text, anchor))
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveWordRight { select } => {
                let next_sel = if select {
                    let target = next_word_utf16(&self.value.text, self.value.selection.extent);
                    TextSelection::new(self.value.selection.base, target)
                } else {
                    let anchor = self.value.selection.end();
                    TextSelection::collapsed(next_word_utf16(&self.value.text, anchor))
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveLineStart { select } => {
                let next_sel = if select {
                    let target = line_start_utf16(&self.value.text, self.value.selection.extent);
                    TextSelection::new(self.value.selection.base, target)
                } else {
                    let anchor = self.value.selection.start();
                    TextSelection::collapsed(line_start_utf16(&self.value.text, anchor))
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveLineEnd { select } => {
                let next_sel = if select {
                    let target = line_end_utf16(&self.value.text, self.value.selection.extent);
                    TextSelection::new(self.value.selection.base, target)
                } else {
                    let anchor = self.value.selection.end();
                    TextSelection::collapsed(line_end_utf16(&self.value.text, anchor))
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveDocStart { select } => {
                let next_sel = if select {
                    TextSelection::new(self.value.selection.base, 0)
                } else {
                    TextSelection::collapsed(0)
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::MoveDocEnd { select } => {
                let end = utf16_len(&self.value.text);
                let next_sel = if select {
                    TextSelection::new(self.value.selection.base, end)
                } else {
                    TextSelection::collapsed(end)
                };
                Ok(self.apply_navigation(next_sel))
            }
            TextEditAction::SelectAll => {
                let end = utf16_len(&self.value.text);
                Ok(self.apply_navigation(TextSelection::new(0, end)))
            }
            TextEditAction::CollapseSelection { to_end } => {
                let pos = if to_end {
                    self.value.selection.end()
                } else {
                    self.value.selection.start()
                };
                Ok(self.apply_navigation(TextSelection::collapsed(pos)))
            }
            TextEditAction::Copy => {
                if self.value.selection.is_collapsed() || self.config.obscure {
                    return Ok(TextEditEffects::default());
                }
                let copied = slice_utf16(&self.value.text, self.value.selection.range())?.to_string();
                Ok(TextEditEffects {
                    clipboard_write: Some(copied),
                    ..TextEditEffects::default()
                })
            }
            TextEditAction::Cut => {
                if self.config.read_only {
                    return Err(TextInputError::ReadOnly);
                }
                if self.value.selection.is_collapsed() || self.config.obscure {
                    return Ok(TextEditEffects::default());
                }
                let copied = slice_utf16(&self.value.text, self.value.selection.range())?.to_string();
                let range = self.value.selection.range();
                let mut effects = self.replace_range_action(range, "")?;
                effects.clipboard_write = Some(copied);
                Ok(effects)
            }
            TextEditAction::Undo => self.apply_history_step(true),
            TextEditAction::Redo => self.apply_history_step(false),
        }
    }

    // --- Pure Selection Operations (driven by external gesture recognizers) ---

    /// Places or extends selection to `pos` (clamped to a valid UTF-16 scalar boundary).
    ///
    /// Commits any active IME composing range when editable.
    pub fn select_position(&mut self, pos: TextPosition, extend: bool) -> TextEditEffects {
        self.selection_drag = None;
        self.handle_drag = None;

        let off = clamp_utf16_floor(&self.value.text, pos.offset);
        let clamped = TextPosition::new(off, pos.affinity);
        let next_sel = if extend {
            TextSelection::with_affinity(self.value.selection.base, clamped.offset, clamped.affinity)
        } else {
            TextSelection::collapsed_with_affinity(clamped)
        };
        self.apply_navigation(next_sel)
    }

    /// Selects a word/token range (clamped safely to UTF-16 scalar boundaries).
    ///
    /// Commits any active IME composing range when editable.
    pub fn select_word(&mut self, word_range: TextRange) -> TextEditEffects {
        self.selection_drag = None;
        self.handle_drag = None;

        let range = self.sanitize_range(word_range);
        self.apply_navigation(TextSelection::new(range.start, range.end))
    }

    /// Begins a character-granularity selection drag anchored at `anchor`.
    pub fn begin_selection_drag(&mut self, anchor: TextPosition) -> TextEditEffects {
        self.handle_drag = None;

        let off = clamp_utf16_floor(&self.value.text, anchor.offset);
        let clamped = TextPosition::new(off, anchor.affinity);
        self.selection_drag = Some(SelectionDragMode::Character { anchor: clamped });
        self.apply_navigation_keep_drags(TextSelection::collapsed_with_affinity(clamped))
    }

    /// Begins a Flutter-style double-tap-drag word-granularity selection anchored on `word_range`.
    pub fn begin_word_selection_drag(&mut self, word_range: TextRange) -> TextEditEffects {
        self.handle_drag = None;

        let anchor_word = self.sanitize_range(word_range);
        self.selection_drag = Some(SelectionDragMode::Word { anchor_word });
        self.apply_navigation_keep_drags(TextSelection::new(anchor_word.start, anchor_word.end))
    }

    /// Updates an active character- or word-granularity selection drag toward `target`.
    ///
    /// In word-selection drag mode, uses `target_word` if provided (sanitized), or falls back to
    /// [`word_range_at_utf16`] at `target.offset`.
    pub fn update_selection_drag(
        &mut self,
        target: TextPosition,
        target_word: Option<TextRange>,
    ) -> TextEditEffects {
        let Some(mode) = self.selection_drag else {
            return TextEditEffects::default();
        };

        let off = clamp_utf16_floor(&self.value.text, target.offset);
        let next_sel = match mode {
            SelectionDragMode::Character { anchor } => {
                TextSelection::with_affinity(anchor.offset, off, target.affinity)
            }
            SelectionDragMode::Word { anchor_word } => {
                let t_word = match target_word {
                    Some(r) => self.sanitize_range(r),
                    None => word_range_at_utf16(&self.value.text, off),
                };
                if t_word.start < anchor_word.start && t_word.end <= anchor_word.end {
                    TextSelection::with_affinity(anchor_word.end, t_word.start, target.affinity)
                } else if t_word.end > anchor_word.end && t_word.start >= anchor_word.start {
                    TextSelection::with_affinity(anchor_word.start, t_word.end, target.affinity)
                } else if t_word.start < anchor_word.start && t_word.end > anchor_word.end {
                    TextSelection::with_affinity(t_word.start, t_word.end, target.affinity)
                } else {
                    TextSelection::with_affinity(
                        anchor_word.start,
                        anchor_word.end,
                        target.affinity,
                    )
                }
            }
        };

        if next_sel == self.value.selection {
            return TextEditEffects::default();
        }
        self.value.selection = next_sel;
        self.revision = self.revision.saturating_add(1);
        TextEditEffects {
            selection_changed: true,
            sync_to_ime: !self.config.read_only,
            ..TextEditEffects::default()
        }
    }

    /// Ends any active character- or word-granularity selection drag.
    pub fn end_selection_drag(&mut self) -> TextEditEffects {
        self.selection_drag = None;
        TextEditEffects::default()
    }

    /// Begins dragging a selection handle (`Caret`, `Start`, or `End`), locking the opposite
    /// endpoint so spatial crossover works cleanly.
    pub fn begin_handle_drag(&mut self, handle: SelectionHandle) -> TextEditEffects {
        self.selection_drag = None;

        let composing_changed = !self.config.read_only && self.commit_composing_internal();
        self.handle_drag = Some(match handle {
            SelectionHandle::Caret => HandleDragMode::Caret,
            SelectionHandle::Start => HandleDragMode::Range {
                fixed_anchor: self.value.selection.end(),
            },
            SelectionHandle::End => HandleDragMode::Range {
                fixed_anchor: self.value.selection.start(),
            },
        });

        if composing_changed {
            self.revision = self.revision.saturating_add(1);
            TextEditEffects {
                composing_changed: true,
                sync_to_ime: !self.config.read_only,
                ..TextEditEffects::default()
            }
        } else {
            TextEditEffects::default()
        }
    }

    /// Updates the active dragged selection handle to `pos`, supporting spatial crossover when
    /// `Start` drags past `End` or vice versa.
    pub fn update_handle_drag(&mut self, pos: TextPosition) -> TextEditEffects {
        let Some(mode) = self.handle_drag else {
            return TextEditEffects::default();
        };

        let off = clamp_utf16_floor(&self.value.text, pos.offset);
        let next_sel = match mode {
            HandleDragMode::Caret => {
                TextSelection::collapsed_with_affinity(TextPosition::new(off, pos.affinity))
            }
            HandleDragMode::Range { fixed_anchor } => {
                TextSelection::with_affinity(fixed_anchor, off, pos.affinity)
            }
        };

        if next_sel == self.value.selection {
            return TextEditEffects::default();
        }
        self.value.selection = next_sel;
        self.revision = self.revision.saturating_add(1);
        TextEditEffects {
            selection_changed: true,
            sync_to_ime: !self.config.read_only,
            ..TextEditEffects::default()
        }
    }

    /// Ends the active selection handle drag and normalizes `base <= extent` cleanly.
    pub fn end_handle_drag(&mut self) -> TextEditEffects {
        if self.handle_drag.take().is_none() {
            return TextEditEffects::default();
        }
        if self.value.selection.is_reversed() {
            self.value.selection = TextSelection::with_affinity(
                self.value.selection.start(),
                self.value.selection.end(),
                self.value.selection.affinity,
            );
            self.revision = self.revision.saturating_add(1);
            TextEditEffects {
                selection_changed: true,
                sync_to_ime: !self.config.read_only,
                ..TextEditEffects::default()
            }
        } else {
            TextEditEffects::default()
        }
    }

    // --- Pure Viewport Scroll Helpers ---

    /// Adjusts `scroll_x` to keep the caret within `[scroll_x + 4, scroll_x + viewport_w - 4]`
    /// and clamps `scroll_x` into `[0, (content_w - viewport_w).max(0)]`.
    ///
    /// Returns `(changed, scroll_x)`.
    pub fn clamp_viewport_scroll(
        &mut self,
        viewport_w: f32,
        content_w: f32,
        caret_x: f32,
        caret_w: f32,
    ) -> (bool, f32) {
        if !(viewport_w.is_finite()
            && content_w.is_finite()
            && caret_x.is_finite()
            && caret_w.is_finite())
            || viewport_w <= 0.0
        {
            return (false, self.scroll_x);
        }
        let max_s = max_scroll(viewport_w, content_w);
        let margin = CARET_SCROLL_MARGIN_DP.min(viewport_w * 0.25);
        let mut next = self.scroll_x.clamp(0.0, max_s);

        let caret_left = caret_x;
        let caret_right = caret_x + caret_w.max(0.0);
        if caret_left < next + margin {
            next = caret_left - margin;
        } else if caret_right > next + viewport_w - margin {
            next = caret_right - (viewport_w - margin);
        }
        next = next.clamp(0.0, max_s);

        if (next - self.scroll_x).abs() > 1e-4 {
            self.scroll_x = next;
            self.revision = self.revision.saturating_add(1);
            (true, next)
        } else {
            (false, self.scroll_x)
        }
    }

    /// Pans horizontal viewport scroll by `delta_x` (in scroll-offset coordinates, e.g.
    /// `-pointer_delta_x`), clamped into `[0, (content_w - viewport_w).max(0)]`.
    ///
    /// Returns `(changed, scroll_x)`.
    pub fn pan_viewport_scroll(
        &mut self,
        delta_x: f32,
        viewport_w: f32,
        content_w: f32,
    ) -> (bool, f32) {
        if !(delta_x.is_finite() && viewport_w.is_finite() && content_w.is_finite())
            || viewport_w <= 0.0
        {
            return (false, self.scroll_x);
        }
        let max_s = max_scroll(viewport_w, content_w);
        let next = (self.scroll_x + delta_x).clamp(0.0, max_s);
        if (next - self.scroll_x).abs() > 1e-4 {
            self.scroll_x = next;
            self.revision = self.revision.saturating_add(1);
            (true, next)
        } else {
            (false, self.scroll_x)
        }
    }

    /// Computes horizontal edge auto-scroll velocity (logical px/sec) for a drag pointer at
    /// `local_x` within a viewport of width `viewport_w`.
    #[must_use]
    pub fn auto_scroll_velocity(local_x: f32, viewport_w: f32) -> f32 {
        if !(local_x.is_finite() && viewport_w.is_finite()) || viewport_w <= 0.0 {
            return 0.0;
        }
        let edge = AUTO_SCROLL_EDGE_DP.min(viewport_w * 0.5);
        if local_x < edge {
            let depth = (edge - local_x).max(1.0);
            -(120.0 + depth * 8.0).min(600.0)
        } else if local_x > viewport_w - edge {
            let depth = (local_x - (viewport_w - edge)).max(1.0);
            (120.0 + depth * 8.0).min(600.0)
        } else {
            0.0
        }
    }

    /// Advances horizontal auto-scroll by `velocity * dt_secs`, clamped into
    /// `[0, (content_w - viewport_w).max(0)]`.
    ///
    /// Returns `(changed, scroll_x)`.
    pub fn step_auto_scroll(
        &mut self,
        dt_secs: f32,
        velocity: f32,
        viewport_w: f32,
        content_w: f32,
    ) -> (bool, f32) {
        if !(dt_secs.is_finite()
            && velocity.is_finite()
            && viewport_w.is_finite()
            && content_w.is_finite())
            || dt_secs <= 0.0
            || viewport_w <= 0.0
            || velocity == 0.0
        {
            return (false, self.scroll_x);
        }
        let max_s = max_scroll(viewport_w, content_w);
        let next = (self.scroll_x + velocity * dt_secs).clamp(0.0, max_s);
        if (next - self.scroll_x).abs() > 1e-4 {
            self.scroll_x = next;
            self.revision = self.revision.saturating_add(1);
            (true, next)
        } else {
            (false, self.scroll_x)
        }
    }

    // --- Internal helpers ---

    fn push_bounded(stack: &mut VecDeque<UndoEntry>, entry: UndoEntry, max_steps: usize) {
        if max_steps == 0 {
            return;
        }
        if stack.len() >= max_steps {
            stack.pop_front();
        }
        stack.push_back(entry);
    }

    fn commit_composing_internal(&mut self) -> bool {
        if self.value.composing.is_none() {
            return false;
        }
        self.value.composing = None;
        if let Some(prev) = self.pre_composing_undo.take()
            && prev.text != self.value.text
        {
            Self::push_bounded(&mut self.undo_stack, prev, self.config.max_undo_steps);
            self.redo_stack.clear();
        }
        true
    }

    fn sanitize_full_text(&self, input: &str) -> String {
        let mut cleaned = if self.config.multiline {
            input.to_string()
        } else {
            input.chars().filter(|&c| c != '\r' && c != '\n').collect()
        };
        if let Some(max_len) = self.config.max_utf16_len {
            let truncated = truncate_utf16(&cleaned, max_len);
            if truncated.len() != cleaned.len() {
                cleaned.truncate(truncated.len());
            }
        }
        cleaned
    }

    fn sanitize_value(&self, mut value: TextEditingValue) -> (TextEditingValue, bool) {
        let mut modified = false;

        if !self.config.multiline && value.text.contains(['\r', '\n']) {
            modified = true;
            let orig = value.text;
            let filtered: String = orig.chars().filter(|&c| c != '\r' && c != '\n').collect();
            let base = remap_offset_strip_newlines(&orig, value.selection.base);
            let extent = remap_offset_strip_newlines(&orig, value.selection.extent);
            value.selection = TextSelection::with_affinity(base, extent, value.selection.affinity);
            value.composing = value.composing.and_then(|c| {
                let s = remap_offset_strip_newlines(&orig, c.start);
                let e = remap_offset_strip_newlines(&orig, c.end);
                (s < e).then_some(TextRange::new(s, e))
            });
            value.text = filtered;
        }

        if let Some(max_len) = self.config.max_utf16_len {
            let truncated_len = truncate_utf16(&value.text, max_len).len();
            if truncated_len != value.text.len() {
                modified = true;
                value.text.truncate(truncated_len);
                let base = clamp_utf16_floor(&value.text, value.selection.base);
                let extent = clamp_utf16_floor(&value.text, value.selection.extent);
                value.selection =
                    TextSelection::with_affinity(base, extent, value.selection.affinity);
                value.composing = value.composing.and_then(|c| {
                    let s = clamp_utf16_floor(&value.text, c.start);
                    let e = clamp_utf16_floor(&value.text, c.end).max(s);
                    (s < e).then_some(TextRange::new(s, e))
                });
            }
        }

        (value, modified)
    }

    fn sanitize_for_range(&self, replace_range: TextRange, input: &str) -> String {
        let mut cleaned = if self.config.multiline {
            input.to_string()
        } else {
            input.chars().filter(|&c| c != '\r' && c != '\n').collect()
        };
        if let Some(max_len) = self.config.max_utf16_len {
            let current_len = utf16_len(&self.value.text);
            let remaining = current_len.saturating_sub(replace_range.len());
            let budget = max_len.saturating_sub(remaining);
            let truncated_len = truncate_utf16(&cleaned, budget).len();
            if truncated_len != cleaned.len() {
                cleaned.truncate(truncated_len);
            }
        }
        cleaned
    }

    fn replace_range_action(
        &mut self,
        target: TextRange,
        input: &str,
    ) -> Result<TextEditEffects, TextInputError> {
        let byte_range = utf16_range_to_utf8(&self.value.text, target)?;
        let sanitized = self.sanitize_for_range(target, input);

        let had_composing = self.value.composing.is_some();
        let old_slice_same = &self.value.text[byte_range.clone()] == sanitized.as_str();
        let inserted_len = utf16_len(&sanitized);
        let next_sel = TextSelection::collapsed(target.start.saturating_add(inserted_len));

        if old_slice_same && !had_composing && next_sel == self.value.selection {
            return Ok(TextEditEffects::default());
        }

        let undo_snapshot = self.pre_composing_undo.take().unwrap_or_else(|| UndoEntry {
            text: self.value.text.clone(),
            selection: self.value.selection,
        });

        let prev_sel = self.value.selection;
        self.value.text.replace_range(byte_range, &sanitized);
        self.value.composing = None;
        self.value.selection = next_sel;
        self.selection_drag = None;
        self.handle_drag = None;

        let text_changed = !old_slice_same;
        if undo_snapshot.text != self.value.text {
            Self::push_bounded(
                &mut self.undo_stack,
                undo_snapshot,
                self.config.max_undo_steps,
            );
            self.redo_stack.clear();
        }

        let selection_changed = self.value.selection != prev_sel;
        let composing_changed = had_composing;
        let changed = text_changed || selection_changed || composing_changed;
        if changed {
            self.revision = self.revision.saturating_add(1);
        }

        Ok(TextEditEffects {
            text_changed,
            selection_changed,
            composing_changed,
            sync_to_ime: changed,
            ..TextEditEffects::default()
        })
    }

    fn apply_delete<F>(&mut self, range_for_collapsed: F) -> Result<TextEditEffects, TextInputError>
    where
        F: FnOnce(&str, u32) -> TextRange,
    {
        if self.config.read_only {
            return Err(TextInputError::ReadOnly);
        }
        let del_range = if !self.value.selection.is_collapsed() {
            self.value.selection.range()
        } else {
            range_for_collapsed(&self.value.text, self.value.selection.start())
        };
        if del_range.is_empty() && self.value.composing.is_none() {
            return Ok(TextEditEffects::default());
        }
        self.replace_range_action(del_range, "")
    }

    fn apply_history_step(&mut self, is_undo: bool) -> Result<TextEditEffects, TextInputError> {
        if self.config.read_only {
            return Err(TextInputError::ReadOnly);
        }
        let popped = if is_undo {
            self.undo_stack.pop_back()
        } else {
            self.redo_stack.pop_back()
        };
        let Some(target) = popped else {
            return Ok(TextEditEffects::default());
        };

        let current = UndoEntry {
            text: self.value.text.clone(),
            selection: self.value.selection,
        };
        if is_undo {
            Self::push_bounded(&mut self.redo_stack, current, self.config.max_undo_steps);
        } else {
            Self::push_bounded(&mut self.undo_stack, current, self.config.max_undo_steps);
        }

        let text_changed = target.text != self.value.text;
        let selection_changed = target.selection != self.value.selection;
        let composing_changed = self.value.composing.is_some();

        self.value.text = target.text;
        self.value.selection = target.selection;
        self.value.composing = None;
        self.pre_composing_undo = None;
        self.selection_drag = None;
        self.handle_drag = None;

        let changed = text_changed || selection_changed || composing_changed;
        if changed {
            self.revision = self.revision.saturating_add(1);
        }

        Ok(TextEditEffects {
            text_changed,
            selection_changed,
            composing_changed,
            sync_to_ime: changed,
            ..TextEditEffects::default()
        })
    }

    fn apply_navigation(&mut self, next_sel: TextSelection) -> TextEditEffects {
        self.selection_drag = None;
        self.handle_drag = None;
        self.apply_navigation_keep_drags(next_sel)
    }

    fn apply_navigation_keep_drags(&mut self, next_sel: TextSelection) -> TextEditEffects {
        let prev_sel = self.value.selection;
        let composing_changed = !self.config.read_only && self.commit_composing_internal();
        self.value.selection = next_sel;

        let selection_changed = self.value.selection != prev_sel;
        let changed = selection_changed || composing_changed;
        if changed {
            self.revision = self.revision.saturating_add(1);
        }

        TextEditEffects {
            selection_changed,
            composing_changed,
            sync_to_ime: !self.config.read_only && changed,
            ..TextEditEffects::default()
        }
    }

    fn sanitize_range(&self, range: TextRange) -> TextRange {
        let s = clamp_utf16_floor(&self.value.text, range.start.min(range.end));
        let e = clamp_utf16_ceil(&self.value.text, range.start.max(range.end));
        TextRange::new(s, e)
    }
}

fn remap_offset_strip_newlines(original: &str, offset: u32) -> u32 {
    let mut orig_u16: u32 = 0;
    let mut new_u16: u32 = 0;
    for ch in original.chars() {
        if orig_u16 >= offset {
            return new_u16;
        }
        let u16_len = ch.len_utf16() as u32;
        orig_u16 = orig_u16.saturating_add(u16_len);
        if ch != '\r' && ch != '\n' {
            new_u16 = new_u16.saturating_add(u16_len);
        }
    }
    new_u16
}

#[inline]
fn max_scroll(viewport_w: f32, content_w: f32) -> f32 {
    if !(viewport_w.is_finite() && content_w.is_finite()) {
        return 0.0;
    }
    (content_w - viewport_w).max(0.0)
}
