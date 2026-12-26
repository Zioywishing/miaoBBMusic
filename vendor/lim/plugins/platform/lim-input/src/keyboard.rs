//! Hardware keyboard key identities (`PhysicalKey`, `LogicalKey`), modifiers, and state tracking.
//!
//! Preserves Flutter's `HardwareKeyboard` physical-to-logical tracking:
//! - Layout-independent USB HID [`PhysicalKey`] + layout-dependent [`LogicalKey`]
//! - Preserves the original `Down` logical identity across `Repeat` and `Up`
//! - Synthesizes `Up` before mismatched re-press, ignores orphan `Up` cleanly, and
//!   keeps [`Modifiers`] consistent across pressed modifier keys and focus loss.

use std::collections::HashMap;

use bitflags::bitflags;
use smallvec::SmallVec;

use crate::types::InputError;

/// Physical keyboard key identified by USB HID Usage Page (upper 16 bits) and Usage ID
/// (lower 16 bits).
///
/// Unknown platform keys are placed in vendor-specific namespaces with bit 31 set
/// (`0x81xx_xxxx` macOS, `0x82xx_xxxx` Android, `0x83xx_xxxx` Web).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PhysicalKey(pub u32);

impl PhysicalKey {
    /// USB HID Usage Page 0x07 (Keyboard/Keypad) shifted into the upper 16 bits.
    pub const HID_KEYBOARD_PAGE: u32 = 0x0007_0000;
    /// Bit flag marking a vendor-namespaced unknown physical key.
    pub const VENDOR_UNKNOWN_FLAG: u32 = 0x8000_0000;
    /// Namespace prefix for unmapped macOS virtual keycodes.
    pub const MACOS_UNKNOWN_PREFIX: u32 = 0x8100_0000;
    /// Namespace prefix for unmapped Android keycodes.
    pub const ANDROID_UNKNOWN_PREFIX: u32 = 0x8200_0000;
    /// Namespace prefix for unmapped Web `KeyboardEvent.code` hashes.
    pub const WEB_UNKNOWN_PREFIX: u32 = 0x8300_0000;

    // Letters A–Z (USB HID Usage 0x04..=0x1D)
    /// Physical key `A`.
    pub const KEY_A: Self = Self(0x0007_0004);
    /// Physical key `B`.
    pub const KEY_B: Self = Self(0x0007_0005);
    /// Physical key `C`.
    pub const KEY_C: Self = Self(0x0007_0006);
    /// Physical key `D`.
    pub const KEY_D: Self = Self(0x0007_0007);
    /// Physical key `E`.
    pub const KEY_E: Self = Self(0x0007_0008);
    /// Physical key `F`.
    pub const KEY_F: Self = Self(0x0007_0009);
    /// Physical key `G`.
    pub const KEY_G: Self = Self(0x0007_000A);
    /// Physical key `H`.
    pub const KEY_H: Self = Self(0x0007_000B);
    /// Physical key `I`.
    pub const KEY_I: Self = Self(0x0007_000C);
    /// Physical key `J`.
    pub const KEY_J: Self = Self(0x0007_000D);
    /// Physical key `K`.
    pub const KEY_K: Self = Self(0x0007_000E);
    /// Physical key `L`.
    pub const KEY_L: Self = Self(0x0007_000F);
    /// Physical key `M`.
    pub const KEY_M: Self = Self(0x0007_0010);
    /// Physical key `N`.
    pub const KEY_N: Self = Self(0x0007_0011);
    /// Physical key `O`.
    pub const KEY_O: Self = Self(0x0007_0012);
    /// Physical key `P`.
    pub const KEY_P: Self = Self(0x0007_0013);
    /// Physical key `Q`.
    pub const KEY_Q: Self = Self(0x0007_0014);
    /// Physical key `R`.
    pub const KEY_R: Self = Self(0x0007_0015);
    /// Physical key `S`.
    pub const KEY_S: Self = Self(0x0007_0016);
    /// Physical key `T`.
    pub const KEY_T: Self = Self(0x0007_0017);
    /// Physical key `U`.
    pub const KEY_U: Self = Self(0x0007_0018);
    /// Physical key `V`.
    pub const KEY_V: Self = Self(0x0007_0019);
    /// Physical key `W`.
    pub const KEY_W: Self = Self(0x0007_001A);
    /// Physical key `X`.
    pub const KEY_X: Self = Self(0x0007_001B);
    /// Physical key `Y`.
    pub const KEY_Y: Self = Self(0x0007_001C);
    /// Physical key `Z`.
    pub const KEY_Z: Self = Self(0x0007_001D);

    // Digits 1–0 (USB HID Usage 0x1E..=0x27)
    /// Physical key `1`.
    pub const DIGIT_1: Self = Self(0x0007_001E);
    /// Physical key `2`.
    pub const DIGIT_2: Self = Self(0x0007_001F);
    /// Physical key `3`.
    pub const DIGIT_3: Self = Self(0x0007_0020);
    /// Physical key `4`.
    pub const DIGIT_4: Self = Self(0x0007_0021);
    /// Physical key `5`.
    pub const DIGIT_5: Self = Self(0x0007_0022);
    /// Physical key `6`.
    pub const DIGIT_6: Self = Self(0x0007_0023);
    /// Physical key `7`.
    pub const DIGIT_7: Self = Self(0x0007_0024);
    /// Physical key `8`.
    pub const DIGIT_8: Self = Self(0x0007_0025);
    /// Physical key `9`.
    pub const DIGIT_9: Self = Self(0x0007_0026);
    /// Physical key `0`.
    pub const DIGIT_0: Self = Self(0x0007_0027);

    // Control & whitespace
    /// Physical `Enter` / `Return` key.
    pub const ENTER: Self = Self(0x0007_0028);
    /// Physical `Escape` key.
    pub const ESCAPE: Self = Self(0x0007_0029);
    /// Physical `Backspace` key.
    pub const BACKSPACE: Self = Self(0x0007_002A);
    /// Physical `Tab` key.
    pub const TAB: Self = Self(0x0007_002B);
    /// Physical `Space` bar.
    pub const SPACE: Self = Self(0x0007_002C);

    // Punctuation
    /// Physical `-` / `_` key.
    pub const MINUS: Self = Self(0x0007_002D);
    /// Physical `=` / `+` key.
    pub const EQUAL: Self = Self(0x0007_002E);
    /// Physical `[` / `{` key.
    pub const BRACKET_LEFT: Self = Self(0x0007_002F);
    /// Physical `]` / `}` key.
    pub const BRACKET_RIGHT: Self = Self(0x0007_0030);
    /// Physical `\` / `|` key.
    pub const BACKSLASH: Self = Self(0x0007_0031);
    /// Physical `;` / `:` key.
    pub const SEMICOLON: Self = Self(0x0007_0033);
    /// Physical `'` / `"` key.
    pub const QUOTE: Self = Self(0x0007_0034);
    /// Physical `` ` `` / `~` key.
    pub const BACKQUOTE: Self = Self(0x0007_0035);
    /// Physical `,` / `<` key.
    pub const COMMA: Self = Self(0x0007_0036);
    /// Physical `.` / `>` key.
    pub const PERIOD: Self = Self(0x0007_0037);
    /// Physical `/` / `?` key.
    pub const SLASH: Self = Self(0x0007_0038);

    // Lock & function keys
    /// Physical `CapsLock` key.
    pub const CAPS_LOCK: Self = Self(0x0007_0039);
    /// Physical `F1` key.
    pub const F1: Self = Self(0x0007_003A);
    /// Physical `F2` key.
    pub const F2: Self = Self(0x0007_003B);
    /// Physical `F3` key.
    pub const F3: Self = Self(0x0007_003C);
    /// Physical `F4` key.
    pub const F4: Self = Self(0x0007_003D);
    /// Physical `F5` key.
    pub const F5: Self = Self(0x0007_003E);
    /// Physical `F6` key.
    pub const F6: Self = Self(0x0007_003F);
    /// Physical `F7` key.
    pub const F7: Self = Self(0x0007_0040);
    /// Physical `F8` key.
    pub const F8: Self = Self(0x0007_0041);
    /// Physical `F9` key.
    pub const F9: Self = Self(0x0007_0042);
    /// Physical `F10` key.
    pub const F10: Self = Self(0x0007_0043);
    /// Physical `F11` key.
    pub const F11: Self = Self(0x0007_0044);
    /// Physical `F12` key.
    pub const F12: Self = Self(0x0007_0045);

    // Navigation & editing
    /// Physical `ScrollLock` key.
    pub const SCROLL_LOCK: Self = Self(0x0007_0047);
    /// Physical `Insert` key.
    pub const INSERT: Self = Self(0x0007_0049);
    /// Physical `Home` key.
    pub const HOME: Self = Self(0x0007_004A);
    /// Physical `PageUp` key.
    pub const PAGE_UP: Self = Self(0x0007_004B);
    /// Physical forward `Delete` key.
    pub const DELETE: Self = Self(0x0007_004C);
    /// Physical `End` key.
    pub const END: Self = Self(0x0007_004D);
    /// Physical `PageDown` key.
    pub const PAGE_DOWN: Self = Self(0x0007_004E);
    /// Physical `ArrowRight` key.
    pub const ARROW_RIGHT: Self = Self(0x0007_004F);
    /// Physical `ArrowLeft` key.
    pub const ARROW_LEFT: Self = Self(0x0007_0050);
    /// Physical `ArrowDown` key.
    pub const ARROW_DOWN: Self = Self(0x0007_0051);
    /// Physical `ArrowUp` key.
    pub const ARROW_UP: Self = Self(0x0007_0052);
    /// Physical `NumLock` key.
    pub const NUM_LOCK: Self = Self(0x0007_0053);

    // Modifiers (left and right separated)
    /// Physical left `Control` key.
    pub const CONTROL_LEFT: Self = Self(0x0007_00E0);
    /// Physical left `Shift` key.
    pub const SHIFT_LEFT: Self = Self(0x0007_00E1);
    /// Physical left `Alt` / `Option` key.
    pub const ALT_LEFT: Self = Self(0x0007_00E2);
    /// Physical left `Meta` / `Command` / `Super` key.
    pub const META_LEFT: Self = Self(0x0007_00E3);
    /// Physical right `Control` key.
    pub const CONTROL_RIGHT: Self = Self(0x0007_00E4);
    /// Physical right `Shift` key.
    pub const SHIFT_RIGHT: Self = Self(0x0007_00E5);
    /// Physical right `Alt` / `Option` key.
    pub const ALT_RIGHT: Self = Self(0x0007_00E6);
    /// Physical right `Meta` / `Command` / `Super` key.
    pub const META_RIGHT: Self = Self(0x0007_00E7);

    /// Encodes an unmapped macOS virtual keycode in a dedicated vendor namespace.
    #[inline]
    pub const fn from_macos_unknown(key_code: u16) -> Self {
        Self(Self::MACOS_UNKNOWN_PREFIX | (key_code as u32))
    }

    /// Encodes an unmapped Android keycode in a dedicated vendor namespace.
    #[inline]
    pub const fn from_android_unknown(raw_code: u32) -> Self {
        Self(Self::ANDROID_UNKNOWN_PREFIX | (raw_code & 0x00FF_FFFF))
    }

    /// Encodes an unmapped Web `KeyboardEvent.code` string into a deterministic vendor key.
    #[inline]
    pub const fn from_web_unknown(code: &str) -> Self {
        let bytes = code.as_bytes();
        let mut hash: u32 = 0x811C_9DC5;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u32;
            hash = hash.wrapping_mul(0x0100_0193);
            i += 1;
        }
        Self(Self::WEB_UNKNOWN_PREFIX | (hash & 0x00FF_FFFF))
    }

    /// Returns `true` if this key resides in a vendor-namespaced unknown range.
    #[inline]
    pub const fn is_vendor_unknown(self) -> bool {
        (self.0 & Self::VENDOR_UNKNOWN_FLAG) != 0
    }
}

/// Logical keyboard key under the active layout (Unicode scalar plane + named non-Unicode plane).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogicalKey(pub u64);

impl LogicalKey {
    /// Plane prefix for named non-Unicode logical keys.
    pub const NAMED_PLANE: u64 = 0x0000_0001_0000_0000;
    /// Plane prefix for vendor-namespaced unknown logical keys.
    pub const VENDOR_UNKNOWN_PLANE: u64 = 0x0000_0002_0000_0000;

    // Printable ASCII / Unicode scalars
    /// Logical `Space` (`U+0020`).
    pub const SPACE: Self = Self(0x0020);
    /// Logical `0`.
    pub const DIGIT_0: Self = Self(0x0030);
    /// Logical `1`.
    pub const DIGIT_1: Self = Self(0x0031);
    /// Logical `2`.
    pub const DIGIT_2: Self = Self(0x0032);
    /// Logical `3`.
    pub const DIGIT_3: Self = Self(0x0033);
    /// Logical `4`.
    pub const DIGIT_4: Self = Self(0x0034);
    /// Logical `5`.
    pub const DIGIT_5: Self = Self(0x0035);
    /// Logical `6`.
    pub const DIGIT_6: Self = Self(0x0036);
    /// Logical `7`.
    pub const DIGIT_7: Self = Self(0x0037);
    /// Logical `8`.
    pub const DIGIT_8: Self = Self(0x0038);
    /// Logical `9`.
    pub const DIGIT_9: Self = Self(0x0039);
    /// Logical `a`.
    pub const KEY_A: Self = Self(0x0061);
    /// Logical `b`.
    pub const KEY_B: Self = Self(0x0062);
    /// Logical `c`.
    pub const KEY_C: Self = Self(0x0063);
    /// Logical `d`.
    pub const KEY_D: Self = Self(0x0064);
    /// Logical `e`.
    pub const KEY_E: Self = Self(0x0065);
    /// Logical `f`.
    pub const KEY_F: Self = Self(0x0066);
    /// Logical `g`.
    pub const KEY_G: Self = Self(0x0067);
    /// Logical `h`.
    pub const KEY_H: Self = Self(0x0068);
    /// Logical `i`.
    pub const KEY_I: Self = Self(0x0069);
    /// Logical `j`.
    pub const KEY_J: Self = Self(0x006A);
    /// Logical `k`.
    pub const KEY_K: Self = Self(0x006B);
    /// Logical `l`.
    pub const KEY_L: Self = Self(0x006C);
    /// Logical `m`.
    pub const KEY_M: Self = Self(0x006D);
    /// Logical `n`.
    pub const KEY_N: Self = Self(0x006E);
    /// Logical `o`.
    pub const KEY_O: Self = Self(0x006F);
    /// Logical `p`.
    pub const KEY_P: Self = Self(0x0070);
    /// Logical `q`.
    pub const KEY_Q: Self = Self(0x0071);
    /// Logical `r`.
    pub const KEY_R: Self = Self(0x0072);
    /// Logical `s`.
    pub const KEY_S: Self = Self(0x0073);
    /// Logical `t`.
    pub const KEY_T: Self = Self(0x0074);
    /// Logical `u`.
    pub const KEY_U: Self = Self(0x0075);
    /// Logical `v`.
    pub const KEY_V: Self = Self(0x0076);
    /// Logical `w`.
    pub const KEY_W: Self = Self(0x0077);
    /// Logical `x`.
    pub const KEY_X: Self = Self(0x0078);
    /// Logical `y`.
    pub const KEY_Y: Self = Self(0x0079);
    /// Logical `z`.
    pub const KEY_Z: Self = Self(0x007A);

    // Named non-Unicode keys
    /// Logical `Enter`.
    pub const ENTER: Self = Self(Self::NAMED_PLANE | 0x0007_0028);
    /// Logical `Escape`.
    pub const ESCAPE: Self = Self(Self::NAMED_PLANE | 0x0007_0029);
    /// Logical `Backspace`.
    pub const BACKSPACE: Self = Self(Self::NAMED_PLANE | 0x0007_002A);
    /// Logical `Tab`.
    pub const TAB: Self = Self(Self::NAMED_PLANE | 0x0007_002B);
    /// Logical `CapsLock`.
    pub const CAPS_LOCK: Self = Self(Self::NAMED_PLANE | 0x0007_0039);
    /// Logical `F1`.
    pub const F1: Self = Self(Self::NAMED_PLANE | 0x0007_003A);
    /// Logical `F2`.
    pub const F2: Self = Self(Self::NAMED_PLANE | 0x0007_003B);
    /// Logical `F3`.
    pub const F3: Self = Self(Self::NAMED_PLANE | 0x0007_003C);
    /// Logical `F4`.
    pub const F4: Self = Self(Self::NAMED_PLANE | 0x0007_003D);
    /// Logical `F5`.
    pub const F5: Self = Self(Self::NAMED_PLANE | 0x0007_003E);
    /// Logical `F6`.
    pub const F6: Self = Self(Self::NAMED_PLANE | 0x0007_003F);
    /// Logical `F7`.
    pub const F7: Self = Self(Self::NAMED_PLANE | 0x0007_0040);
    /// Logical `F8`.
    pub const F8: Self = Self(Self::NAMED_PLANE | 0x0007_0041);
    /// Logical `F9`.
    pub const F9: Self = Self(Self::NAMED_PLANE | 0x0007_0042);
    /// Logical `F10`.
    pub const F10: Self = Self(Self::NAMED_PLANE | 0x0007_0043);
    /// Logical `F11`.
    pub const F11: Self = Self(Self::NAMED_PLANE | 0x0007_0044);
    /// Logical `F12`.
    pub const F12: Self = Self(Self::NAMED_PLANE | 0x0007_0045);
    /// Logical `ScrollLock`.
    pub const SCROLL_LOCK: Self = Self(Self::NAMED_PLANE | 0x0007_0047);
    /// Logical `Insert`.
    pub const INSERT: Self = Self(Self::NAMED_PLANE | 0x0007_0049);
    /// Logical `Home`.
    pub const HOME: Self = Self(Self::NAMED_PLANE | 0x0007_004A);
    /// Logical `PageUp`.
    pub const PAGE_UP: Self = Self(Self::NAMED_PLANE | 0x0007_004B);
    /// Logical forward `Delete`.
    pub const DELETE: Self = Self(Self::NAMED_PLANE | 0x0007_004C);
    /// Logical `End`.
    pub const END: Self = Self(Self::NAMED_PLANE | 0x0007_004D);
    /// Logical `PageDown`.
    pub const PAGE_DOWN: Self = Self(Self::NAMED_PLANE | 0x0007_004E);
    /// Logical `ArrowRight`.
    pub const ARROW_RIGHT: Self = Self(Self::NAMED_PLANE | 0x0007_004F);
    /// Logical `ArrowLeft`.
    pub const ARROW_LEFT: Self = Self(Self::NAMED_PLANE | 0x0007_0050);
    /// Logical `ArrowDown`.
    pub const ARROW_DOWN: Self = Self(Self::NAMED_PLANE | 0x0007_0051);
    /// Logical `ArrowUp`.
    pub const ARROW_UP: Self = Self(Self::NAMED_PLANE | 0x0007_0052);
    /// Logical `NumLock`.
    pub const NUM_LOCK: Self = Self(Self::NAMED_PLANE | 0x0007_0053);
    /// Logical left `Control`.
    pub const CONTROL_LEFT: Self = Self(Self::NAMED_PLANE | 0x0007_00E0);
    /// Logical left `Shift`.
    pub const SHIFT_LEFT: Self = Self(Self::NAMED_PLANE | 0x0007_00E1);
    /// Logical left `Alt` / `Option`.
    pub const ALT_LEFT: Self = Self(Self::NAMED_PLANE | 0x0007_00E2);
    /// Logical left `Meta` / `Command`.
    pub const META_LEFT: Self = Self(Self::NAMED_PLANE | 0x0007_00E3);
    /// Logical right `Control`.
    pub const CONTROL_RIGHT: Self = Self(Self::NAMED_PLANE | 0x0007_00E4);
    /// Logical right `Shift`.
    pub const SHIFT_RIGHT: Self = Self(Self::NAMED_PLANE | 0x0007_00E5);
    /// Logical right `Alt` / `Option`.
    pub const ALT_RIGHT: Self = Self(Self::NAMED_PLANE | 0x0007_00E6);
    /// Logical right `Meta` / `Command`.
    pub const META_RIGHT: Self = Self(Self::NAMED_PLANE | 0x0007_00E7);

    /// Creates a Unicode-plane [`LogicalKey`] from a scalar value.
    #[inline]
    pub const fn from_char(ch: char) -> Self {
        Self(ch as u64)
    }

    /// Returns the Unicode scalar if this key lies in the Unicode plane.
    #[inline]
    pub fn as_char(self) -> Option<char> {
        if self.0 <= 0x0010_FFFF {
            char::from_u32(self.0 as u32)
        } else {
            None
        }
    }

    /// Creates a vendor-namespaced unknown logical key so unmapped platform keys stay distinct.
    #[inline]
    pub const fn from_platform_unknown(platform_tag: u8, raw_code: u32) -> Self {
        Self(Self::VENDOR_UNKNOWN_PLANE | ((platform_tag as u64) << 32) | (raw_code as u64))
    }

    /// Returns the named logical key for non-printable physical keys, if applicable.
    #[inline]
    pub(crate) const fn from_named_physical(physical: PhysicalKey) -> Option<Self> {
        match physical {
            PhysicalKey::ENTER => Some(Self::ENTER),
            PhysicalKey::ESCAPE => Some(Self::ESCAPE),
            PhysicalKey::BACKSPACE => Some(Self::BACKSPACE),
            PhysicalKey::TAB => Some(Self::TAB),
            PhysicalKey::DELETE => Some(Self::DELETE),
            PhysicalKey::INSERT => Some(Self::INSERT),
            PhysicalKey::HOME => Some(Self::HOME),
            PhysicalKey::END => Some(Self::END),
            PhysicalKey::PAGE_UP => Some(Self::PAGE_UP),
            PhysicalKey::PAGE_DOWN => Some(Self::PAGE_DOWN),
            PhysicalKey::ARROW_LEFT => Some(Self::ARROW_LEFT),
            PhysicalKey::ARROW_RIGHT => Some(Self::ARROW_RIGHT),
            PhysicalKey::ARROW_UP => Some(Self::ARROW_UP),
            PhysicalKey::ARROW_DOWN => Some(Self::ARROW_DOWN),
            PhysicalKey::CAPS_LOCK => Some(Self::CAPS_LOCK),
            PhysicalKey::NUM_LOCK => Some(Self::NUM_LOCK),
            PhysicalKey::SCROLL_LOCK => Some(Self::SCROLL_LOCK),
            PhysicalKey::SHIFT_LEFT => Some(Self::SHIFT_LEFT),
            PhysicalKey::SHIFT_RIGHT => Some(Self::SHIFT_RIGHT),
            PhysicalKey::CONTROL_LEFT => Some(Self::CONTROL_LEFT),
            PhysicalKey::CONTROL_RIGHT => Some(Self::CONTROL_RIGHT),
            PhysicalKey::ALT_LEFT => Some(Self::ALT_LEFT),
            PhysicalKey::ALT_RIGHT => Some(Self::ALT_RIGHT),
            PhysicalKey::META_LEFT => Some(Self::META_LEFT),
            PhysicalKey::META_RIGHT => Some(Self::META_RIGHT),
            PhysicalKey::F1 => Some(Self::F1),
            PhysicalKey::F2 => Some(Self::F2),
            PhysicalKey::F3 => Some(Self::F3),
            PhysicalKey::F4 => Some(Self::F4),
            PhysicalKey::F5 => Some(Self::F5),
            PhysicalKey::F6 => Some(Self::F6),
            PhysicalKey::F7 => Some(Self::F7),
            PhysicalKey::F8 => Some(Self::F8),
            PhysicalKey::F9 => Some(Self::F9),
            PhysicalKey::F10 => Some(Self::F10),
            PhysicalKey::F11 => Some(Self::F11),
            PhysicalKey::F12 => Some(Self::F12),
            _ => None,
        }
    }
}

bitflags! {
    /// Active keyboard modifier flags.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Modifiers: u8 {
        /// Shift modifier is active.
        const SHIFT = 1 << 0;
        /// Control modifier is active.
        const CONTROL = 1 << 1;
        /// Alt / Option modifier is active.
        const ALT = 1 << 2;
        /// Meta / Command / Super modifier is active.
        const META = 1 << 3;
    }
}

impl Modifiers {
    /// Returns `true` if [`Modifiers::SHIFT`] is set.
    #[inline]
    pub const fn shift(self) -> bool {
        self.contains(Self::SHIFT)
    }

    /// Returns `true` if [`Modifiers::CONTROL`] is set.
    #[inline]
    pub const fn control(self) -> bool {
        self.contains(Self::CONTROL)
    }

    /// Returns `true` if [`Modifiers::ALT`] is set.
    #[inline]
    pub const fn alt(self) -> bool {
        self.contains(Self::ALT)
    }

    /// Returns `true` if [`Modifiers::META`] is set.
    #[inline]
    pub const fn meta(self) -> bool {
        self.contains(Self::META)
    }
}

bitflags! {
    /// Active keyboard lock modes tracked independently of transient press state.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct LockModes: u8 {
        /// Caps Lock is engaged.
        const CAPS_LOCK = 1 << 0;
        /// Num Lock is engaged.
        const NUM_LOCK = 1 << 1;
        /// Scroll Lock is engaged.
        const SCROLL_LOCK = 1 << 2;
    }
}

/// Phase of a hardware key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyPhase {
    /// Physical key transitioned from released to pressed.
    Down,
    /// Platform auto-repeat while the key remains held.
    Repeat,
    /// Physical key transitioned from pressed to released.
    Up,
}

/// Normalized hardware keyboard event with dual physical + logical key identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// Monotonic event timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Keyboard device identifier.
    pub device: u64,
    /// Layout-independent physical key identity.
    pub physical: PhysicalKey,
    /// Layout-dependent logical key identity (preserved from `Down` through `Repeat` and `Up`).
    pub logical: LogicalKey,
    /// Event phase (`Down`, `Repeat`, `Up`).
    pub phase: KeyPhase,
    /// Active modifiers at the time of this event.
    pub modifiers: Modifiers,
    /// Optional textual output produced by this key press (use IME for full text editing).
    pub text: Option<String>,
    /// `true` if synthesized to preserve key-state invariants (e.g., focus loss or re-press).
    pub synthesized: bool,
}

impl KeyEvent {
    /// Creates a non-synthesized [`KeyEvent`].
    #[inline]
    pub fn new(
        timestamp_ns: u64,
        device: u64,
        physical: PhysicalKey,
        logical: LogicalKey,
        phase: KeyPhase,
        modifiers: Modifiers,
        text: Option<String>,
    ) -> Self {
        Self {
            timestamp_ns,
            device,
            physical,
            logical,
            phase,
            modifiers,
            text,
            synthesized: false,
        }
    }
}

/// Stateful hardware keyboard tracker.
#[derive(Clone, Debug, Default)]
pub struct KeyboardState {
    pressed: HashMap<(u64, PhysicalKey), LogicalKey>,
    modifiers: Modifiers,
    locks: LockModes,
}

impl KeyboardState {
    /// Creates an empty [`KeyboardState`].
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes a raw [`KeyEvent`] and returns the normalized event sequence.
    ///
    /// - If `Down` arrives for an already-pressed physical key, synthesizes a matching `Up`
    ///   (with the previously recorded `logical` key) before recording the new `Down`.
    /// - `Repeat` on a non-pressed key returns [`InputError::InvalidKeySequence`].
    /// - `Repeat` and `Up` inherit the original `Down` logical key across layout switches.
    /// - Orphan `Up` events (for keys not currently pressed) are cleanly ignored.
    /// - Keeps [`Modifiers`] consistent across pressed modifier keys and event modifier flags.
    pub fn process(&mut self, mut event: KeyEvent) -> Result<SmallVec<[KeyEvent; 2]>, InputError> {
        let key = (event.device, event.physical);
        let mut out = SmallVec::new();

        match event.phase {
            KeyPhase::Down => {
                if let Some(prev_logical) = self.pressed.remove(&key) {
                    let synth_mods = self.pressed_modifiers();
                    out.push(KeyEvent {
                        timestamp_ns: event.timestamp_ns,
                        device: event.device,
                        physical: event.physical,
                        logical: prev_logical,
                        phase: KeyPhase::Up,
                        modifiers: synth_mods,
                        text: None,
                        synthesized: true,
                    });
                }
                self.pressed.insert(key, event.logical);
                self.toggle_lock_on_down(event.physical);
                self.modifiers = event.modifiers | self.pressed_modifiers();
                event.modifiers = self.modifiers;
                out.push(event);
                Ok(out)
            }
            KeyPhase::Repeat => {
                let Some(&orig_logical) = self.pressed.get(&key) else {
                    return Err(InputError::InvalidKeySequence);
                };
                event.logical = orig_logical;
                self.modifiers = event.modifiers | self.pressed_modifiers();
                event.modifiers = self.modifiers;
                out.push(event);
                Ok(out)
            }
            KeyPhase::Up => {
                let Some(orig_logical) = self.pressed.remove(&key) else {
                    return Ok(out);
                };
                event.logical = orig_logical;
                let pressed_mods = self.pressed_modifiers();
                let released_mod = modifier_for_physical(event.physical);
                let mut next_mods = event.modifiers | pressed_mods;
                if !released_mod.is_empty() && !pressed_mods.contains(released_mod) {
                    next_mods.remove(released_mod);
                }
                self.modifiers = next_mods;
                event.modifiers = self.modifiers;
                out.push(event);
                Ok(out)
            }
        }
    }

    /// Returns the currently active [`Modifiers`].
    #[inline]
    pub const fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// Returns the currently active [`LockModes`].
    #[inline]
    pub const fn locks(&self) -> LockModes {
        self.locks
    }

    /// Explicitly sets active [`LockModes`] from OS modifier flags.
    #[inline]
    pub fn set_locks(&mut self, locks: LockModes) {
        self.locks = locks;
    }

    /// Returns `true` if `key` is currently pressed on any device.
    #[inline]
    pub fn is_physical_pressed(&self, key: PhysicalKey) -> bool {
        self.pressed.keys().any(|&(_, phys)| phys == key)
    }

    /// Returns `true` if any pressed key maps to `key`.
    #[inline]
    pub fn is_logical_pressed(&self, key: LogicalKey) -> bool {
        self.pressed.values().any(|&logical| logical == key)
    }

    /// Returns the number of currently pressed keys across all devices.
    #[inline]
    pub fn pressed_count(&self) -> usize {
        self.pressed.len()
    }

    /// Releases every currently pressed key (e.g., on window blur / focus loss) in deterministic
    /// `(device, physical)` order, clearing active modifiers and returning synthesized `Up` events.
    pub fn release_all(&mut self, timestamp_ns: u64) -> Vec<KeyEvent> {
        let mut keys: Vec<(u64, PhysicalKey)> = self.pressed.keys().copied().collect();
        keys.sort_by_key(|&(device, phys)| (device, phys.0));

        let mut released = Vec::with_capacity(keys.len());
        for (device, physical) in keys {
            if let Some(logical) = self.pressed.remove(&(device, physical)) {
                let mods = self.pressed_modifiers();
                released.push(KeyEvent {
                    timestamp_ns,
                    device,
                    physical,
                    logical,
                    phase: KeyPhase::Up,
                    modifiers: mods,
                    text: None,
                    synthesized: true,
                });
            }
        }
        self.modifiers = Modifiers::empty();
        released
    }

    fn pressed_modifiers(&self) -> Modifiers {
        let mut mods = Modifiers::empty();
        for &(_, phys) in self.pressed.keys() {
            mods.insert(modifier_for_physical(phys));
        }
        mods
    }

    fn toggle_lock_on_down(&mut self, physical: PhysicalKey) {
        match physical {
            PhysicalKey::CAPS_LOCK => self.locks.toggle(LockModes::CAPS_LOCK),
            PhysicalKey::NUM_LOCK => self.locks.toggle(LockModes::NUM_LOCK),
            PhysicalKey::SCROLL_LOCK => self.locks.toggle(LockModes::SCROLL_LOCK),
            _ => {}
        }
    }
}

#[inline]
const fn modifier_for_physical(key: PhysicalKey) -> Modifiers {
    match key {
        PhysicalKey::SHIFT_LEFT | PhysicalKey::SHIFT_RIGHT => Modifiers::SHIFT,
        PhysicalKey::CONTROL_LEFT | PhysicalKey::CONTROL_RIGHT => Modifiers::CONTROL,
        PhysicalKey::ALT_LEFT | PhysicalKey::ALT_RIGHT => Modifiers::ALT,
        PhysicalKey::META_LEFT | PhysicalKey::META_RIGHT => Modifiers::META,
        _ => Modifiers::empty(),
    }
}
