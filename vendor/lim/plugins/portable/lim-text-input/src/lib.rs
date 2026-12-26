//! Portable, zero-dependency Flutter-style text-editing & selection model for LIM.
//!
//! `lim-text-input` is pure Rust `std` (`#![forbid(unsafe_code)]`, zero crate dependencies).
//! It provides surrogate-safe UTF-16 positioning ([`TextPosition`], [`TextAffinity`],
//! [`TextSelection`], [`TextRange`]), immutable editing values & granular deltas
//! ([`TextEditingValue`], [`TextEditingDelta`]), and a single-source-of-truth
//! [`TextEditingController`] usable for both editable text inputs and read-only selectable text,
//! with zero gesture-recognition slop/timers, zero caret-blink timers, and zero UI chrome state.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod controller;
pub mod utf16;
mod value;

use std::error::Error;
use std::fmt;

pub use controller::{
    SelectionHandle, TextDocumentConfig, TextEditAction, TextEditEffects, TextEditingController,
};
pub use utf16::{
    TextAffinity, TextPosition, TextRange, TextSelection, clamp_utf16_ceil, clamp_utf16_floor,
    line_end_utf16, line_start_utf16, next_char_utf16, next_word_utf16, prev_char_utf16,
    prev_word_utf16, slice_utf16, truncate_utf16, utf8_to_utf16, utf16_len, utf16_range_to_utf8,
    utf16_to_utf8, word_range_at_utf16,
};
pub use value::{TextEditingDelta, TextEditingValue};

/// Errors explicitly returned by [`TextEditingController`], [`TextEditingValue`],
/// [`TextEditingDelta`], and UTF-16 boundary helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextInputError {
    /// A UTF-16 code-unit offset is out of bounds or lands inside a surrogate pair.
    InvalidUtf16Offset,
    /// A UTF-16 range has `start > end`, is out of bounds, or splits a surrogate pair.
    InvalidUtf16Range,
    /// Attempted to mutate text while [`TextDocumentConfig::read_only`] is enabled.
    ReadOnly,
    /// A configuration or method parameter failed validation.
    InvalidParameter(&'static str),
}

impl fmt::Display for TextInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf16Offset => {
                write!(
                    f,
                    "invalid UTF-16 offset (out of bounds or splits surrogate pair)"
                )
            }
            Self::InvalidUtf16Range => {
                write!(
                    f,
                    "invalid UTF-16 range (reversed, out of bounds, or splits surrogate pair)"
                )
            }
            Self::ReadOnly => write!(f, "text input is read-only"),
            Self::InvalidParameter(msg) => write!(f, "invalid parameter: {msg}"),
        }
    }
}

impl Error for TextInputError {}
