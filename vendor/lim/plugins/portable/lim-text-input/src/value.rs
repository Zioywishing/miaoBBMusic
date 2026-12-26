//! Pure value and delta types for Flutter-style text editing state synchronization.

use crate::TextInputError;
use crate::utf16::{TextRange, TextSelection, utf16_len, utf16_range_to_utf8, utf16_to_utf8};

/// Authoritative text-editing value consisting of a UTF-8 buffer, a directional UTF-16 selection,
/// and an optional IME composing (marked) UTF-16 range.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextEditingValue {
    /// Current UTF-8 text buffer.
    pub text: String,
    /// Current directional UTF-16 selection.
    pub selection: TextSelection,
    /// Active IME composing (marked) UTF-16 range, if any.
    pub composing: Option<TextRange>,
}

impl TextEditingValue {
    /// Creates an empty [`TextEditingValue`] with selection collapsed at `0` and no composing range.
    #[inline]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Creates a [`TextEditingValue`] with `text`, selection collapsed at the end of `text`,
    /// and no composing range.
    #[must_use]
    pub fn from_text_end(text: impl Into<String>) -> Self {
        let text = text.into();
        let end = utf16_len(&text);
        Self {
            text,
            selection: TextSelection::collapsed(end),
            composing: None,
        }
    }

    /// Validates that `selection` endpoints and any `composing` range are within bounds and do
    /// not split UTF-16 surrogate pairs.
    pub fn validate(&self) -> Result<(), TextInputError> {
        utf16_to_utf8(&self.text, self.selection.base)?;
        utf16_to_utf8(&self.text, self.selection.extent)?;
        if let Some(comp) = self.composing {
            utf16_range_to_utf8(&self.text, comp)?;
        }
        Ok(())
    }
}

/// Granular diff describing a single text, selection, or composing transition between two
/// [`TextEditingValue`] states (mirroring Flutter's `TextEditingDelta`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextEditingDelta {
    /// Pure insertion of `text_inserted` at `insertion_offset`.
    Insertion {
        /// Text prior to the edit.
        old_text: String,
        /// Text inserted at `insertion_offset`.
        text_inserted: String,
        /// UTF-16 code-unit offset where insertion occurred.
        insertion_offset: u32,
        /// Selection after the edit.
        selection: TextSelection,
        /// Composing range after the edit.
        composing: Option<TextRange>,
    },
    /// Pure deletion of `deleted_range` (`text_deleted`).
    Deletion {
        /// Text prior to the edit.
        old_text: String,
        /// Text removed from `deleted_range`.
        text_deleted: String,
        /// UTF-16 code-unit range deleted from `old_text`.
        deleted_range: TextRange,
        /// Selection after the edit.
        selection: TextSelection,
        /// Composing range after the edit.
        composing: Option<TextRange>,
    },
    /// Replacement of `replaced_range` (`text_replaced`) with `replacement_text`.
    Replacement {
        /// Text prior to the edit.
        old_text: String,
        /// Original text in `replaced_range`.
        text_replaced: String,
        /// Replacement text inserted in place of `replaced_range`.
        replacement_text: String,
        /// UTF-16 code-unit range replaced in `old_text`.
        replaced_range: TextRange,
        /// Selection after the edit.
        selection: TextSelection,
        /// Composing range after the edit.
        composing: Option<TextRange>,
    },
    /// Update to `selection` and/or `composing` with no text content change.
    NonTextUpdate {
        /// Unchanged text buffer.
        old_text: String,
        /// Selection after the update.
        selection: TextSelection,
        /// Composing range after the update.
        composing: Option<TextRange>,
    },
}

impl TextEditingDelta {
    /// Computes a surrogate-safe [`TextEditingDelta`] transforming `prev` into `next` using
    /// longest common Unicode scalar prefix and suffix matching.
    #[must_use]
    pub fn diff(prev: &TextEditingValue, next: &TextEditingValue) -> Self {
        if prev.text == next.text {
            return Self::NonTextUpdate {
                old_text: prev.text.clone(),
                selection: next.selection,
                composing: next.composing,
            };
        }

        let mut prefix_bytes: usize = 0;
        let mut prefix_u16: u32 = 0;
        for (a, b) in prev.text.chars().zip(next.text.chars()) {
            if a != b {
                break;
            }
            prefix_bytes += a.len_utf8();
            prefix_u16 = prefix_u16.saturating_add(a.len_utf16() as u32);
        }

        let prev_rem = &prev.text[prefix_bytes..];
        let next_rem = &next.text[prefix_bytes..];

        let mut suffix_bytes: usize = 0;
        for (a, b) in prev_rem.chars().rev().zip(next_rem.chars().rev()) {
            if a != b {
                break;
            }
            suffix_bytes += a.len_utf8();
        }

        let old_mid = &prev.text[prefix_bytes..prev.text.len() - suffix_bytes];
        let new_mid = &next.text[prefix_bytes..next.text.len() - suffix_bytes];
        let old_mid_u16_end = prefix_u16.saturating_add(utf16_len(old_mid));

        if old_mid.is_empty() {
            Self::Insertion {
                old_text: prev.text.clone(),
                text_inserted: new_mid.to_string(),
                insertion_offset: prefix_u16,
                selection: next.selection,
                composing: next.composing,
            }
        } else if new_mid.is_empty() {
            Self::Deletion {
                old_text: prev.text.clone(),
                text_deleted: old_mid.to_string(),
                deleted_range: TextRange::new(prefix_u16, old_mid_u16_end),
                selection: next.selection,
                composing: next.composing,
            }
        } else {
            Self::Replacement {
                old_text: prev.text.clone(),
                text_replaced: old_mid.to_string(),
                replacement_text: new_mid.to_string(),
                replaced_range: TextRange::new(prefix_u16, old_mid_u16_end),
                selection: next.selection,
                composing: next.composing,
            }
        }
    }

    /// Atomically applies this delta to `value`, returning `Err` without mutating `value` if any
    /// UTF-16 offset, range, resulting selection, or composing range is invalid.
    pub fn apply(&self, value: &mut TextEditingValue) -> Result<(), TextInputError> {
        let candidate = match self {
            Self::Insertion {
                text_inserted,
                insertion_offset,
                selection,
                composing,
                ..
            } => {
                let byte_idx = utf16_to_utf8(&value.text, *insertion_offset)?;
                let mut next_text = String::with_capacity(value.text.len() + text_inserted.len());
                next_text.push_str(&value.text[..byte_idx]);
                next_text.push_str(text_inserted);
                next_text.push_str(&value.text[byte_idx..]);
                TextEditingValue {
                    text: next_text,
                    selection: *selection,
                    composing: *composing,
                }
            }
            Self::Deletion {
                deleted_range,
                selection,
                composing,
                ..
            } => {
                let byte_range = utf16_range_to_utf8(&value.text, *deleted_range)?;
                let mut next_text =
                    String::with_capacity(value.text.len().saturating_sub(byte_range.len()));
                next_text.push_str(&value.text[..byte_range.start]);
                next_text.push_str(&value.text[byte_range.end..]);
                TextEditingValue {
                    text: next_text,
                    selection: *selection,
                    composing: *composing,
                }
            }
            Self::Replacement {
                replacement_text,
                replaced_range,
                selection,
                composing,
                ..
            } => {
                let byte_range = utf16_range_to_utf8(&value.text, *replaced_range)?;
                let mut next_text = String::with_capacity(
                    value
                        .text
                        .len()
                        .saturating_sub(byte_range.len())
                        .saturating_add(replacement_text.len()),
                );
                next_text.push_str(&value.text[..byte_range.start]);
                next_text.push_str(replacement_text);
                next_text.push_str(&value.text[byte_range.end..]);
                TextEditingValue {
                    text: next_text,
                    selection: *selection,
                    composing: *composing,
                }
            }
            Self::NonTextUpdate {
                selection,
                composing,
                ..
            } => TextEditingValue {
                text: value.text.clone(),
                selection: *selection,
                composing: *composing,
            },
        };

        candidate.validate()?;
        *value = candidate;
        Ok(())
    }
}
