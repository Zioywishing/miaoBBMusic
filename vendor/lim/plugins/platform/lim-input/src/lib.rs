//! Slim native pointer, hardware keyboard, and generational IME plugin for LIM.
//!
//! `lim-input` has zero dependency on `lim-ui-core`, `lim-host`, `lim-input-router`, or any
//! script VM, while preserving Flutter's battle-tested underlying input state machines:
//! - [`mod@pointer`]: physical [`PointerData`] and stateful [`PointerNormalizer`] -> [`PointerEvent`]
//! - [`keyboard`]: USB HID [`PhysicalKey`], [`LogicalKey`], [`Modifiers`], and [`KeyboardState`]
//! - [`ime`]: UTF-16 [`ImeSession`] mirror, generational [`ImeConnectionId`], and [`ImeEvent`]
//! - Native bridges for [`macos`] (`NSTextInputClient`/`NSEvent`), [`android_bridge`], and [`web_bridge`]
//! - Shared behavioral [`contract_tests`].

pub mod android_bridge;
pub mod contract_tests;
pub mod ime;
pub mod keyboard;
pub mod pointer;
pub mod types;
pub mod web_bridge;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "android")]
pub mod android;

#[cfg(target_os = "emscripten")]
pub mod web;

pub use android_bridge::android_reconcile_editable_for_connection;
pub use ime::{
    EditCommand, ImeAction, ImeCloseReason, ImeConfig, ImeConnectionId, ImeEvent, ImeGeometry,
    ImeKind, ImeSelection, ImeSession, ImeState, TextAffinity, TextEditingDelta, Utf16Range,
    clamp_utf16_ceil, clamp_utf16_floor, next_char_utf16, next_word_utf16, prev_char_utf16,
    prev_word_utf16, slice_utf16, utf8_to_utf16, utf16_len, utf16_range_to_utf8, utf16_to_utf8,
    word_range_at_utf16,
};
pub use keyboard::{
    KeyEvent, KeyPhase, KeyboardState, LockModes, LogicalKey, Modifiers, PhysicalKey,
};
pub use pointer::{
    PanZoom, PointerData, PointerEvent, PointerKind, PointerNormalizer, PointerPhase,
    PointerSignal, Pressure, ScrollUnit, pointer_buttons,
};
pub use types::{IDENTITY_TRANSFORM_4X4, InputError, InputRect, InputViewToken};
