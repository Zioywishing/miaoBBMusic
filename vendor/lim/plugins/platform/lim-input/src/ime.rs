//! Generational IME session and synchronous UTF-16 editing mirror.
//!
//! All offsets and ranges use **UTF-16 code units** to match macOS `NSRange`, Android
//! `Editable`, Web `<textarea>` selection offsets, and JS strings. Surrogate pair
//! boundaries are strictly validated on every UTF-16 <-> UTF-8 conversion.

#![forbid(unsafe_code)]

use core::ops::Range;

use crate::types::{IDENTITY_TRANSFORM_4X4, InputError, InputRect, InputViewToken};

/// Half-open UTF-16 code unit range `[start, end)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Utf16Range {
    /// Inclusive start offset in UTF-16 code units.
    pub start: u32,
    /// Exclusive end offset in UTF-16 code units.
    pub end: u32,
}

impl Utf16Range {
    /// Creates a new [`Utf16Range`].
    #[inline]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    /// Creates a collapsed (zero-length) range at `offset`.
    #[inline]
    pub const fn collapsed(offset: u32) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    /// Returns `true` if `start == end`.
    #[inline]
    pub const fn is_collapsed(&self) -> bool {
        self.start == self.end
    }

    /// Returns `end - start`, or `0` if inverted.
    #[inline]
    pub const fn len(&self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` if `start >= end`.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` if this range is non-inverted and lies on valid scalar boundaries in `text`.
    #[inline]
    pub fn is_valid_for(&self, text: &str) -> bool {
        utf16_range_to_utf8(text, *self).is_ok()
    }
}

/// Returns the length of `text` in UTF-16 code units.
#[inline]
pub fn utf16_len(text: &str) -> u32 {
    let len: usize = text.chars().map(char::len_utf16).sum();
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// Converts a UTF-16 code unit offset into a UTF-8 byte offset within `text`.
///
/// Returns [`InputError::InvalidUtf16Range`] if `utf16_offset` exceeds [`utf16_len`] or
/// falls strictly inside a UTF-16 surrogate pair.
pub fn utf16_to_utf8(text: &str, utf16_offset: u32) -> Result<usize, InputError> {
    let mut acc: u32 = 0;
    for (byte_idx, ch) in text.char_indices() {
        if acc == utf16_offset {
            return Ok(byte_idx);
        }
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if utf16_offset < next {
            return Err(InputError::InvalidUtf16Range);
        }
        acc = next;
    }
    if acc == utf16_offset {
        Ok(text.len())
    } else {
        Err(InputError::InvalidUtf16Range)
    }
}

/// Converts a UTF-8 byte offset into a UTF-16 code unit offset within `text`.
///
/// Returns [`InputError::InvalidUtf16Range`] if `byte_offset` is out of bounds or not
/// on a UTF-8 char boundary.
pub fn utf8_to_utf16(text: &str, byte_offset: usize) -> Result<u32, InputError> {
    if byte_offset > text.len() || !text.is_char_boundary(byte_offset) {
        return Err(InputError::InvalidUtf16Range);
    }
    Ok(utf16_len(&text[..byte_offset]))
}

/// Converts a half-open [`Utf16Range`] into a UTF-8 byte range within `text`.
///
/// Rejects inverted ranges, out-of-bounds offsets, and surrogate-pair splits.
pub fn utf16_range_to_utf8(text: &str, range: Utf16Range) -> Result<Range<usize>, InputError> {
    if range.start > range.end {
        return Err(InputError::InvalidUtf16Range);
    }
    let start = utf16_to_utf8(text, range.start)?;
    let end = utf16_to_utf8(text, range.end)?;
    Ok(start..end)
}

/// Returns the UTF-8 substring slice corresponding to a [`Utf16Range`].
pub fn slice_utf16(text: &str, range: Utf16Range) -> Result<&str, InputError> {
    let bytes = utf16_range_to_utf8(text, range)?;
    Ok(&text[bytes])
}

/// Clamps a UTF-16 offset downward to the nearest valid scalar boundary in `text`.
///
/// Returns `(clamped_utf16_offset, utf8_byte_offset)`.
pub fn clamp_utf16_floor(text: &str, utf16_offset: u32) -> (u32, usize) {
    let mut acc: u32 = 0;
    for (byte_idx, ch) in text.char_indices() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if acc == utf16_offset || next > utf16_offset {
            return (acc, byte_idx);
        }
        acc = next;
    }
    (acc, text.len())
}

/// Clamps a UTF-16 offset upward to the nearest valid scalar boundary in `text`.
///
/// Returns `(clamped_utf16_offset, utf8_byte_offset)`.
pub fn clamp_utf16_ceil(text: &str, utf16_offset: u32) -> (u32, usize) {
    let mut acc: u32 = 0;
    for (byte_idx, ch) in text.char_indices() {
        if acc >= utf16_offset {
            return (acc, byte_idx);
        }
        acc = acc.saturating_add(ch.len_utf16() as u32);
    }
    (acc, text.len())
}

/// Returns the UTF-16 code-unit offset of the previous Unicode scalar boundary strictly before
/// `offset` (or `0` at the start of `text`), never splitting a surrogate pair.
pub fn prev_char_utf16(text: &str, offset: u32) -> u32 {
    if offset == 0 || text.is_empty() {
        return 0;
    }
    let total = utf16_len(text);
    let target = offset.min(total);
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if next >= target {
            return acc;
        }
        acc = next;
    }
    acc
}

/// Returns the UTF-16 code-unit offset of the next Unicode scalar boundary strictly after
/// `offset` (or [`utf16_len`] at the end of `text`), never splitting a surrogate pair.
pub fn next_char_utf16(text: &str, offset: u32) -> u32 {
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        if next > offset {
            return next;
        }
        acc = next;
    }
    acc
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavCharClass {
    Whitespace,
    Word,
    Cjk,
    Punct,
}

fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x309F
            | 0x30A0..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0x20000..=0x2FA1F
    )
}

fn classify_nav_char(ch: char) -> NavCharClass {
    if ch.is_whitespace() {
        NavCharClass::Whitespace
    } else if is_cjk_char(ch) {
        NavCharClass::Cjk
    } else if ch.is_alphanumeric() || ch == '_' {
        NavCharClass::Word
    } else {
        NavCharClass::Punct
    }
}

fn collect_utf16_spans(text: &str) -> Vec<(u32, u32, NavCharClass)> {
    let mut spans = Vec::with_capacity(text.len());
    let mut acc: u32 = 0;
    for ch in text.chars() {
        let next = acc.saturating_add(ch.len_utf16() as u32);
        spans.push((acc, next, classify_nav_char(ch)));
        acc = next;
    }
    spans
}

/// Moves backward by one word boundary from `offset` in UTF-16 code units.
///
/// Skips contiguous whitespace immediately before `offset`, then crosses the contiguous run
/// of ASCII/alphanumeric words, CJK characters, or punctuation/emoji without splitting
/// surrogate pairs.
pub fn prev_word_utf16(text: &str, offset: u32) -> u32 {
    if offset == 0 || text.is_empty() {
        return 0;
    }
    let spans = collect_utf16_spans(text);
    let clamped = clamp_utf16_floor(text, offset).0;
    let mut idx = spans.partition_point(|&(start, _, _)| start < clamped);
    if idx == 0 {
        return 0;
    }
    // Skip whitespace directly before the caret.
    while idx > 0 && spans[idx - 1].2 == NavCharClass::Whitespace {
        idx -= 1;
    }
    if idx == 0 {
        return 0;
    }
    let class = spans[idx - 1].2;
    while idx > 0 && spans[idx - 1].2 == class {
        idx -= 1;
    }
    spans[idx].0
}

/// Moves forward by one word boundary from `offset` in UTF-16 code units.
///
/// Skips contiguous whitespace immediately at `offset`, then crosses the contiguous run
/// of ASCII/alphanumeric words, CJK characters, or punctuation/emoji without splitting
/// surrogate pairs.
pub fn next_word_utf16(text: &str, offset: u32) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let spans = collect_utf16_spans(text);
    let total = spans.last().map_or(0, |&(_, end, _)| end);
    let clamped = clamp_utf16_floor(text, offset).0;
    let mut idx = spans.partition_point(|&(start, _, _)| start < clamped);
    if idx >= spans.len() {
        return total;
    }
    // Skip whitespace directly at the caret.
    while idx < spans.len() && spans[idx].2 == NavCharClass::Whitespace {
        idx += 1;
    }
    if idx >= spans.len() {
        return total;
    }
    let class = spans[idx].2;
    while idx < spans.len() && spans[idx].2 == class {
        idx += 1;
    }
    if idx >= spans.len() {
        total
    } else {
        spans[idx].0
    }
}

/// Returns the contiguous word/token [`Utf16Range`] containing `offset`, handling ASCII
/// alphanumeric words, whitespace runs, punctuation, CJK characters, and 4-byte emoji
/// surrogate pairs cleanly.
pub fn word_range_at_utf16(text: &str, offset: u32) -> Utf16Range {
    if text.is_empty() {
        return Utf16Range::collapsed(0);
    }
    let spans = collect_utf16_spans(text);
    let clamped = clamp_utf16_floor(text, offset).0;
    let idx = spans
        .iter()
        .position(|&(start, end, _)| clamped >= start && clamped < end)
        .unwrap_or(spans.len() - 1);
    let class = spans[idx].2;
    let mut start_idx = idx;
    while start_idx > 0 && spans[start_idx - 1].2 == class {
        start_idx -= 1;
    }
    let mut end_idx = idx + 1;
    while end_idx < spans.len() && spans[end_idx].2 == class {
        end_idx += 1;
    }
    Utf16Range::new(spans[start_idx].0, spans[end_idx - 1].1)
}

/// Generational identifier for an active IME session connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImeConnectionId(pub u64);

/// Soft keyboard / input content kind hint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImeKind {
    /// Standard text input.
    #[default]
    Text,
    /// Integer numeric keypad.
    Number,
    /// Decimal numeric keypad.
    Decimal,
    /// Email address keyboard.
    Email,
    /// URL keyboard.
    Url,
    /// Telephone dialpad.
    Phone,
    /// Suppress soft keyboard.
    None,
}

/// Primary submit / return key action for an IME connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ImeAction {
    /// Complete / dismiss input.
    #[default]
    Done,
    /// Execute a search.
    Search,
    /// Navigate / submit.
    Go,
    /// Send a message.
    Send,
    /// Advance focus to next field.
    Next,
    /// Move focus to previous field.
    Previous,
    /// Insert a line break.
    Newline,
    /// No special action.
    None,
}

/// Minimal native configuration applied when opening an IME session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImeConfig {
    /// Keyboard content kind hint.
    pub kind: ImeKind,
    /// Primary return/submit key action.
    pub action: ImeAction,
    /// Obscure input (passwords / secrets).
    pub obscure: bool,
    /// Allow multiline editing and newline submission.
    pub multiline: bool,
    /// Enable platform autocorrection when not obscured.
    pub autocorrect: bool,
}

impl Default for ImeConfig {
    fn default() -> Self {
        Self {
            kind: ImeKind::Text,
            action: ImeAction::Done,
            obscure: false,
            multiline: false,
            autocorrect: true,
        }
    }
}

/// Caret association direction across a soft line wrap or bidirectional text boundary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAffinity {
    /// Associates with the character/line immediately preceding the offset (e.g. end of wrapped line).
    Upstream,
    /// Associates with the character/line immediately following the offset (e.g. start of next line).
    #[default]
    Downstream,
}

/// Directional UTF-16 selection preserving `base` (anchor), `extent` (active caret), and
/// [`TextAffinity`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ImeSelection {
    /// Selection anchor offset in UTF-16 code units.
    pub base: u32,
    /// Active caret offset in UTF-16 code units.
    pub extent: u32,
    /// Caret affinity at `extent` across wrapped line or bidi boundaries.
    pub affinity: TextAffinity,
}

impl ImeSelection {
    /// Creates a new directional [`ImeSelection`] with [`TextAffinity::Downstream`].
    #[inline]
    pub const fn new(base: u32, extent: u32) -> Self {
        Self::with_affinity(base, extent, TextAffinity::Downstream)
    }

    /// Creates a new directional [`ImeSelection`] with an explicit [`TextAffinity`].
    #[inline]
    pub const fn with_affinity(base: u32, extent: u32, affinity: TextAffinity) -> Self {
        Self {
            base,
            extent,
            affinity,
        }
    }

    /// Creates a collapsed caret selection at `offset` with [`TextAffinity::Downstream`].
    #[inline]
    pub const fn collapsed(offset: u32) -> Self {
        Self::collapsed_with_affinity(offset, TextAffinity::Downstream)
    }

    /// Creates a collapsed caret selection at `offset` with an explicit [`TextAffinity`].
    #[inline]
    pub const fn collapsed_with_affinity(offset: u32, affinity: TextAffinity) -> Self {
        Self {
            base: offset,
            extent: offset,
            affinity,
        }
    }

    /// Returns the ordered half-open range `[start(), end())`.
    #[inline]
    pub const fn range(&self) -> Utf16Range {
        Utf16Range::new(self.start(), self.end())
    }

    /// Returns `min(base, extent)`.
    #[inline]
    pub const fn start(&self) -> u32 {
        if self.base <= self.extent {
            self.base
        } else {
            self.extent
        }
    }

    /// Returns `max(base, extent)`.
    #[inline]
    pub const fn end(&self) -> u32 {
        if self.base >= self.extent {
            self.base
        } else {
            self.extent
        }
    }

    /// Returns `true` if `base == extent`.
    #[inline]
    pub const fn is_collapsed(&self) -> bool {
        self.base == self.extent
    }

    /// Returns `true` if `base > extent` (backward selection).
    #[inline]
    pub const fn is_reversed(&self) -> bool {
        self.base > self.extent
    }
}

/// Authoritative editing snapshot held by the synchronous IME mirror.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeState {
    /// Full UTF-8 text content (indexed in UTF-16 by `selection` and `composing`).
    pub text: String,
    /// Active directional selection, or `None`.
    pub selection: Option<ImeSelection>,
    /// Active IME composing (marked) range, or `None`.
    pub composing: Option<Utf16Range>,
}

impl ImeState {
    /// Creates an empty state with a collapsed caret at offset `0`.
    #[inline]
    pub fn empty() -> Self {
        Self {
            text: String::new(),
            selection: Some(ImeSelection::collapsed(0)),
            composing: None,
        }
    }

    /// Creates a state containing `text` with a collapsed caret at its UTF-16 end.
    #[inline]
    pub fn from_text_end(text: impl Into<String>) -> Self {
        let text = text.into();
        let end = utf16_len(&text);
        Self {
            text,
            selection: Some(ImeSelection::collapsed(end)),
            composing: None,
        }
    }

    /// Validates that `selection` and `composing` are within UTF-16 bounds and do not split
    /// any surrogate pair.
    pub fn validate(&self) -> Result<(), InputError> {
        if let Some(sel) = self.selection {
            utf16_to_utf8(&self.text, sel.base)?;
            utf16_to_utf8(&self.text, sel.extent)?;
        }
        if let Some(comp) = self.composing {
            utf16_range_to_utf8(&self.text, comp)?;
        }
        Ok(())
    }
}

/// Flutter-aligned granular text editing delta representing a transition between two [`ImeState`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TextEditingDelta {
    /// Text was inserted at `insertion_offset` without deleting any existing text.
    Insertion {
        /// Full text snapshot before the insertion.
        old_text: String,
        /// Substring inserted at `insertion_offset`.
        text_inserted: String,
        /// Insertion point in UTF-16 code units within `old_text`.
        insertion_offset: u32,
        /// Resulting directional selection after the insertion.
        selection: ImeSelection,
        /// Resulting active composing range after the insertion, if any.
        composing: Option<Utf16Range>,
    },
    /// Text in `deleted_range` was removed without inserting replacement text.
    Deletion {
        /// Full text snapshot before the deletion.
        old_text: String,
        /// Substring removed from `deleted_range`.
        text_deleted: String,
        /// Deleted half-open UTF-16 range within `old_text`.
        deleted_range: Utf16Range,
        /// Resulting directional selection after the deletion.
        selection: ImeSelection,
        /// Resulting active composing range after the deletion, if any.
        composing: Option<Utf16Range>,
    },
    /// Text in `replaced_range` was replaced with `replacement_text`.
    Replacement {
        /// Full text snapshot before the replacement.
        old_text: String,
        /// Substring originally occupying `replaced_range`.
        text_replaced: String,
        /// Replacement substring written into `replaced_range`.
        replacement_text: String,
        /// Replaced half-open UTF-16 range within `old_text`.
        replaced_range: Utf16Range,
        /// Resulting directional selection after the replacement.
        selection: ImeSelection,
        /// Resulting active composing range after the replacement, if any.
        composing: Option<Utf16Range>,
    },
    /// Text content remained unchanged; only selection and/or composing state updated.
    NonTextUpdate {
        /// Full text snapshot (unchanged).
        old_text: String,
        /// Updated directional selection.
        selection: ImeSelection,
        /// Updated active composing range, if any.
        composing: Option<Utf16Range>,
    },
}

impl TextEditingDelta {
    /// Computes the minimal surrogate-safe [`TextEditingDelta`] transforming `prev` into `next`.
    ///
    /// Common prefix and suffix matching operates strictly on Unicode scalar (`char`) boundaries so
    /// 4-byte supplementary characters (such as emoji sharing a UTF-16 high or low surrogate) are
    /// never split.
    pub fn diff(prev: &ImeState, next: &ImeState) -> Self {
        let selection = next
            .selection
            .unwrap_or_else(|| ImeSelection::collapsed(utf16_len(&next.text)));
        let composing = next.composing;

        if prev.text == next.text {
            return Self::NonTextUpdate {
                old_text: prev.text.clone(),
                selection,
                composing,
            };
        }

        let old = prev.text.as_str();
        let new = next.text.as_str();

        // Common prefix on Unicode scalar boundaries (never splits UTF-16 surrogate pairs).
        let mut prefix_bytes: usize = 0;
        let mut prefix_utf16: u32 = 0;
        for (co, cn) in old.chars().zip(new.chars()) {
            if co != cn {
                break;
            }
            prefix_bytes += co.len_utf8();
            prefix_utf16 = prefix_utf16.saturating_add(co.len_utf16() as u32);
        }

        let rem_old = &old[prefix_bytes..];
        let rem_new = &new[prefix_bytes..];

        // Common suffix on the remaining tails, also strictly on Unicode scalar boundaries.
        let mut suffix_bytes: usize = 0;
        for (co, cn) in rem_old.chars().rev().zip(rem_new.chars().rev()) {
            if co != cn {
                break;
            }
            suffix_bytes += co.len_utf8();
        }

        let old_mid = &rem_old[..rem_old.len() - suffix_bytes];
        let new_mid = &rem_new[..rem_new.len() - suffix_bytes];

        if old_mid.is_empty() {
            Self::Insertion {
                old_text: prev.text.clone(),
                text_inserted: new_mid.to_owned(),
                insertion_offset: prefix_utf16,
                selection,
                composing,
            }
        } else if new_mid.is_empty() {
            let deleted_end = prefix_utf16.saturating_add(utf16_len(old_mid));
            Self::Deletion {
                old_text: prev.text.clone(),
                text_deleted: old_mid.to_owned(),
                deleted_range: Utf16Range::new(prefix_utf16, deleted_end),
                selection,
                composing,
            }
        } else {
            let replaced_end = prefix_utf16.saturating_add(utf16_len(old_mid));
            Self::Replacement {
                old_text: prev.text.clone(),
                text_replaced: old_mid.to_owned(),
                replacement_text: new_mid.to_owned(),
                replaced_range: Utf16Range::new(prefix_utf16, replaced_end),
                selection,
                composing,
            }
        }
    }

    /// Applies this delta atomically to `state`.
    ///
    /// Returns [`InputError::OutOfSync`] if `state.text` does not match `old_text` (or if the
    /// slice to delete/replace does not match `text_deleted`/`text_replaced`), and
    /// [`InputError::InvalidUtf16Range`] if any UTF-16 offset/range is out of bounds, inverted, or
    /// splits a surrogate pair. On error, `state` is left completely unmodified.
    pub fn apply(&self, state: &mut ImeState) -> Result<(), InputError> {
        let (next_text, selection, composing) = match self {
            Self::NonTextUpdate {
                old_text,
                selection,
                composing,
            } => {
                if state.text != *old_text {
                    return Err(InputError::OutOfSync);
                }
                utf16_to_utf8(&state.text, selection.base)?;
                utf16_to_utf8(&state.text, selection.extent)?;
                let normalized_composing = normalize_composing(&state.text, *composing)?;
                state.selection = Some(*selection);
                state.composing = normalized_composing;
                return Ok(());
            }
            Self::Insertion {
                old_text,
                text_inserted,
                insertion_offset,
                selection,
                composing,
            } => {
                if state.text != *old_text {
                    return Err(InputError::OutOfSync);
                }
                let byte_idx = utf16_to_utf8(&state.text, *insertion_offset)?;
                let mut next = String::with_capacity(state.text.len() + text_inserted.len());
                next.push_str(&state.text[..byte_idx]);
                next.push_str(text_inserted);
                next.push_str(&state.text[byte_idx..]);
                (next, *selection, *composing)
            }
            Self::Deletion {
                old_text,
                text_deleted,
                deleted_range,
                selection,
                composing,
            } => {
                if state.text != *old_text {
                    return Err(InputError::OutOfSync);
                }
                let byte_range = utf16_range_to_utf8(&state.text, *deleted_range)?;
                if &state.text[byte_range.clone()] != text_deleted {
                    return Err(InputError::OutOfSync);
                }
                let mut next = String::with_capacity(state.text.len() - byte_range.len());
                next.push_str(&state.text[..byte_range.start]);
                next.push_str(&state.text[byte_range.end..]);
                (next, *selection, *composing)
            }
            Self::Replacement {
                old_text,
                text_replaced,
                replacement_text,
                replaced_range,
                selection,
                composing,
            } => {
                if state.text != *old_text {
                    return Err(InputError::OutOfSync);
                }
                let byte_range = utf16_range_to_utf8(&state.text, *replaced_range)?;
                if &state.text[byte_range.clone()] != text_replaced {
                    return Err(InputError::OutOfSync);
                }
                let mut next = String::with_capacity(
                    state.text.len() - byte_range.len() + replacement_text.len(),
                );
                next.push_str(&state.text[..byte_range.start]);
                next.push_str(replacement_text);
                next.push_str(&state.text[byte_range.end..]);
                (next, *selection, *composing)
            }
        };

        let normalized_composing = normalize_composing(&next_text, composing)?;
        let candidate = ImeState {
            text: next_text,
            selection: Some(selection),
            composing: normalized_composing,
        };
        candidate.validate()?;
        *state = candidate;
        Ok(())
    }

    /// Returns the resulting [`ImeSelection`] carried by this delta.
    #[inline]
    pub const fn selection(&self) -> ImeSelection {
        match self {
            Self::Insertion { selection, .. }
            | Self::Deletion { selection, .. }
            | Self::Replacement { selection, .. }
            | Self::NonTextUpdate { selection, .. } => *selection,
        }
    }

    /// Returns the resulting active composing [`Utf16Range`] carried by this delta, if any.
    #[inline]
    pub const fn composing(&self) -> Option<Utf16Range> {
        match self {
            Self::Insertion { composing, .. }
            | Self::Deletion { composing, .. }
            | Self::Replacement { composing, .. }
            | Self::NonTextUpdate { composing, .. } => *composing,
        }
    }
}

/// Caret and composing geometry reported to the platform for IME candidate window placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImeGeometry {
    /// Caret rectangle in editable-local logical coordinates.
    pub caret_rect: InputRect,
    /// Optional active composing text rectangle in editable-local logical coordinates.
    pub composing_rect: Option<InputRect>,
    /// Column-major 4x4 transform from editable-local space into view-local logical space.
    pub transform_4x4: [f32; 16],
}

impl Default for ImeGeometry {
    fn default() -> Self {
        Self::new(InputRect::default())
    }
}

impl ImeGeometry {
    /// Creates an [`ImeGeometry`] with `caret_rect` and an identity transform.
    #[inline]
    pub const fn new(caret_rect: InputRect) -> Self {
        Self::with_transform(caret_rect, None, IDENTITY_TRANSFORM_4X4)
    }

    /// Creates an [`ImeGeometry`] with explicit `caret_rect`, optional `composing_rect`, and a
    /// column-major 4x4 transform from editable-local space into view-local logical space.
    #[inline]
    pub const fn with_transform(
        caret_rect: InputRect,
        composing_rect: Option<InputRect>,
        transform_4x4: [f32; 16],
    ) -> Self {
        Self {
            caret_rect,
            composing_rect,
            transform_4x4,
        }
    }

    /// Returns the candidate anchor rectangle (`composing_rect` if present, otherwise `caret_rect`)
    /// transformed into view-local logical coordinates.
    pub fn candidate_anchor_in_view(&self) -> Result<Option<InputRect>, InputError> {
        if !self.caret_rect.is_valid() {
            return Err(InputError::InvalidGeometry);
        }
        if let Some(comp) = self.composing_rect
            && !comp.is_valid()
        {
            return Err(InputError::InvalidGeometry);
        }
        let anchor = self.composing_rect.unwrap_or(self.caret_rect);
        anchor.transform_4x4(&self.transform_4x4).map(Some)
    }
}

/// High-level editing command emitted by platform keybinding / responder selectors.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EditCommand {
    /// Primary submit / return action.
    Action(ImeAction),
    /// Insert horizontal tab (`insertTab:`).
    InsertTab,
    /// Backtab / reverse focus (`insertBacktab:`).
    InsertBacktab,
    /// Delete character backward (`deleteBackward:`).
    DeleteBackward,
    /// Delete character forward (`deleteForward:`).
    DeleteForward,
    /// Delete word backward (`deleteWordBackward:`).
    DeleteWordBackward,
    /// Delete word forward (`deleteWordForward:`).
    DeleteWordForward,
    /// Delete from caret to line start (`deleteToBeginningOfLine:`).
    DeleteToLineStart,
    /// Delete from caret to line end (`deleteToEndOfLine:`).
    DeleteToLineEnd,
    /// Move caret left (`moveLeft:`).
    MoveLeft,
    /// Move caret right (`moveRight:`).
    MoveRight,
    /// Move caret up (`moveUp:`).
    MoveUp,
    /// Move caret down (`moveDown:`).
    MoveDown,
    /// Move caret one word left (`moveWordLeft:` / `moveWordBackward:`).
    MoveWordLeft,
    /// Move caret one word right (`moveWordRight:` / `moveWordForward:`).
    MoveWordRight,
    /// Extend selection left (`moveLeftAndModifySelection:`).
    MoveLeftSelect,
    /// Extend selection right (`moveRightAndModifySelection:`).
    MoveRightSelect,
    /// Extend selection one word left (`moveWordLeftAndModifySelection:`).
    MoveWordLeftSelect,
    /// Extend selection one word right (`moveWordRightAndModifySelection:`).
    MoveWordRightSelect,
    /// Move caret to line start (`moveToBeginningOfLine:`).
    MoveLineStart,
    /// Move caret to line end (`moveToEndOfLine:`).
    MoveLineEnd,
    /// Extend selection to line start (`moveToBeginningOfLineAndModifySelection:`).
    MoveLineStartSelect,
    /// Extend selection to line end (`moveToEndOfLineAndModifySelection:`).
    MoveLineEndSelect,
    /// Move caret to document start (`moveToBeginningOfDocument:`).
    MoveDocStart,
    /// Move caret to document end (`moveToEndOfDocument:`).
    MoveDocEnd,
    /// Extend selection to document start (`moveToBeginningOfDocumentAndModifySelection:`).
    MoveDocStartSelect,
    /// Extend selection to document end (`moveToEndOfDocumentAndModifySelection:`).
    MoveDocEndSelect,
    /// Select entire document (`selectAll:`).
    SelectAll,
    /// Copy selection to clipboard (`copy:`).
    Copy,
    /// Cut selection to clipboard (`cut:`).
    Cut,
    /// Paste from clipboard (`paste:`).
    Paste,
    /// Cancel current operation (`cancelOperation:`).
    Cancel,
    /// Unmapped platform selector / command name.
    Other(String),
}

/// Reason an IME connection was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImeCloseReason {
    /// Closed explicitly by the application.
    AppClosed,
    /// Host view or window lost focus.
    FocusLost,
    /// User or OS dismissed the input session / keyboard.
    PlatformDismissed,
    /// Owning host view was destroyed.
    ViewDestroyed,
    /// Replaced by a newer `open()` connection.
    Superseded,
}

/// Events emitted by an [`ImeSession`] toward the application/editor owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeEvent {
    /// Editing state changed (text, selection, or composing range).
    StateChanged {
        /// Originating connection ID.
        connection: ImeConnectionId,
        /// Updated authoritative state snapshot.
        state: ImeState,
    },
    /// User triggered the primary IME action (Return / Done / Search / Send).
    Action {
        /// Originating connection ID.
        connection: ImeConnectionId,
        /// Triggered action.
        action: ImeAction,
    },
    /// Platform emitted an editing command selector.
    Command {
        /// Originating connection ID.
        connection: ImeConnectionId,
        /// Editing command.
        command: EditCommand,
    },
    /// Connection was closed.
    Closed {
        /// Closed connection ID.
        connection: ImeConnectionId,
        /// Reason for closure.
        reason: ImeCloseReason,
    },
}

#[derive(Clone, Debug)]
struct ActiveIme {
    id: ImeConnectionId,
    config: ImeConfig,
    state: ImeState,
    geometry: Option<ImeGeometry>,
}

/// Single-active-connection generational IME session with a synchronous UTF-16 editing mirror.
///
/// Serves as the platform-side single source of truth for synchronous queries
/// (`NSTextInputClient`, Android `InputConnection`, Web `<textarea>` reconciliation) while
/// rejecting stale connection IDs and invalid UTF-16 surrogate splits.
#[derive(Clone, Debug)]
pub struct ImeSession {
    view: InputViewToken,
    next_id: u64,
    active: Option<ActiveIme>,
}

impl ImeSession {
    /// Creates a new closed [`ImeSession`] bound to `view`.
    #[inline]
    pub const fn new(view: InputViewToken) -> Self {
        Self {
            view,
            next_id: 1,
            active: None,
        }
    }

    /// Returns the view token associated with this session.
    #[inline]
    pub const fn view(&self) -> InputViewToken {
        self.view
    }

    /// Opens a new generational IME connection, superseding any existing connection.
    ///
    /// Validates `initial` before mutating session state.
    pub fn open(
        &mut self,
        config: ImeConfig,
        initial: ImeState,
    ) -> Result<ImeConnectionId, InputError> {
        initial.validate()?;
        let id = ImeConnectionId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.active = Some(ActiveIme {
            id,
            config,
            state: initial,
            geometry: None,
        });
        Ok(id)
    }

    /// Closes the active connection if one is open, returning [`ImeEvent::Closed`].
    pub fn close(&mut self, reason: ImeCloseReason) -> Option<ImeEvent> {
        let prev = self.active.take()?;
        Some(ImeEvent::Closed {
            connection: prev.id,
            reason,
        })
    }

    /// Returns the currently active connection ID, if open.
    #[inline]
    pub fn active_connection(&self) -> Option<ImeConnectionId> {
        self.active.as_ref().map(|a| a.id)
    }

    /// Returns `true` if a connection is currently open.
    #[inline]
    pub fn is_open(&self) -> bool {
        self.active.is_some()
    }

    /// Returns the active [`ImeConfig`], if open.
    #[inline]
    pub fn config(&self) -> Option<&ImeConfig> {
        self.active.as_ref().map(|a| &a.config)
    }

    /// Returns the active [`ImeState`], if open.
    #[inline]
    pub fn state(&self) -> Option<&ImeState> {
        self.active.as_ref().map(|a| &a.state)
    }

    /// Returns the latest [`ImeGeometry`], if set on the active connection.
    #[inline]
    pub fn geometry(&self) -> Option<&ImeGeometry> {
        self.active.as_ref().and_then(|a| a.geometry.as_ref())
    }

    /// Updates the mirrored editing state from the application/host.
    ///
    /// Rejects closed/stale connections and invalid UTF-16 ranges atomically.
    pub fn set_state(&mut self, conn: ImeConnectionId, state: ImeState) -> Result<(), InputError> {
        let active = self.active_mut_checked(conn)?;
        state.validate()?;
        active.state = state;
        Ok(())
    }

    /// Updates the editable geometry for candidate window positioning.
    ///
    /// Rejects closed/stale connections and invalid or singular geometry atomically.
    pub fn set_geometry(
        &mut self,
        conn: ImeConnectionId,
        geom: ImeGeometry,
    ) -> Result<(), InputError> {
        let active = self.active_mut_checked(conn)?;
        geom.candidate_anchor_in_view()?;
        active.geometry = Some(geom);
        Ok(())
    }

    /// Synchronously inserts committed text, following AppKit `insertText:replacementRange:` rules:
    /// replaces `replacement` if provided, else active `composing`, else active `selection`, else
    /// appends at the end; clears `composing` and places a collapsed caret after the inserted text.
    pub fn apply_insert_text(
        &mut self,
        text: &str,
        replacement: Option<Utf16Range>,
    ) -> Result<ImeEvent, InputError> {
        let active = self.active.as_mut().ok_or(InputError::NoActiveConnection)?;
        let range = resolve_replacement_range(&active.state, replacement);
        let byte_range = utf16_range_to_utf8(&active.state.text, range)?;
        let inserted_len = utf16_len(text);
        let new_caret = range
            .start
            .checked_add(inserted_len)
            .ok_or(InputError::InvalidUtf16Range)?;

        active.state.text.replace_range(byte_range, text);
        active.state.selection = Some(ImeSelection::collapsed(new_caret));
        active.state.composing = None;

        Ok(ImeEvent::StateChanged {
            connection: active.id,
            state: active.state.clone(),
        })
    }

    /// Synchronously sets marked (composing) text, following AppKit
    /// `setMarkedText:selectedRange:replacementRange:` rules:
    /// - `relative_selection` is relative to the start of `text`.
    /// - `replacement` falls back to active `composing`, then active `selection`, then end of text.
    /// - An empty `text` clears `composing` to `None`.
    pub fn apply_marked_text(
        &mut self,
        text: &str,
        relative_selection: Utf16Range,
        replacement: Option<Utf16Range>,
    ) -> Result<ImeEvent, InputError> {
        let active = self.active.as_mut().ok_or(InputError::NoActiveConnection)?;
        let marked_len = utf16_len(text);
        if relative_selection.start > relative_selection.end || relative_selection.end > marked_len {
            return Err(InputError::InvalidUtf16Range);
        }
        utf16_range_to_utf8(text, relative_selection)?;

        let range = resolve_replacement_range(&active.state, replacement);
        let byte_range = utf16_range_to_utf8(&active.state.text, range)?;

        let comp_end = range
            .start
            .checked_add(marked_len)
            .ok_or(InputError::InvalidUtf16Range)?;
        let sel_start = range
            .start
            .checked_add(relative_selection.start)
            .ok_or(InputError::InvalidUtf16Range)?;
        let sel_end = range
            .start
            .checked_add(relative_selection.end)
            .ok_or(InputError::InvalidUtf16Range)?;

        active.state.text.replace_range(byte_range, text);
        active.state.composing = if marked_len == 0 {
            None
        } else {
            Some(Utf16Range::new(range.start, comp_end))
        };
        active.state.selection = Some(ImeSelection::new(sel_start, sel_end));

        Ok(ImeEvent::StateChanged {
            connection: active.id,
            state: active.state.clone(),
        })
    }

    /// Clears the active composing marker while keeping the text in place.
    ///
    /// Returns `None` if no connection is active or there is no active composing range.
    pub fn unmark_text(&mut self) -> Option<ImeEvent> {
        let active = self.active.as_mut()?;
        active.state.composing.take()?;
        Some(ImeEvent::StateChanged {
            connection: active.id,
            state: active.state.clone(),
        })
    }

    /// Authoritatively reconciles a full platform snapshot for a specific [`ImeConnectionId`],
    /// rejecting closed or stale connections and returning both the [`ImeEvent::StateChanged`]
    /// and its surrogate-safe [`TextEditingDelta`].
    ///
    /// Validates UTF-16 selection and composing ranges, collapses empty composing ranges to `None`,
    /// and returns `Ok(None)` for no-op updates to suppress echo loops.
    pub fn reconcile_snapshot_for_connection(
        &mut self,
        conn: ImeConnectionId,
        text: String,
        sel_base: u32,
        sel_extent: u32,
        composing: Option<Utf16Range>,
    ) -> Result<Option<(ImeEvent, TextEditingDelta)>, InputError> {
        let active = self.active_mut_checked(conn)?;
        let normalized_composing = normalize_composing(&text, composing)?;
        let next = ImeState {
            text,
            selection: Some(ImeSelection::new(sel_base, sel_extent)),
            composing: normalized_composing,
        };
        next.validate()?;
        if active.state == next {
            return Ok(None);
        }
        let delta = TextEditingDelta::diff(&active.state, &next);
        active.state = next;
        Ok(Some((
            ImeEvent::StateChanged {
                connection: conn,
                state: active.state.clone(),
            },
            delta,
        )))
    }

    /// Applies a validated [`TextEditingDelta`] to the active connection's mirrored [`ImeState`],
    /// returning [`ImeEvent::StateChanged`].
    ///
    /// Rejects closed/stale connections, mismatched `old_text` ([`InputError::OutOfSync`]), and
    /// invalid UTF-16 ranges atomically without mutating session state.
    pub fn apply_delta(
        &mut self,
        conn: ImeConnectionId,
        delta: &TextEditingDelta,
    ) -> Result<ImeEvent, InputError> {
        let active = self.active_mut_checked(conn)?;
        delta.apply(&mut active.state)?;
        Ok(ImeEvent::StateChanged {
            connection: conn,
            state: active.state.clone(),
        })
    }

    /// Authoritatively reconciles a full platform snapshot (Android `Editable` / Web `<textarea>`).
    ///
    /// Validates UTF-16 selection and composing ranges, collapses empty composing ranges to `None`,
    /// and returns `Ok(None)` for no-op updates to suppress echo loops.
    pub fn reconcile_snapshot(
        &mut self,
        text: String,
        sel_base: u32,
        sel_extent: u32,
        composing: Option<Utf16Range>,
    ) -> Result<Option<ImeEvent>, InputError> {
        let conn = self
            .active_connection()
            .ok_or(InputError::NoActiveConnection)?;
        self.reconcile_snapshot_for_connection(conn, text, sel_base, sel_extent, composing)
            .map(|opt| opt.map(|(ev, _delta)| ev))
    }

    /// Emits an [`ImeEvent::Action`] for the active connection.
    pub fn emit_action(&self, action: ImeAction) -> Result<ImeEvent, InputError> {
        let active = self.active.as_ref().ok_or(InputError::NoActiveConnection)?;
        Ok(ImeEvent::Action {
            connection: active.id,
            action,
        })
    }

    /// Emits an [`ImeEvent::Command`] for the active connection.
    pub fn emit_command(&self, command: EditCommand) -> Result<ImeEvent, InputError> {
        let active = self.active.as_ref().ok_or(InputError::NoActiveConnection)?;
        Ok(ImeEvent::Command {
            connection: active.id,
            command,
        })
    }

    /// Synchronous query: returns `true` if there is a non-empty active composing range.
    #[inline]
    pub fn has_marked_text(&self) -> bool {
        self.marked_range().is_some_and(|r| !r.is_empty())
    }

    /// Synchronous query: active composing (marked) UTF-16 range, or `None`.
    #[inline]
    pub fn marked_range(&self) -> Option<Utf16Range> {
        self.state()?.composing
    }

    /// Synchronous query: ordered active selection UTF-16 range, or `None`.
    #[inline]
    pub fn selected_range(&self) -> Option<Utf16Range> {
        self.state()?.selection.map(|s| s.range())
    }

    /// Synchronous query: clamps a proposed UTF-16 range to valid document and surrogate-pair
    /// boundaries, returning `(slice, actual_range)`.
    pub fn clamped_substring_utf16(&self, range: Utf16Range) -> Option<(&str, Utf16Range)> {
        let text = &self.state()?.text;
        let total = utf16_len(text);
        if range.start > total {
            return None;
        }
        let raw_end = range.end.min(total);
        if raw_end < range.start {
            return None;
        }
        let (actual_start, start_byte) = clamp_utf16_floor(text, range.start);
        let (actual_end, end_byte) = clamp_utf16_ceil(text, raw_end);
        let actual_end = actual_end.max(actual_start);
        let end_byte = end_byte.max(start_byte);
        Some((
            &text[start_byte..end_byte],
            Utf16Range::new(actual_start, actual_end),
        ))
    }

    fn active_mut_checked(&mut self, conn: ImeConnectionId) -> Result<&mut ActiveIme, InputError> {
        let active = self.active.as_mut().ok_or(InputError::NoActiveConnection)?;
        if active.id != conn {
            return Err(InputError::StaleConnection);
        }
        Ok(active)
    }
}

fn normalize_composing(
    text: &str,
    composing: Option<Utf16Range>,
) -> Result<Option<Utf16Range>, InputError> {
    match composing {
        Some(r) => {
            utf16_range_to_utf8(text, r)?;
            if r.is_collapsed() {
                Ok(None)
            } else {
                Ok(Some(r))
            }
        }
        None => Ok(None),
    }
}

fn resolve_replacement_range(state: &ImeState, explicit: Option<Utf16Range>) -> Utf16Range {
    if let Some(r) = explicit {
        return r;
    }
    if let Some(comp) = state.composing {
        return comp;
    }
    if let Some(sel) = state.selection {
        return sel.range();
    }
    Utf16Range::collapsed(utf16_len(&state.text))
}
