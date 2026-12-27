//! UTF-16 code-unit range/selection types and surrogate-safe indexing & word helpers.

use std::ops::Range;

use crate::TextInputError;

/// A half-open UTF-16 code-unit range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct TextRange {
    /// Inclusive start offset in UTF-16 code units.
    pub start: u32,
    /// Exclusive end offset in UTF-16 code units.
    pub end: u32,
}

impl TextRange {
    /// Creates a new UTF-16 range `[start, end)`.
    #[inline]
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    /// Creates a zero-length (collapsed) range at `offset`.
    #[inline]
    #[must_use]
    pub const fn collapsed(offset: u32) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    /// Returns the UTF-16 code-unit length (`end - start`, saturating at `0`).
    #[inline]
    #[must_use]
    pub const fn len(&self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` if `start >= end`.
    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` if `start == end`.
    #[inline]
    #[must_use]
    pub const fn is_collapsed(&self) -> bool {
        self.start == self.end
    }
}

/// Disambiguates cursor placement at visually ambiguous offsets (such as soft line wraps or
/// bidirectional run boundaries).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextAffinity {
    /// Affinity for the character immediately preceding the offset (e.g., end of wrapped line).
    Upstream,
    /// Affinity for the character immediately following the offset (e.g., start of next line).
    #[default]
    Downstream,
}

/// A UTF-16 code-unit offset paired with a [`TextAffinity`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TextPosition {
    /// Offset in UTF-16 code units.
    pub offset: u32,
    /// Directional affinity at `offset`.
    pub affinity: TextAffinity,
}

impl TextPosition {
    /// Creates a new [`TextPosition`] with the given UTF-16 `offset` and `affinity`.
    #[inline]
    #[must_use]
    pub const fn new(offset: u32, affinity: TextAffinity) -> Self {
        Self { offset, affinity }
    }

    /// Creates a [`TextPosition`] with [`TextAffinity::Downstream`] at `offset`.
    #[inline]
    #[must_use]
    pub const fn downstream(offset: u32) -> Self {
        Self {
            offset,
            affinity: TextAffinity::Downstream,
        }
    }

    /// Creates a [`TextPosition`] with [`TextAffinity::Upstream`] at `offset`.
    #[inline]
    #[must_use]
    pub const fn upstream(offset: u32) -> Self {
        Self {
            offset,
            affinity: TextAffinity::Upstream,
        }
    }
}

/// Directional UTF-16 selection defined by an anchor (`base`), active caret (`extent`), and
/// caret [`TextAffinity`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct TextSelection {
    /// Selection anchor offset in UTF-16 code units.
    pub base: u32,
    /// Active selection endpoint (caret) offset in UTF-16 code units.
    pub extent: u32,
    /// Directional affinity of the `extent` (caret) position.
    pub affinity: TextAffinity,
}

impl TextSelection {
    /// Creates a new directional selection from `base` to `extent` with
    /// [`TextAffinity::Downstream`].
    #[inline]
    #[must_use]
    pub const fn new(base: u32, extent: u32) -> Self {
        Self {
            base,
            extent,
            affinity: TextAffinity::Downstream,
        }
    }

    /// Creates a collapsed caret selection at `offset` with [`TextAffinity::Downstream`].
    #[inline]
    #[must_use]
    pub const fn collapsed(offset: u32) -> Self {
        Self {
            base: offset,
            extent: offset,
            affinity: TextAffinity::Downstream,
        }
    }

    /// Creates a new directional selection from `base` to `extent` with explicit `affinity`.
    #[inline]
    #[must_use]
    pub const fn with_affinity(base: u32, extent: u32, affinity: TextAffinity) -> Self {
        Self {
            base,
            extent,
            affinity,
        }
    }

    /// Creates a collapsed caret selection at `pos`, preserving `pos.affinity`.
    #[inline]
    #[must_use]
    pub const fn collapsed_with_affinity(pos: TextPosition) -> Self {
        Self {
            base: pos.offset,
            extent: pos.offset,
            affinity: pos.affinity,
        }
    }

    /// Returns the active caret (`extent`) as a [`TextPosition`].
    #[inline]
    #[must_use]
    pub const fn extent_position(&self) -> TextPosition {
        TextPosition {
            offset: self.extent,
            affinity: self.affinity,
        }
    }

    /// Returns the smaller endpoint (`min(base, extent)`).
    #[inline]
    #[must_use]
    pub const fn start(&self) -> u32 {
        if self.base <= self.extent {
            self.base
        } else {
            self.extent
        }
    }

    /// Returns the larger endpoint (`max(base, extent)`).
    #[inline]
    #[must_use]
    pub const fn end(&self) -> u32 {
        if self.base <= self.extent {
            self.extent
        } else {
            self.base
        }
    }

    /// Returns the normalized non-directional [`TextRange`] `[start(), end())`.
    #[inline]
    #[must_use]
    pub const fn range(&self) -> TextRange {
        TextRange {
            start: self.start(),
            end: self.end(),
        }
    }

    /// Returns `true` when `base == extent` (a collapsed caret).
    #[inline]
    #[must_use]
    pub const fn is_collapsed(&self) -> bool {
        self.base == self.extent
    }

    /// Returns `true` when `extent < base`.
    #[inline]
    #[must_use]
    pub const fn is_reversed(&self) -> bool {
        self.extent < self.base
    }
}

/// Returns the length of `text` in UTF-16 code units.
#[inline]
#[must_use]
pub fn utf16_len(text: &str) -> u32 {
    let mut len: u32 = 0;
    for ch in text.chars() {
        len = len.saturating_add(ch.len_utf16() as u32);
    }
    len
}

/// Converts a UTF-16 code-unit offset to a UTF-8 byte index in `text`.
///
/// Returns [`TextInputError::InvalidUtf16Offset`] if `offset` is out of bounds or falls
/// strictly inside a UTF-16 surrogate pair.
pub fn utf16_to_utf8(text: &str, offset: u32) -> Result<usize, TextInputError> {
    let mut u16_pos: u32 = 0;
    for (byte_idx, ch) in text.char_indices() {
        if u16_pos == offset {
            return Ok(byte_idx);
        }
        let next_u16 = u16_pos.saturating_add(ch.len_utf16() as u32);
        if offset < next_u16 {
            return Err(TextInputError::InvalidUtf16Offset);
        }
        u16_pos = next_u16;
    }
    if u16_pos == offset {
        Ok(text.len())
    } else {
        Err(TextInputError::InvalidUtf16Offset)
    }
}

/// Converts a UTF-8 byte offset to a UTF-16 code-unit offset in `text`.
///
/// Returns [`TextInputError::InvalidUtf16Offset`] if `byte_offset` is out of bounds or not
/// on a UTF-8 scalar boundary.
pub fn utf8_to_utf16(text: &str, byte_offset: usize) -> Result<u32, TextInputError> {
    if byte_offset > text.len() || !text.is_char_boundary(byte_offset) {
        return Err(TextInputError::InvalidUtf16Offset);
    }
    Ok(utf16_len(&text[..byte_offset]))
}

/// Converts a UTF-16 [`TextRange`] to a UTF-8 byte `Range<usize>`.
///
/// Returns [`TextInputError::InvalidUtf16Range`] if `range.start > range.end`, out of bounds,
/// or either endpoint splits a surrogate pair.
pub fn utf16_range_to_utf8(
    text: &str,
    range: TextRange,
) -> Result<Range<usize>, TextInputError> {
    if range.start > range.end {
        return Err(TextInputError::InvalidUtf16Range);
    }
    let start = utf16_to_utf8(text, range.start).map_err(|_| TextInputError::InvalidUtf16Range)?;
    let end = utf16_to_utf8(text, range.end).map_err(|_| TextInputError::InvalidUtf16Range)?;
    Ok(start..end)
}

/// Slices `text` by a validated UTF-16 [`TextRange`].
pub fn slice_utf16(text: &str, range: TextRange) -> Result<&str, TextInputError> {
    let byte_range = utf16_range_to_utf8(text, range)?;
    Ok(&text[byte_range])
}

/// Clamps `offset` into `[0, utf16_len(text)]`, flooring to the start of the scalar if it lands
/// inside a surrogate pair.
#[must_use]
pub fn clamp_utf16_floor(text: &str, offset: u32) -> u32 {
    let mut u16_pos: u32 = 0;
    for ch in text.chars() {
        let next_u16 = u16_pos.saturating_add(ch.len_utf16() as u32);
        if offset < next_u16 {
            return u16_pos;
        }
        u16_pos = next_u16;
    }
    u16_pos
}

/// Clamps `offset` into `[0, utf16_len(text)]`, ceiling to the end of the scalar if it lands
/// inside a surrogate pair.
#[must_use]
pub fn clamp_utf16_ceil(text: &str, offset: u32) -> u32 {
    let mut u16_pos: u32 = 0;
    for ch in text.chars() {
        if u16_pos == offset {
            return u16_pos;
        }
        let next_u16 = u16_pos.saturating_add(ch.len_utf16() as u32);
        if offset < next_u16 {
            return next_u16;
        }
        u16_pos = next_u16;
    }
    u16_pos
}

/// Moves backward by one Unicode scalar from `offset` in UTF-16 code units without splitting
/// surrogate pairs.
#[must_use]
pub fn prev_char_utf16(text: &str, offset: u32) -> u32 {
    let total = utf16_len(text);
    let target = offset.min(total);
    if target == 0 {
        return 0;
    }
    let mut last_boundary: u32 = 0;
    let mut u16_pos: u32 = 0;
    for ch in text.chars() {
        let next_u16 = u16_pos.saturating_add(ch.len_utf16() as u32);
        if next_u16 >= target {
            return u16_pos;
        }
        last_boundary = next_u16;
        u16_pos = next_u16;
    }
    last_boundary
}

/// Moves forward by one Unicode scalar from `offset` in UTF-16 code units without splitting
/// surrogate pairs.
#[must_use]
pub fn next_char_utf16(text: &str, offset: u32) -> u32 {
    let mut u16_pos: u32 = 0;
    for ch in text.chars() {
        let next_u16 = u16_pos.saturating_add(ch.len_utf16() as u32);
        if next_u16 > offset {
            return next_u16;
        }
        u16_pos = next_u16;
    }
    u16_pos
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Whitespace,
    Word,
    Cjk,
    Emoji,
    Punctuation,
}

#[inline]
fn is_cjk(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x3040..=0x30FF // Hiragana & Katakana
        | 0x3400..=0x4DBF // CJK Unified Ideographs Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xAC00..=0xD7AF // Hangul Syllables
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0x20000..=0x2EBEF // CJK Extensions B..F
    )
}

#[inline]
fn is_emoji_like(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x200D // ZWJ
        | 0x2300..=0x23FF // Misc Technical
        | 0x2600..=0x27BF // Misc Symbols & Dingbats
        | 0xFE0E..=0xFE0F // Variation Selectors
        | 0x1F000..=0x1FAFF // Mahjong, Playing Cards, Pictographs, Emoticons, Symbols
    )
}

#[inline]
fn classify_char(ch: char) -> CharClass {
    if ch.is_whitespace() {
        CharClass::Whitespace
    } else if is_cjk(ch) {
        CharClass::Cjk
    } else if is_emoji_like(ch) {
        CharClass::Emoji
    } else if ch.is_alphanumeric() || ch == '_' {
        CharClass::Word
    } else {
        CharClass::Punctuation
    }
}

/// Finds the start of the previous word/token boundary before `offset` in UTF-16 code units.
///
/// Handles ASCII/Unicode words, whitespace, punctuation, CJK characters, and 4-byte emoji
/// surrogate pairs without ever splitting a surrogate pair.
#[must_use]
pub fn prev_word_utf16(text: &str, offset: u32) -> u32 {
    let clamped = clamp_utf16_floor(text, offset);
    if clamped == 0 {
        return 0;
    }
    let byte_end = utf16_to_utf8(text, clamped).unwrap_or(text.len());
    let prefix = &text[..byte_end];

    let mut cur_u16 = clamped;
    let mut iter = prefix.chars().rev().peekable();

    // Skip trailing whitespace immediately before the caret.
    while let Some(&ch) = iter.peek() {
        if classify_char(ch) == CharClass::Whitespace {
            cur_u16 = cur_u16.saturating_sub(ch.len_utf16() as u32);
            iter.next();
        } else {
            break;
        }
    }

    let Some(first) = iter.next() else {
        return 0;
    };
    let target_class = classify_char(first);
    cur_u16 = cur_u16.saturating_sub(first.len_utf16() as u32);

    for ch in iter {
        if classify_char(ch) == target_class {
            cur_u16 = cur_u16.saturating_sub(ch.len_utf16() as u32);
        } else {
            break;
        }
    }
    cur_u16
}

/// Finds the end of the next word/token boundary after `offset` in UTF-16 code units.
///
/// Handles ASCII/Unicode words, whitespace, punctuation, CJK characters, and 4-byte emoji
/// surrogate pairs without ever splitting a surrogate pair.
#[must_use]
pub fn next_word_utf16(text: &str, offset: u32) -> u32 {
    let total = utf16_len(text);
    let clamped = clamp_utf16_floor(text, offset);
    if clamped >= total {
        return total;
    }
    let byte_start = utf16_to_utf8(text, clamped).unwrap_or(text.len());
    let suffix = &text[byte_start..];

    let mut cur_u16 = clamped;
    let mut iter = suffix.chars().peekable();

    // Skip leading whitespace immediately at/after the caret.
    while let Some(&ch) = iter.peek() {
        if classify_char(ch) == CharClass::Whitespace {
            cur_u16 = cur_u16.saturating_add(ch.len_utf16() as u32);
            iter.next();
        } else {
            break;
        }
    }

    let Some(first) = iter.next() else {
        return total;
    };
    let target_class = classify_char(first);
    cur_u16 = cur_u16.saturating_add(first.len_utf16() as u32);

    for ch in iter {
        if classify_char(ch) == target_class {
            cur_u16 = cur_u16.saturating_add(ch.len_utf16() as u32);
        } else {
            break;
        }
    }
    cur_u16
}

/// Returns the UTF-16 [`TextRange`] of the word/token at `offset`.
///
/// Never splits surrogate pairs. If `text` is empty, returns `TextRange::collapsed(0)`.
/// If `offset` is at or past the end of `text`, inspects the last character.
#[must_use]
pub fn word_range_at_utf16(text: &str, offset: u32) -> TextRange {
    if text.is_empty() {
        return TextRange::collapsed(0);
    }
    let total = utf16_len(text);
    let mut anchor = clamp_utf16_floor(text, offset);
    if anchor >= total {
        anchor = prev_char_utf16(text, total);
    }

    let byte_anchor = utf16_to_utf8(text, anchor).unwrap_or(0);
    let Some(anchor_char) = text[byte_anchor..].chars().next() else {
        return TextRange::collapsed(total);
    };
    let target_class = classify_char(anchor_char);

    let mut start = anchor;
    for ch in text[..byte_anchor].chars().rev() {
        if classify_char(ch) == target_class {
            start = start.saturating_sub(ch.len_utf16() as u32);
        } else {
            break;
        }
    }

    let mut end = anchor;
    for ch in text[byte_anchor..].chars() {
        if classify_char(ch) == target_class {
            end = end.saturating_add(ch.len_utf16() as u32);
        } else {
            break;
        }
    }

    TextRange::new(start, end)
}

/// Returns the UTF-16 start offset of the line containing `offset`.
#[must_use]
pub fn line_start_utf16(text: &str, offset: u32) -> u32 {
    let clamped = clamp_utf16_floor(text, offset);
    let byte_pos = utf16_to_utf8(text, clamped).unwrap_or(text.len());
    match text[..byte_pos].rfind('\n') {
        Some(nl_idx) => utf8_to_utf16(text, nl_idx + 1).unwrap_or(0),
        None => 0,
    }
}

/// Returns the UTF-16 end offset of the line containing `offset` (before `'\n'`).
#[must_use]
pub fn line_end_utf16(text: &str, offset: u32) -> u32 {
    let clamped = clamp_utf16_floor(text, offset);
    let byte_pos = utf16_to_utf8(text, clamped).unwrap_or(text.len());
    match text[byte_pos..].find('\n') {
        Some(rel_idx) => utf8_to_utf16(text, byte_pos + rel_idx).unwrap_or_else(|_| utf16_len(text)),
        None => utf16_len(text),
    }
}

/// Truncates `text` to at most `max_units` UTF-16 code units without splitting any scalar
/// (including 4-byte emoji surrogate pairs).
#[must_use]
pub fn truncate_utf16(text: &str, max_units: u32) -> &str {
    let mut u16_pos: u32 = 0;
    for (byte_idx, ch) in text.char_indices() {
        let next = u16_pos.saturating_add(ch.len_utf16() as u32);
        if next > max_units {
            return &text[..byte_idx];
        }
        u16_pos = next;
    }
    text
}
