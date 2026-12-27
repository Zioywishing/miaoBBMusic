//! Portable Android `MotionEvent`, `KeyEvent`, and `Editable` IME reconciliation bridge.
//!
//! Always compiled so the full Android input mapping and IME contract is verified on every host OS.

use crate::ime::{
    ImeAction, ImeConnectionId, ImeEvent, ImeSession, TextEditingDelta, Utf16Range, utf16_len,
};
use crate::keyboard::{KeyEvent, KeyPhase, LogicalKey, Modifiers, PhysicalKey};
use crate::pointer::{
    PointerData, PointerKind, PointerPhase, PointerSignal, Pressure, ScrollUnit,
};
use crate::types::InputError;

/// Android `MotionEvent` action constants (`AMOTION_EVENT_ACTION_*`).
pub mod android_motion_action {
    /// Primary pointer down.
    pub const DOWN: i32 = 0;
    /// Primary pointer up.
    pub const UP: i32 = 1;
    /// Pointer move.
    pub const MOVE: i32 = 2;
    /// Gesture cancelled.
    pub const CANCEL: i32 = 3;
    /// Non-primary pointer down.
    pub const POINTER_DOWN: i32 = 5;
    /// Non-primary pointer up.
    pub const POINTER_UP: i32 = 6;
    /// Hover move without contact.
    pub const HOVER_MOVE: i32 = 7;
    /// Generic scroll wheel motion.
    pub const SCROLL: i32 = 8;
    /// Hover enter.
    pub const HOVER_ENTER: i32 = 9;
    /// Hover exit.
    pub const HOVER_EXIT: i32 = 10;
}

/// Android `MotionEvent` tool type constants (`AMOTION_EVENT_TOOL_TYPE_*`).
pub mod android_tool_type {
    /// Unknown tool.
    pub const UNKNOWN: i32 = 0;
    /// Touch finger.
    pub const FINGER: i32 = 1;
    /// Stylus pen.
    pub const STYLUS: i32 = 2;
    /// Mouse pointer.
    pub const MOUSE: i32 = 3;
    /// Stylus eraser.
    pub const ERASER: i32 = 4;
}

/// Android `EditorInfo.IME_ACTION_*` constants.
pub mod android_ime_action {
    /// `EditorInfo.IME_ACTION_UNSPECIFIED`
    pub const UNSPECIFIED: i32 = 0;
    /// `EditorInfo.IME_ACTION_NONE`
    pub const NONE: i32 = 1;
    /// `EditorInfo.IME_ACTION_GO`
    pub const GO: i32 = 2;
    /// `EditorInfo.IME_ACTION_SEARCH`
    pub const SEARCH: i32 = 3;
    /// `EditorInfo.IME_ACTION_SEND`
    pub const SEND: i32 = 4;
    /// `EditorInfo.IME_ACTION_NEXT`
    pub const NEXT: i32 = 5;
    /// `EditorInfo.IME_ACTION_DONE`
    pub const DONE: i32 = 6;
    /// `EditorInfo.IME_ACTION_PREVIOUS`
    pub const PREVIOUS: i32 = 7;
}

/// Snapshot of a single Android `MotionEvent` pointer sample from JNI or NDK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AndroidMotionSample {
    /// Monotonic event timestamp in nanoseconds (`MotionEvent.eventTime * 1_000_000`).
    pub timestamp_ns: u64,
    /// Android input device ID (`InputEvent.deviceId`).
    pub device_id: i32,
    /// Pointer ID (`MotionEvent.getPointerId(index)`).
    pub pointer_id: i32,
    /// Masked action (`MotionEvent.actionMasked`).
    pub action_masked: i32,
    /// Tool type (`MotionEvent.getToolType(index)`).
    pub tool_type: i32,
    /// View-local physical pixel X coordinate.
    pub x: f64,
    /// View-local physical pixel Y coordinate.
    pub y: f64,
    /// `MotionEvent.buttonState` bitmask.
    pub button_state: u32,
    /// `MotionEvent.getPressure(index)`.
    pub pressure: f32,
    /// Optional stylus tilt in radians (`AXIS_TILT`).
    pub tilt: Option<f32>,
    /// Optional orientation in radians (`AXIS_ORIENTATION`).
    pub orientation: Option<f32>,
    /// Optional major/minor touch ellipse radii in physical pixels.
    pub radius: Option<[f32; 2]>,
    /// Optional `[AXIS_HSCROLL, AXIS_VSCROLL]` values for `ACTION_SCROLL`.
    pub scroll_axes: Option<[f64; 2]>,
}

/// Converts an [`AndroidMotionSample`] into a raw physical [`PointerData`] sample.
///
/// Preserves `AXIS_HSCROLL`/`AXIS_VSCROLL` as [`ScrollUnit::Line`] (never hardcoding `40dp`).
pub fn android_motion_to_pointer_data(sample: &AndroidMotionSample) -> Option<PointerData> {
    let kind = match sample.tool_type {
        android_tool_type::FINGER => PointerKind::Touch,
        android_tool_type::STYLUS => PointerKind::Stylus,
        android_tool_type::MOUSE => PointerKind::Mouse,
        android_tool_type::ERASER => PointerKind::InvertedStylus,
        _ => PointerKind::Unknown,
    };

    let phase = match sample.action_masked {
        android_motion_action::DOWN | android_motion_action::POINTER_DOWN => PointerPhase::Down,
        android_motion_action::UP | android_motion_action::POINTER_UP => PointerPhase::Up,
        android_motion_action::MOVE => PointerPhase::Move,
        android_motion_action::CANCEL => PointerPhase::Cancel,
        android_motion_action::HOVER_ENTER => PointerPhase::Add,
        android_motion_action::HOVER_EXIT => PointerPhase::Remove,
        android_motion_action::HOVER_MOVE | android_motion_action::SCROLL => PointerPhase::Hover,
        _ => return None,
    };

    let mut datum = PointerData::new(
        sample.timestamp_ns,
        sample.device_id as u64,
        sample.pointer_id as u64,
        kind,
        phase,
        [sample.x, sample.y],
        u64::from(sample.button_state),
    );
    datum.pressure = Some(Pressure::new(sample.pressure, 0.0, 1.0));
    datum.tilt = sample.tilt.map(|t| [t, 0.0]);
    datum.orientation = sample.orientation;
    datum.radius = sample.radius;

    if sample.action_masked == android_motion_action::SCROLL
        && let Some([hscroll, vscroll]) = sample.scroll_axes
    {
        datum.signal = PointerSignal::Scroll {
            delta: [-hscroll, -vscroll],
            unit: ScrollUnit::Line,
        };
    }

    Some(datum)
}

/// Extracts [`Modifiers`] from Android `KeyEvent.metaState` bitflags.
#[inline]
pub const fn android_meta_to_modifiers(meta_state: i32) -> Modifiers {
    // Android KeyEvent META_* masks (aggregate + left/right).
    const SHIFT_MASK: i32 = 0x0000_0001 | 0x0000_0040 | 0x0000_0080;
    const ALT_MASK: i32 = 0x0000_0002 | 0x0000_0010 | 0x0000_0020;
    const CTRL_MASK: i32 = 0x0000_1000 | 0x0000_2000 | 0x0000_4000;
    const META_MASK: i32 = 0x0001_0000 | 0x0002_0000 | 0x0004_0000;

    let mut bits = 0u8;
    if (meta_state & SHIFT_MASK) != 0 {
        bits |= Modifiers::SHIFT.bits();
    }
    if (meta_state & CTRL_MASK) != 0 {
        bits |= Modifiers::CONTROL.bits();
    }
    if (meta_state & ALT_MASK) != 0 {
        bits |= Modifiers::ALT.bits();
    }
    if (meta_state & META_MASK) != 0 {
        bits |= Modifiers::META.bits();
    }
    Modifiers::from_bits_truncate(bits)
}

/// Maps an Android `KeyEvent` keycode (`AKEYCODE_*`) to a USB HID [`PhysicalKey`].
pub const fn android_keycode_to_physical(key_code: i32) -> PhysicalKey {
    match key_code {
        // Digits 0..=9 (AKEYCODE_0 = 7 .. AKEYCODE_9 = 16)
        7 => PhysicalKey::DIGIT_0,
        8 => PhysicalKey::DIGIT_1,
        9 => PhysicalKey::DIGIT_2,
        10 => PhysicalKey::DIGIT_3,
        11 => PhysicalKey::DIGIT_4,
        12 => PhysicalKey::DIGIT_5,
        13 => PhysicalKey::DIGIT_6,
        14 => PhysicalKey::DIGIT_7,
        15 => PhysicalKey::DIGIT_8,
        16 => PhysicalKey::DIGIT_9,

        // DPAD / Arrows
        19 => PhysicalKey::ARROW_UP,
        20 => PhysicalKey::ARROW_DOWN,
        21 => PhysicalKey::ARROW_LEFT,
        22 => PhysicalKey::ARROW_RIGHT,

        // Letters A..=Z (AKEYCODE_A = 29 .. AKEYCODE_Z = 54)
        29 => PhysicalKey::KEY_A,
        30 => PhysicalKey::KEY_B,
        31 => PhysicalKey::KEY_C,
        32 => PhysicalKey::KEY_D,
        33 => PhysicalKey::KEY_E,
        34 => PhysicalKey::KEY_F,
        35 => PhysicalKey::KEY_G,
        36 => PhysicalKey::KEY_H,
        37 => PhysicalKey::KEY_I,
        38 => PhysicalKey::KEY_J,
        39 => PhysicalKey::KEY_K,
        40 => PhysicalKey::KEY_L,
        41 => PhysicalKey::KEY_M,
        42 => PhysicalKey::KEY_N,
        43 => PhysicalKey::KEY_O,
        44 => PhysicalKey::KEY_P,
        45 => PhysicalKey::KEY_Q,
        46 => PhysicalKey::KEY_R,
        47 => PhysicalKey::KEY_S,
        48 => PhysicalKey::KEY_T,
        49 => PhysicalKey::KEY_U,
        50 => PhysicalKey::KEY_V,
        51 => PhysicalKey::KEY_W,
        52 => PhysicalKey::KEY_X,
        53 => PhysicalKey::KEY_Y,
        54 => PhysicalKey::KEY_Z,

        // Punctuation & Whitespace
        55 => PhysicalKey::COMMA,
        56 => PhysicalKey::PERIOD,
        57 => PhysicalKey::ALT_LEFT,
        58 => PhysicalKey::ALT_RIGHT,
        59 => PhysicalKey::SHIFT_LEFT,
        60 => PhysicalKey::SHIFT_RIGHT,
        61 => PhysicalKey::TAB,
        62 => PhysicalKey::SPACE,
        66 | 160 => PhysicalKey::ENTER,
        67 => PhysicalKey::BACKSPACE,
        68 => PhysicalKey::BACKQUOTE,
        69 => PhysicalKey::MINUS,
        70 => PhysicalKey::EQUAL,
        71 => PhysicalKey::BRACKET_LEFT,
        72 => PhysicalKey::BRACKET_RIGHT,
        73 => PhysicalKey::BACKSLASH,
        74 => PhysicalKey::SEMICOLON,
        75 => PhysicalKey::QUOTE,
        76 => PhysicalKey::SLASH,

        // Navigation, Esc, Modifiers, Lock keys, Function keys
        92 => PhysicalKey::PAGE_UP,
        93 => PhysicalKey::PAGE_DOWN,
        111 => PhysicalKey::ESCAPE,
        112 => PhysicalKey::DELETE,
        113 => PhysicalKey::CONTROL_LEFT,
        114 => PhysicalKey::CONTROL_RIGHT,
        115 => PhysicalKey::CAPS_LOCK,
        116 => PhysicalKey::SCROLL_LOCK,
        117 => PhysicalKey::META_LEFT,
        118 => PhysicalKey::META_RIGHT,
        122 => PhysicalKey::HOME,
        123 => PhysicalKey::END,
        124 => PhysicalKey::INSERT,
        131 => PhysicalKey::F1,
        132 => PhysicalKey::F2,
        133 => PhysicalKey::F3,
        134 => PhysicalKey::F4,
        135 => PhysicalKey::F5,
        136 => PhysicalKey::F6,
        137 => PhysicalKey::F7,
        138 => PhysicalKey::F8,
        139 => PhysicalKey::F9,
        140 => PhysicalKey::F10,
        141 => PhysicalKey::F11,
        142 => PhysicalKey::F12,
        143 => PhysicalKey::NUM_LOCK,

        other => PhysicalKey::from_android_unknown(other as u32),
    }
}

/// Converts Android `KeyEvent` fields into a normalized [`KeyEvent`].
///
/// `action` follows Android `KeyEvent.ACTION_DOWN = 0`, `ACTION_UP = 1`.
pub fn android_keycode_to_key_event(
    key_code: i32,
    unicode: i32,
    meta_state: i32,
    action: i32,
    repeat: i32,
    timestamp_ns: u64,
) -> Option<KeyEvent> {
    let phase = match action {
        0 => {
            if repeat > 0 {
                KeyPhase::Repeat
            } else {
                KeyPhase::Down
            }
        }
        1 => KeyPhase::Up,
        _ => return None,
    };

    let physical = android_keycode_to_physical(key_code);
    let unicode_char = if unicode > 0 {
        char::from_u32(unicode as u32).filter(|ch| !ch.is_control())
    } else {
        None
    };

    let logical = if let Some(named) = LogicalKey::from_named_physical(physical) {
        named
    } else if let Some(ch) = unicode_char {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        LogicalKey::from_char(lower)
    } else {
        LogicalKey::from_platform_unknown(0x02, key_code as u32)
    };

    let text = if phase == KeyPhase::Up {
        None
    } else {
        unicode_char.map(|ch| ch.to_string())
    };

    Some(KeyEvent {
        timestamp_ns,
        device: 0,
        physical,
        logical,
        phase,
        modifiers: android_meta_to_modifiers(meta_state),
        text,
        synthesized: false,
    })
}

fn decode_android_editable_ranges(
    text: &str,
    sel_start: i32,
    sel_end: i32,
    comp_start: i32,
    comp_end: i32,
) -> Result<(u32, u32, Option<Utf16Range>), InputError> {
    // -1 alone is Android's unset sentinel. A missing endpoint must not
    // mask a malformed negative offset on the other side of either span.
    if sel_start < -1 || sel_end < -1 || comp_start < -1 || comp_end < -1 {
        return Err(InputError::InvalidUtf16Range);
    }
    let (sel_base, sel_extent) = if sel_start == -1 || sel_end == -1 {
        let end = utf16_len(text);
        (end, end)
    } else {
        (sel_start as u32, sel_end as u32)
    };

    let composing = if comp_start == -1 || comp_end == -1 {
        None
    } else {
        let (lo, hi) = if comp_start <= comp_end {
            (comp_start as u32, comp_end as u32)
        } else {
            (comp_end as u32, comp_start as u32)
        };
        Some(Utf16Range::new(lo, hi))
    };

    Ok((sel_base, sel_extent, composing))
}

/// Reconciles an authoritative Android `Editable` snapshot into [`ImeSession`] for a specific
/// [`ImeConnectionId`], returning both the [`ImeEvent::StateChanged`] and its [`TextEditingDelta`].
///
/// Follows Android conventions where `-1` indicates an unset selection (falls back to end of text)
/// or unset composing span (`None`), while preserving directional selections when `sel_start > sel_end`.
pub fn android_reconcile_editable_for_connection(
    session: &mut ImeSession,
    conn: ImeConnectionId,
    text: String,
    sel_start: i32,
    sel_end: i32,
    comp_start: i32,
    comp_end: i32,
) -> Result<Option<(ImeEvent, TextEditingDelta)>, InputError> {
    let (sel_base, sel_extent, composing) =
        decode_android_editable_ranges(&text, sel_start, sel_end, comp_start, comp_end)?;
    session.reconcile_snapshot_for_connection(conn, text, sel_base, sel_extent, composing)
}

/// Reconciles an authoritative Android `Editable` snapshot into [`ImeSession`].
///
/// Follows Android conventions where `-1` indicates an unset selection (falls back to end of text)
/// or unset composing span (`None`), while preserving directional selections when `sel_start > sel_end`.
pub fn android_reconcile_editable(
    session: &mut ImeSession,
    text: String,
    sel_start: i32,
    sel_end: i32,
    comp_start: i32,
    comp_end: i32,
) -> Result<Option<ImeEvent>, InputError> {
    let (sel_base, sel_extent, composing) =
        decode_android_editable_ranges(&text, sel_start, sel_end, comp_start, comp_end)?;
    session.reconcile_snapshot(text, sel_base, sel_extent, composing)
}

/// Maps an Android `EditorInfo.IME_ACTION_*` code to [`ImeAction`].
pub const fn android_ime_action_to_ime_action(editor_action: i32) -> ImeAction {
    match editor_action {
        android_ime_action::NONE => ImeAction::None,
        android_ime_action::GO => ImeAction::Go,
        android_ime_action::SEARCH => ImeAction::Search,
        android_ime_action::SEND => ImeAction::Send,
        android_ime_action::NEXT => ImeAction::Next,
        android_ime_action::PREVIOUS => ImeAction::Previous,
        android_ime_action::DONE | android_ime_action::UNSPECIFIED => ImeAction::Done,
        _ => ImeAction::Done,
    }
}
