//! Portable Web DOM pointer, wheel, keyboard, and hidden `<textarea>` IME reconciliation bridge.
//!
//! Always compiled so the full Web input mapping and IME contract is verified on every host OS.

use crate::ime::{ImeAction, ImeConfig, ImeEvent, ImeKind, ImeSession, Utf16Range, utf16_len};
use crate::keyboard::{KeyEvent, KeyPhase, LogicalKey, Modifiers, PhysicalKey};
use crate::pointer::{
    PointerData, PointerKind, PointerPhase, PointerSignal, Pressure, ScrollUnit,
};
use crate::types::InputError;

/// Web `WheelEvent.deltaMode` constants.
pub mod web_delta_mode {
    /// `WheelEvent.DOM_DELTA_PIXEL`
    pub const PIXEL: u32 = 0;
    /// `WheelEvent.DOM_DELTA_LINE`
    pub const LINE: u32 = 1;
    /// `WheelEvent.DOM_DELTA_PAGE`
    pub const PAGE: u32 = 2;
}

/// Native HTML attributes applied by the Web Embedder to its internal hidden `<textarea>` proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebImeAttrs {
    /// HTML `inputmode` attribute (`"text"`, `"numeric"`, `"decimal"`, `"tel"`, `"email"`, `"url"`, `"none"`).
    pub inputmode: &'static str,
    /// HTML `enterkeyhint` attribute (`"done"`, `"go"`, `"search"`, `"send"`, `"next"`, `"previous"`, `"enter"`).
    pub enterkeyhint: &'static str,
    /// HTML `autocorrect` attribute (`"on"` or `"off"`).
    pub autocorrect: &'static str,
    /// Whether the proxy should obscure input (`type="password"` / obscured).
    pub is_password: bool,
    /// Whether the proxy allows multiline input (`<textarea>` vs single-line `<input>`).
    pub multiline: bool,
}

/// Derives native HTML proxy attributes from [`ImeConfig`].
pub const fn web_ime_attrs(config: &ImeConfig) -> WebImeAttrs {
    let inputmode = match config.kind {
        ImeKind::Text => "text",
        ImeKind::Number => "numeric",
        ImeKind::Decimal => "decimal",
        ImeKind::Email => "email",
        ImeKind::Url => "url",
        ImeKind::Phone => "tel",
        ImeKind::None => "none",
    };

    let enterkeyhint = match config.action {
        ImeAction::Go => "go",
        ImeAction::Search => "search",
        ImeAction::Send => "send",
        ImeAction::Next => "next",
        ImeAction::Previous => "previous",
        ImeAction::Newline => "enter",
        ImeAction::Done | ImeAction::None => "done",
    };

    WebImeAttrs {
        inputmode,
        enterkeyhint,
        autocorrect: if config.autocorrect && !config.obscure {
            "on"
        } else {
            "off"
        },
        is_password: config.obscure,
        multiline: config.multiline,
    }
}

/// Snapshot of a Web DOM `PointerEvent` captured on the `<canvas>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebPointerSample<'a> {
    /// Monotonic event timestamp in nanoseconds (`event.timeStamp * 1_000_000`).
    pub timestamp_ns: u64,
    /// `PointerEvent.pointerId`.
    pub pointer_id: i64,
    /// `PointerEvent.pointerType` (`"mouse"`, `"touch"`, `"pen"`).
    pub pointer_type: &'a str,
    /// Normalized event phase.
    pub phase: PointerPhase,
    /// Canvas-local CSS X coordinate multiplied by drawing-buffer DPR (physical pixels).
    pub physical_x: f64,
    /// Canvas-local CSS Y coordinate multiplied by drawing-buffer DPR (physical pixels).
    pub physical_y: f64,
    /// `PointerEvent.buttons` bitmask.
    pub buttons: u64,
    /// `PointerEvent.pressure` (`0.0..=1.0`).
    pub pressure: Option<f32>,
    /// Optional `[tiltX_deg, tiltY_deg]` converted to radians.
    pub tilt_deg: Option<[f32; 2]>,
    /// Optional contact width/height in physical pixels.
    pub physical_contact_size: Option<[f32; 2]>,
}

/// Converts a [`WebPointerSample`] into a raw physical [`PointerData`] sample.
pub fn web_pointer_to_pointer_data(sample: &WebPointerSample<'_>) -> PointerData {
    let kind = match sample.pointer_type {
        "mouse" => PointerKind::Mouse,
        "touch" => PointerKind::Touch,
        "pen" => PointerKind::Stylus,
        _ => PointerKind::Unknown,
    };

    let mut datum = PointerData::new(
        sample.timestamp_ns,
        0,
        sample.pointer_id as u64,
        kind,
        sample.phase,
        [sample.physical_x, sample.physical_y],
        sample.buttons,
    );
    datum.pressure = sample.pressure.map(|p| Pressure::new(p, 0.0, 1.0));
    datum.tilt = sample
        .tilt_deg
        .map(|[tx, ty]| [tx.to_radians(), ty.to_radians()]);
    datum.radius = sample
        .physical_contact_size
        .map(|[w, h]| [w * 0.5, h * 0.5]);
    datum
}

/// Converts a Web DOM `WheelEvent` into a [`PointerData`] carrying a [`PointerSignal::Scroll`].
///
/// Strictly preserves `delta_mode` as [`ScrollUnit::LogicalPixel`], [`ScrollUnit::Line`],
/// or [`ScrollUnit::Page`] — never hardcoding `40dp`.
pub fn web_wheel_to_pointer_data(
    timestamp_ns: u64,
    physical_position: [f64; 2],
    buttons: u64,
    delta_x: f64,
    delta_y: f64,
    delta_mode: u32,
) -> PointerData {
    let unit = match delta_mode {
        web_delta_mode::LINE => ScrollUnit::Line,
        web_delta_mode::PAGE => ScrollUnit::Page,
        _ => ScrollUnit::LogicalPixel,
    };
    let mut datum = PointerData::new(
        timestamp_ns,
        0,
        0,
        PointerKind::Mouse,
        PointerPhase::Hover,
        physical_position,
        buttons,
    );
    datum.signal = PointerSignal::Scroll {
        delta: [delta_x, delta_y],
        unit,
    };
    datum
}

/// Maps a Web DOM `KeyboardEvent.code` string to a USB HID [`PhysicalKey`].
pub fn web_code_to_physical(code: &str) -> PhysicalKey {
    match code {
        "KeyA" => PhysicalKey::KEY_A,
        "KeyB" => PhysicalKey::KEY_B,
        "KeyC" => PhysicalKey::KEY_C,
        "KeyD" => PhysicalKey::KEY_D,
        "KeyE" => PhysicalKey::KEY_E,
        "KeyF" => PhysicalKey::KEY_F,
        "KeyG" => PhysicalKey::KEY_G,
        "KeyH" => PhysicalKey::KEY_H,
        "KeyI" => PhysicalKey::KEY_I,
        "KeyJ" => PhysicalKey::KEY_J,
        "KeyK" => PhysicalKey::KEY_K,
        "KeyL" => PhysicalKey::KEY_L,
        "KeyM" => PhysicalKey::KEY_M,
        "KeyN" => PhysicalKey::KEY_N,
        "KeyO" => PhysicalKey::KEY_O,
        "KeyP" => PhysicalKey::KEY_P,
        "KeyQ" => PhysicalKey::KEY_Q,
        "KeyR" => PhysicalKey::KEY_R,
        "KeyS" => PhysicalKey::KEY_S,
        "KeyT" => PhysicalKey::KEY_T,
        "KeyU" => PhysicalKey::KEY_U,
        "KeyV" => PhysicalKey::KEY_V,
        "KeyW" => PhysicalKey::KEY_W,
        "KeyX" => PhysicalKey::KEY_X,
        "KeyY" => PhysicalKey::KEY_Y,
        "KeyZ" => PhysicalKey::KEY_Z,
        "Digit0" => PhysicalKey::DIGIT_0,
        "Digit1" => PhysicalKey::DIGIT_1,
        "Digit2" => PhysicalKey::DIGIT_2,
        "Digit3" => PhysicalKey::DIGIT_3,
        "Digit4" => PhysicalKey::DIGIT_4,
        "Digit5" => PhysicalKey::DIGIT_5,
        "Digit6" => PhysicalKey::DIGIT_6,
        "Digit7" => PhysicalKey::DIGIT_7,
        "Digit8" => PhysicalKey::DIGIT_8,
        "Digit9" => PhysicalKey::DIGIT_9,
        "Enter" | "NumpadEnter" => PhysicalKey::ENTER,
        "Escape" => PhysicalKey::ESCAPE,
        "Backspace" => PhysicalKey::BACKSPACE,
        "Tab" => PhysicalKey::TAB,
        "Space" => PhysicalKey::SPACE,
        "Minus" => PhysicalKey::MINUS,
        "Equal" => PhysicalKey::EQUAL,
        "BracketLeft" => PhysicalKey::BRACKET_LEFT,
        "BracketRight" => PhysicalKey::BRACKET_RIGHT,
        "Backslash" => PhysicalKey::BACKSLASH,
        "Semicolon" => PhysicalKey::SEMICOLON,
        "Quote" => PhysicalKey::QUOTE,
        "Backquote" => PhysicalKey::BACKQUOTE,
        "Comma" => PhysicalKey::COMMA,
        "Period" => PhysicalKey::PERIOD,
        "Slash" => PhysicalKey::SLASH,
        "CapsLock" => PhysicalKey::CAPS_LOCK,
        "NumLock" => PhysicalKey::NUM_LOCK,
        "ScrollLock" => PhysicalKey::SCROLL_LOCK,
        "Insert" => PhysicalKey::INSERT,
        "Home" => PhysicalKey::HOME,
        "PageUp" => PhysicalKey::PAGE_UP,
        "Delete" => PhysicalKey::DELETE,
        "End" => PhysicalKey::END,
        "PageDown" => PhysicalKey::PAGE_DOWN,
        "ArrowRight" => PhysicalKey::ARROW_RIGHT,
        "ArrowLeft" => PhysicalKey::ARROW_LEFT,
        "ArrowDown" => PhysicalKey::ARROW_DOWN,
        "ArrowUp" => PhysicalKey::ARROW_UP,
        "ControlLeft" => PhysicalKey::CONTROL_LEFT,
        "ShiftLeft" => PhysicalKey::SHIFT_LEFT,
        "AltLeft" => PhysicalKey::ALT_LEFT,
        "MetaLeft" => PhysicalKey::META_LEFT,
        "ControlRight" => PhysicalKey::CONTROL_RIGHT,
        "ShiftRight" => PhysicalKey::SHIFT_RIGHT,
        "AltRight" => PhysicalKey::ALT_RIGHT,
        "MetaRight" => PhysicalKey::META_RIGHT,
        "F1" => PhysicalKey::F1,
        "F2" => PhysicalKey::F2,
        "F3" => PhysicalKey::F3,
        "F4" => PhysicalKey::F4,
        "F5" => PhysicalKey::F5,
        "F6" => PhysicalKey::F6,
        "F7" => PhysicalKey::F7,
        "F8" => PhysicalKey::F8,
        "F9" => PhysicalKey::F9,
        "F10" => PhysicalKey::F10,
        "F11" => PhysicalKey::F11,
        "F12" => PhysicalKey::F12,
        other => PhysicalKey::from_web_unknown(other),
    }
}

/// Maps a Web DOM `KeyboardEvent.key` string and its resolved [`PhysicalKey`] to [`LogicalKey`].
pub fn web_key_to_logical(key: &str, physical: PhysicalKey) -> LogicalKey {
    match key {
        "Enter" => LogicalKey::ENTER,
        "Escape" => LogicalKey::ESCAPE,
        "Backspace" => LogicalKey::BACKSPACE,
        "Tab" => LogicalKey::TAB,
        "Delete" => LogicalKey::DELETE,
        "Insert" => LogicalKey::INSERT,
        "Home" => LogicalKey::HOME,
        "End" => LogicalKey::END,
        "PageUp" => LogicalKey::PAGE_UP,
        "PageDown" => LogicalKey::PAGE_DOWN,
        "ArrowLeft" => LogicalKey::ARROW_LEFT,
        "ArrowRight" => LogicalKey::ARROW_RIGHT,
        "ArrowUp" => LogicalKey::ARROW_UP,
        "ArrowDown" => LogicalKey::ARROW_DOWN,
        "CapsLock" => LogicalKey::CAPS_LOCK,
        "NumLock" => LogicalKey::NUM_LOCK,
        "ScrollLock" => LogicalKey::SCROLL_LOCK,
        "Shift" => {
            if physical == PhysicalKey::SHIFT_RIGHT {
                LogicalKey::SHIFT_RIGHT
            } else {
                LogicalKey::SHIFT_LEFT
            }
        }
        "Control" => {
            if physical == PhysicalKey::CONTROL_RIGHT {
                LogicalKey::CONTROL_RIGHT
            } else {
                LogicalKey::CONTROL_LEFT
            }
        }
        "Alt" => {
            if physical == PhysicalKey::ALT_RIGHT {
                LogicalKey::ALT_RIGHT
            } else {
                LogicalKey::ALT_LEFT
            }
        }
        "Meta" => {
            if physical == PhysicalKey::META_RIGHT {
                LogicalKey::META_RIGHT
            } else {
                LogicalKey::META_LEFT
            }
        }
        "F1" => LogicalKey::F1,
        "F2" => LogicalKey::F2,
        "F3" => LogicalKey::F3,
        "F4" => LogicalKey::F4,
        "F5" => LogicalKey::F5,
        "F6" => LogicalKey::F6,
        "F7" => LogicalKey::F7,
        "F8" => LogicalKey::F8,
        "F9" => LogicalKey::F9,
        "F10" => LogicalKey::F10,
        "F11" => LogicalKey::F11,
        "F12" => LogicalKey::F12,
        other => {
            let mut chars = other.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                let lower = ch.to_lowercase().next().unwrap_or(ch);
                LogicalKey::from_char(lower)
            } else {
                let hash = PhysicalKey::from_web_unknown(other).0 & 0x00FF_FFFF;
                LogicalKey::from_platform_unknown(0x03, hash)
            }
        }
    }
}

/// Converts Web DOM `KeyboardEvent` fields into a normalized [`KeyEvent`].
pub fn web_key_to_key_event(
    code: &str,
    key: &str,
    phase: KeyPhase,
    mods: Modifiers,
    timestamp_ns: u64,
) -> KeyEvent {
    let physical = web_code_to_physical(code);
    let logical = web_key_to_logical(key, physical);
    let text = if phase == KeyPhase::Up {
        None
    } else {
        let mut chars = key.chars();
        match (chars.next(), chars.next()) {
            (Some(ch), None) if !ch.is_control() => Some(key.to_owned()),
            _ => None,
        }
    };
    KeyEvent {
        timestamp_ns,
        device: 0,
        physical,
        logical,
        phase,
        modifiers: mods,
        text,
        synthesized: false,
    }
}

/// Reconciles an authoritative Web hidden `<textarea>` snapshot into [`ImeSession`].
///
/// When `composing` is `true`, derives or extends the active composing range on valid UTF-16
/// scalar boundaries from the prior composing anchor or common text prefix up to `sel_end`.
pub fn web_reconcile_textarea(
    session: &mut ImeSession,
    text: String,
    sel_start: u32,
    sel_end: u32,
    composing: bool,
) -> Result<Option<ImeEvent>, InputError> {
    if sel_start > sel_end {
        return Err(InputError::InvalidUtf16Range);
    }
    let state = session.state().ok_or(InputError::NoActiveConnection)?;
    let comp_range = if composing {
        let anchor = state
            .composing
            .map(|r| r.start)
            .filter(|&a| a <= sel_end && crate::ime::utf16_to_utf8(&text, a).is_ok())
            .unwrap_or_else(|| common_utf16_prefix(&state.text, &text).min(sel_start));
        let end = sel_end.min(utf16_len(&text));
        if end > anchor {
            Some(Utf16Range::new(anchor, end))
        } else {
            None
        }
    } else {
        None
    };
    session.reconcile_snapshot(text, sel_start, sel_end, comp_range)
}

fn common_utf16_prefix(a: &str, b: &str) -> u32 {
    let mut prefix: u32 = 0;
    for (ca, cb) in a.chars().zip(b.chars()) {
        if ca != cb {
            break;
        }
        prefix = prefix.saturating_add(ca.len_utf16() as u32);
    }
    prefix
}
