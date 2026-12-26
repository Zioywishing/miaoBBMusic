//! macOS AppKit native bridge (`NSTextInputClient`, `NSEvent` pointer & keyboard mapping).
//!
//! Directly bridges AppKit's `NSTextInputClient` protocol, `NSEvent` Carbon virtual keycodes,
//! `NSEvent` mouse/stylus/trackpad/scroll/magnify events, and flipped-coordinate geometry so
//! `lim-host`'s `NSView<NSTextInputClient>` delegates directly into [`MacImeBridge`].

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{ClassType, msg_send};
use objc2_app_kit::{
    NSEvent, NSEventModifierFlags, NSEventPhase, NSEventSubtype, NSEventType, NSPointingDeviceType,
    NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSPoint, NSRange, NSRect,
    NSSize, NSString,
};

use crate::ime::{EditCommand, ImeAction, ImeEvent, ImeSession, Utf16Range, utf16_len};
use crate::keyboard::{KeyEvent, KeyPhase, LockModes, LogicalKey, Modifiers, PhysicalKey};
use crate::pointer::{
    PanZoom, PointerData, PointerKind, PointerPhase, PointerSignal, Pressure, ScrollUnit,
    pointer_buttons,
};
use crate::types::{InputError, InputRect, InputViewToken};

/// AppKit `NSNotFound` as `usize` for comparing against `NSRange::location`.
pub const NS_NOT_FOUND_USIZE: usize = NSNotFound as usize;

/// Returns an AppKit empty `NSRange` sentinel (`{NSNotFound, 0}`).
#[inline]
pub const fn ns_not_found_range() -> NSRange {
    NSRange::new(NS_NOT_FOUND_USIZE, 0)
}

/// Converts an AppKit `NSRange` into an `Option<Utf16Range>`.
///
/// Returns `Ok(None)` when `range.location == NSNotFound`.
pub fn nsrange_to_utf16_range(range: NSRange) -> Result<Option<Utf16Range>, InputError> {
    if range.location == NS_NOT_FOUND_USIZE {
        return Ok(None);
    }
    let start = u32::try_from(range.location).map_err(|_| InputError::InvalidUtf16Range)?;
    let len = u32::try_from(range.length).map_err(|_| InputError::InvalidUtf16Range)?;
    let end = start.checked_add(len).ok_or(InputError::InvalidUtf16Range)?;
    Ok(Some(Utf16Range::new(start, end)))
}

/// Converts a [`Utf16Range`] into an AppKit `NSRange`.
#[inline]
pub const fn utf16_range_to_nsrange(range: Utf16Range) -> NSRange {
    NSRange::new(range.start as usize, range.len() as usize)
}

/// Extracts a Rust `String` from an AppKit `NSTextInputClient` `id` argument (`NSString` or
/// `NSAttributedString`).
///
/// # Safety
/// `object` must be a valid Objective-C object reference passed by AppKit (or created via `objc2`).
pub unsafe fn extract_text_from_ns_object(object: &AnyObject) -> Result<String, InputError> {
    let is_attributed: bool =
        unsafe { msg_send![object, isKindOfClass: NSAttributedString::class()] };
    if is_attributed {
        let attr = unsafe { &*(object as *const AnyObject as *const NSAttributedString) };
        return Ok(attr.string().to_string());
    }
    let is_string: bool = unsafe { msg_send![object, isKindOfClass: NSString::class()] };
    if is_string {
        let ns_str = unsafe { &*(object as *const AnyObject as *const NSString) };
        return Ok(ns_str.to_string());
    }
    Err(InputError::Unsupported(
        "NSTextInputClient string must be NSString or NSAttributedString",
    ))
}

/// View coordinate frame metadata used to convert top-left logical coordinates into
/// AppKit view/screen coordinates (bottom-left screen origin, optional `isFlipped` view).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacViewFrame {
    /// View bounds height in AppKit points.
    pub view_height_pt: f64,
    /// Whether the `NSView` overrides `isFlipped` to return `true`.
    pub is_flipped: bool,
    /// View origin in macOS global screen coordinates (bottom-left origin, in points).
    pub view_origin_on_screen: [f64; 2],
}

/// Converts a top-left logical rectangle in view coordinates to an AppKit `NSRect` in
/// view-local coordinates, accounting for `NSView::isFlipped`.
#[inline]
pub fn logical_view_rect_to_appkit_view_rect(
    rect: InputRect,
    view_height_pt: f64,
    is_flipped: bool,
) -> NSRect {
    let x = f64::from(rect.x);
    let w = f64::from(rect.width);
    let h = f64::from(rect.height);
    let y = if is_flipped {
        f64::from(rect.y)
    } else {
        view_height_pt - (f64::from(rect.y) + h)
    };
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// Converts a top-left logical rectangle in view coordinates to macOS global screen
/// coordinates (bottom-left origin) using [`MacViewFrame`].
#[inline]
pub fn logical_view_rect_to_appkit_screen_rect(rect: InputRect, frame: MacViewFrame) -> NSRect {
    let x = frame.view_origin_on_screen[0] + f64::from(rect.x);
    let w = f64::from(rect.width);
    let h = f64::from(rect.height);
    let y = frame.view_origin_on_screen[1] + (frame.view_height_pt - (f64::from(rect.y) + h));
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// Backing AppKit `NSTextInputClient` bridge wrapping [`ImeSession`] and queued [`ImeEvent`]s.
///
/// `lim-host`'s `NSView<NSTextInputClient>` delegates every `NSTextInputClient` method directly
/// into this bridge with zero glue.
#[derive(Clone, Debug)]
pub struct MacImeBridge {
    session: ImeSession,
    events: Vec<ImeEvent>,
}

impl MacImeBridge {
    /// Creates a new macOS IME bridge for `view`.
    #[inline]
    pub const fn new(view: InputViewToken) -> Self {
        Self {
            session: ImeSession::new(view),
            events: Vec::new(),
        }
    }

    /// Returns a shared reference to the underlying [`ImeSession`].
    #[inline]
    pub const fn session(&self) -> &ImeSession {
        &self.session
    }

    /// Returns a mutable reference to the underlying [`ImeSession`].
    #[inline]
    pub fn session_mut(&mut self) -> &mut ImeSession {
        &mut self.session
    }

    /// Drains all queued [`ImeEvent`]s produced by AppKit callbacks.
    #[inline]
    pub fn drain_events(&mut self) -> Vec<ImeEvent> {
        core::mem::take(&mut self.events)
    }

    /// AppKit `-[NSTextInputClient insertText:replacementRange:]`.
    ///
    /// # Safety
    /// `string` must be a valid `NSString` or `NSAttributedString` reference.
    pub unsafe fn insert_text_replacement_range(
        &mut self,
        string: &AnyObject,
        replacement_range: NSRange,
    ) -> Result<ImeEvent, InputError> {
        let text = unsafe { extract_text_from_ns_object(string)? };
        self.insert_str_replacement_range(&text, replacement_range)
    }

    /// Rust `&str` entrypoint for `insertText:replacementRange:`.
    pub fn insert_str_replacement_range(
        &mut self,
        text: &str,
        replacement_range: NSRange,
    ) -> Result<ImeEvent, InputError> {
        let range = nsrange_to_utf16_range(replacement_range)?;
        let event = self.session.apply_insert_text(text, range)?;
        self.events.push(event.clone());
        Ok(event)
    }

    /// AppKit `-[NSTextInputClient setMarkedText:selectedRange:replacementRange:]`.
    ///
    /// # Safety
    /// `string` must be a valid `NSString` or `NSAttributedString` reference.
    pub unsafe fn set_marked_text_selected_range_replacement_range(
        &mut self,
        string: &AnyObject,
        selected_range: NSRange,
        replacement_range: NSRange,
    ) -> Result<ImeEvent, InputError> {
        let text = unsafe { extract_text_from_ns_object(string)? };
        self.set_marked_str_selected_range_replacement_range(
            &text,
            selected_range,
            replacement_range,
        )
    }

    /// Rust `&str` entrypoint for `setMarkedText:selectedRange:replacementRange:`.
    pub fn set_marked_str_selected_range_replacement_range(
        &mut self,
        text: &str,
        selected_range: NSRange,
        replacement_range: NSRange,
    ) -> Result<ImeEvent, InputError> {
        let replacement = nsrange_to_utf16_range(replacement_range)?;
        let marked_len = utf16_len(text);
        let rel_sel = match nsrange_to_utf16_range(selected_range)? {
            Some(r) => r,
            None => Utf16Range::collapsed(marked_len),
        };
        let event = self.session.apply_marked_text(text, rel_sel, replacement)?;
        self.events.push(event.clone());
        Ok(event)
    }

    /// AppKit `-[NSTextInputClient unmarkText]`.
    pub fn unmark_text(&mut self) -> Option<ImeEvent> {
        let event = self.session.unmark_text()?;
        self.events.push(event.clone());
        Some(event)
    }

    /// AppKit `-[NSTextInputClient hasMarkedText]`.
    #[inline]
    pub fn has_marked_text(&self) -> bool {
        self.session.has_marked_text()
    }

    /// AppKit `-[NSTextInputClient markedRange]`.
    ///
    /// Returns `{NSNotFound, 0}` when there is no active marked text.
    #[inline]
    pub fn marked_range(&self) -> NSRange {
        self.session
            .marked_range()
            .map(utf16_range_to_nsrange)
            .unwrap_or_else(ns_not_found_range)
    }

    /// AppKit `-[NSTextInputClient selectedRange]`.
    ///
    /// Returns `{NSNotFound, 0}` when no connection or selection is active.
    #[inline]
    pub fn selected_range(&self) -> NSRange {
        self.session
            .selected_range()
            .map(utf16_range_to_nsrange)
            .unwrap_or_else(ns_not_found_range)
    }

    /// AppKit `-[NSTextInputClient attributedSubstringForProposedRange:actualRange:]`.
    pub fn attributed_substring_for_proposed_range(
        &self,
        proposed_range: NSRange,
    ) -> (Option<Retained<NSAttributedString>>, NSRange) {
        let Ok(Some(range)) = nsrange_to_utf16_range(proposed_range) else {
            return (None, ns_not_found_range());
        };
        let Some((slice, actual)) = self.session.clamped_substring_utf16(range) else {
            return (None, ns_not_found_range());
        };
        let ns_str = NSString::from_str(slice);
        let attr = NSAttributedString::from_nsstring(&ns_str);
        (Some(attr), utf16_range_to_nsrange(actual))
    }

    /// AppKit `-[NSTextInputClient validAttributesForMarkedText]`.
    pub fn valid_attributes_for_marked_text(&self) -> Retained<NSArray<NSAttributedStringKey>> {
        NSArray::from_vec(Vec::new())
    }

    /// AppKit `-[NSTextInputClient firstRectForCharacterRange:actualRange:]`.
    pub fn first_rect_for_character_range(
        &self,
        range: NSRange,
        view: Option<&NSView>,
        fallback_frame: Option<MacViewFrame>,
    ) -> (NSRect, NSRange) {
        let Some(geom) = self.session.geometry() else {
            return (NSRect::ZERO, ns_not_found_range());
        };
        let Ok(Some(view_rect)) = geom.candidate_anchor_in_view() else {
            return (NSRect::ZERO, ns_not_found_range());
        };

        let actual_range = nsrange_to_utf16_range(range)
            .ok()
            .flatten()
            .and_then(|r| self.session.clamped_substring_utf16(r).map(|(_, a)| a))
            .map(utf16_range_to_nsrange)
            .unwrap_or_else(|| self.selected_range());

        if let Some(ns_view) = view {
            let bounds = ns_view.bounds();
            let appkit_view_rect = logical_view_rect_to_appkit_view_rect(
                view_rect,
                bounds.size.height,
                ns_view.isFlipped(),
            );
            let win_rect = ns_view.convertRect_toView(appkit_view_rect, None);
            if let Some(window) = ns_view.window() {
                return (window.convertRectToScreen(win_rect), actual_range);
            }
            return (win_rect, actual_range);
        }

        if let Some(frame) = fallback_frame {
            return (
                logical_view_rect_to_appkit_screen_rect(view_rect, frame),
                actual_range,
            );
        }

        let default_rect = NSRect::new(
            NSPoint::new(f64::from(view_rect.x), f64::from(view_rect.y)),
            NSSize::new(f64::from(view_rect.width), f64::from(view_rect.height)),
        );
        (default_rect, actual_range)
    }

    /// AppKit `-[NSTextInputClient characterIndexForPoint:]`.
    #[inline]
    pub fn character_index_for_point(&self, _screen_point: NSPoint) -> usize {
        NS_NOT_FOUND_USIZE
    }

    /// AppKit `-[NSTextInputClient doCommandBySelector:]`.
    ///
    /// Translates standard AppKit responder selectors into [`EditCommand`], queueing
    /// [`ImeEvent::Action`] for newline/submit selectors and [`ImeEvent::Command`] for
    /// all other commands whenever a connection is active.
    pub fn do_command_by_selector(&mut self, selector: Sel) -> EditCommand {
        let configured_action = self
            .session
            .config()
            .map(|c| c.action)
            .unwrap_or(ImeAction::Done);
        let multiline = self.session.config().is_some_and(|c| c.multiline);

        let command = match selector.name() {
            "insertNewline:" | "insertNewlineIgnoringFieldEditor:" => {
                if multiline {
                    EditCommand::Action(ImeAction::Newline)
                } else {
                    EditCommand::Action(configured_action)
                }
            }
            "insertTab:" => EditCommand::InsertTab,
            "insertBacktab:" => EditCommand::InsertBacktab,
            "deleteBackward:" => EditCommand::DeleteBackward,
            "deleteForward:" => EditCommand::DeleteForward,
            "deleteWordBackward:" => EditCommand::DeleteWordBackward,
            "deleteWordForward:" => EditCommand::DeleteWordForward,
            "deleteToBeginningOfLine:" => EditCommand::DeleteToLineStart,
            "deleteToEndOfLine:" => EditCommand::DeleteToLineEnd,
            "moveLeft:" => EditCommand::MoveLeft,
            "moveRight:" => EditCommand::MoveRight,
            "moveUp:" => EditCommand::MoveUp,
            "moveDown:" => EditCommand::MoveDown,
            "moveWordLeft:" | "moveWordBackward:" => EditCommand::MoveWordLeft,
            "moveWordRight:" | "moveWordForward:" => EditCommand::MoveWordRight,
            "moveLeftAndModifySelection:" => EditCommand::MoveLeftSelect,
            "moveRightAndModifySelection:" => EditCommand::MoveRightSelect,
            "moveWordLeftAndModifySelection:" | "moveWordBackwardAndModifySelection:" => {
                EditCommand::MoveWordLeftSelect
            }
            "moveWordRightAndModifySelection:" | "moveWordForwardAndModifySelection:" => {
                EditCommand::MoveWordRightSelect
            }
            "moveToBeginningOfLine:" | "moveToLeftEndOfLine:" => EditCommand::MoveLineStart,
            "moveToEndOfLine:" | "moveToRightEndOfLine:" => EditCommand::MoveLineEnd,
            "moveToBeginningOfLineAndModifySelection:"
            | "moveToLeftEndOfLineAndModifySelection:" => EditCommand::MoveLineStartSelect,
            "moveToEndOfLineAndModifySelection:" | "moveToRightEndOfLineAndModifySelection:" => {
                EditCommand::MoveLineEndSelect
            }
            "moveToBeginningOfDocument:" => EditCommand::MoveDocStart,
            "moveToEndOfDocument:" => EditCommand::MoveDocEnd,
            "moveToBeginningOfDocumentAndModifySelection:" => EditCommand::MoveDocStartSelect,
            "moveToEndOfDocumentAndModifySelection:" => EditCommand::MoveDocEndSelect,
            "selectAll:" => EditCommand::SelectAll,
            "copy:" => EditCommand::Copy,
            "cut:" => EditCommand::Cut,
            "paste:" => EditCommand::Paste,
            "cancelOperation:" => EditCommand::Cancel,
            other => EditCommand::Other(other.to_owned()),
        };

        if let EditCommand::Action(action) = command {
            if let Ok(ev) = self.session.emit_action(action) {
                self.events.push(ev);
            }
        } else if let Ok(ev) = self.session.emit_command(command.clone()) {
            self.events.push(ev);
        }

        command
    }
}

/// Maps a macOS Carbon virtual keycode (`NSEvent.keyCode`) to a USB HID [`PhysicalKey`].
pub const fn macos_keycode_to_physical(key_code: u16) -> PhysicalKey {
    match key_code {
        // ANSI Letters
        0x00 => PhysicalKey::KEY_A,
        0x0B => PhysicalKey::KEY_B,
        0x08 => PhysicalKey::KEY_C,
        0x02 => PhysicalKey::KEY_D,
        0x0E => PhysicalKey::KEY_E,
        0x03 => PhysicalKey::KEY_F,
        0x05 => PhysicalKey::KEY_G,
        0x04 => PhysicalKey::KEY_H,
        0x22 => PhysicalKey::KEY_I,
        0x26 => PhysicalKey::KEY_J,
        0x28 => PhysicalKey::KEY_K,
        0x25 => PhysicalKey::KEY_L,
        0x2E => PhysicalKey::KEY_M,
        0x2D => PhysicalKey::KEY_N,
        0x1F => PhysicalKey::KEY_O,
        0x23 => PhysicalKey::KEY_P,
        0x0C => PhysicalKey::KEY_Q,
        0x0F => PhysicalKey::KEY_R,
        0x01 => PhysicalKey::KEY_S,
        0x11 => PhysicalKey::KEY_T,
        0x20 => PhysicalKey::KEY_U,
        0x09 => PhysicalKey::KEY_V,
        0x0D => PhysicalKey::KEY_W,
        0x07 => PhysicalKey::KEY_X,
        0x10 => PhysicalKey::KEY_Y,
        0x06 => PhysicalKey::KEY_Z,

        // ANSI Digits
        0x1D => PhysicalKey::DIGIT_0,
        0x12 => PhysicalKey::DIGIT_1,
        0x13 => PhysicalKey::DIGIT_2,
        0x14 => PhysicalKey::DIGIT_3,
        0x15 => PhysicalKey::DIGIT_4,
        0x17 => PhysicalKey::DIGIT_5,
        0x16 => PhysicalKey::DIGIT_6,
        0x1A => PhysicalKey::DIGIT_7,
        0x1C => PhysicalKey::DIGIT_8,
        0x19 => PhysicalKey::DIGIT_9,

        // Control / Whitespace / Punctuation
        0x24 | 0x4C => PhysicalKey::ENTER,
        0x30 => PhysicalKey::TAB,
        0x31 => PhysicalKey::SPACE,
        0x33 => PhysicalKey::BACKSPACE,
        0x35 => PhysicalKey::ESCAPE,
        0x75 => PhysicalKey::DELETE,
        0x1B => PhysicalKey::MINUS,
        0x18 => PhysicalKey::EQUAL,
        0x21 => PhysicalKey::BRACKET_LEFT,
        0x1E => PhysicalKey::BRACKET_RIGHT,
        0x2A => PhysicalKey::BACKSLASH,
        0x29 => PhysicalKey::SEMICOLON,
        0x27 => PhysicalKey::QUOTE,
        0x32 => PhysicalKey::BACKQUOTE,
        0x2B => PhysicalKey::COMMA,
        0x2F => PhysicalKey::PERIOD,
        0x2C => PhysicalKey::SLASH,

        // Navigation & Arrows
        0x73 => PhysicalKey::HOME,
        0x77 => PhysicalKey::END,
        0x74 => PhysicalKey::PAGE_UP,
        0x79 => PhysicalKey::PAGE_DOWN,
        0x7B => PhysicalKey::ARROW_LEFT,
        0x7C => PhysicalKey::ARROW_RIGHT,
        0x7D => PhysicalKey::ARROW_DOWN,
        0x7E => PhysicalKey::ARROW_UP,

        // Modifiers & Lock keys
        0x39 => PhysicalKey::CAPS_LOCK,
        0x38 => PhysicalKey::SHIFT_LEFT,
        0x3C => PhysicalKey::SHIFT_RIGHT,
        0x3B => PhysicalKey::CONTROL_LEFT,
        0x3E => PhysicalKey::CONTROL_RIGHT,
        0x3A => PhysicalKey::ALT_LEFT,
        0x3D => PhysicalKey::ALT_RIGHT,
        0x37 => PhysicalKey::META_LEFT,
        0x36 => PhysicalKey::META_RIGHT,

        // Function keys
        0x7A => PhysicalKey::F1,
        0x78 => PhysicalKey::F2,
        0x63 => PhysicalKey::F3,
        0x76 => PhysicalKey::F4,
        0x60 => PhysicalKey::F5,
        0x61 => PhysicalKey::F6,
        0x62 => PhysicalKey::F7,
        0x64 => PhysicalKey::F8,
        0x65 => PhysicalKey::F9,
        0x6D => PhysicalKey::F10,
        0x67 => PhysicalKey::F11,
        0x6F => PhysicalKey::F12,

        other => PhysicalKey::from_macos_unknown(other),
    }
}

/// Maps a macOS virtual keycode + optional unshifted character to a [`LogicalKey`].
pub fn macos_logical_key(
    key_code: u16,
    characters_ignoring_modifiers: Option<&str>,
) -> LogicalKey {
    let physical = macos_keycode_to_physical(key_code);
    if let Some(named) = LogicalKey::from_named_physical(physical) {
        return named;
    }
    if let Some(chars) = characters_ignoring_modifiers
        && let Some(ch) = chars.chars().next()
        && !ch.is_control()
    {
        let lower = ch.to_lowercase().next().unwrap_or(ch);
        return LogicalKey::from_char(lower);
    }
    LogicalKey::from_platform_unknown(0x01, u32::from(key_code))
}

/// Extracts [`Modifiers`] from AppKit `NSEventModifierFlags`.
#[inline]
pub fn macos_modifier_flags_to_modifiers(flags: NSEventModifierFlags) -> Modifiers {
    let mut mods = Modifiers::empty();
    if flags.contains(NSEventModifierFlags::NSEventModifierFlagShift) {
        mods.insert(Modifiers::SHIFT);
    }
    if flags.contains(NSEventModifierFlags::NSEventModifierFlagControl) {
        mods.insert(Modifiers::CONTROL);
    }
    if flags.contains(NSEventModifierFlags::NSEventModifierFlagOption) {
        mods.insert(Modifiers::ALT);
    }
    if flags.contains(NSEventModifierFlags::NSEventModifierFlagCommand) {
        mods.insert(Modifiers::META);
    }
    mods
}

/// Extracts [`LockModes`] from AppKit `NSEventModifierFlags`.
#[inline]
pub fn macos_modifier_flags_to_locks(flags: NSEventModifierFlags) -> LockModes {
    let mut locks = LockModes::empty();
    if flags.contains(NSEventModifierFlags::NSEventModifierFlagCapsLock) {
        locks.insert(LockModes::CAPS_LOCK);
    }
    locks
}

/// Converts a live AppKit `NSEvent` (`KeyDown`, `KeyUp`, `FlagsChanged`) into a [`KeyEvent`].
///
/// # Safety
/// `event` must be a valid `NSEvent` reference on macOS.
pub unsafe fn nsevent_to_key_event(event: &NSEvent, device: u64) -> Option<KeyEvent> {
    let event_type = unsafe { event.r#type() };
    let timestamp_ns = (unsafe { event.timestamp() }.max(0.0) * 1_000_000_000.0) as u64;
    let key_code = unsafe { event.keyCode() };
    let flags = unsafe { event.modifierFlags() };
    let physical = macos_keycode_to_physical(key_code);
    let modifiers = macos_modifier_flags_to_modifiers(flags);

    match event_type {
        NSEventType::KeyDown | NSEventType::KeyUp => {
            let is_repeat = event_type == NSEventType::KeyDown && unsafe { event.isARepeat() };
            let phase = match (event_type, is_repeat) {
                (NSEventType::KeyDown, true) => KeyPhase::Repeat,
                (NSEventType::KeyDown, false) => KeyPhase::Down,
                _ => KeyPhase::Up,
            };
            let chars = unsafe { event.characters() }.map(|s| s.to_string());
            let unshifted = unsafe { event.charactersIgnoringModifiers() }.map(|s| s.to_string());
            let logical = macos_logical_key(key_code, unshifted.as_deref());
            let text = if phase == KeyPhase::Up {
                None
            } else {
                chars.filter(|s| !s.is_empty())
            };
            Some(KeyEvent {
                timestamp_ns,
                device,
                physical,
                logical,
                phase,
                modifiers,
                text,
                synthesized: false,
            })
        }
        NSEventType::FlagsChanged => {
            let logical = macos_logical_key(key_code, None);
            let is_down = match physical {
                PhysicalKey::SHIFT_LEFT | PhysicalKey::SHIFT_RIGHT => {
                    flags.contains(NSEventModifierFlags::NSEventModifierFlagShift)
                }
                PhysicalKey::CONTROL_LEFT | PhysicalKey::CONTROL_RIGHT => {
                    flags.contains(NSEventModifierFlags::NSEventModifierFlagControl)
                }
                PhysicalKey::ALT_LEFT | PhysicalKey::ALT_RIGHT => {
                    flags.contains(NSEventModifierFlags::NSEventModifierFlagOption)
                }
                PhysicalKey::META_LEFT | PhysicalKey::META_RIGHT => {
                    flags.contains(NSEventModifierFlags::NSEventModifierFlagCommand)
                }
                PhysicalKey::CAPS_LOCK => {
                    flags.contains(NSEventModifierFlags::NSEventModifierFlagCapsLock)
                }
                _ => return None,
            };
            Some(KeyEvent {
                timestamp_ns,
                device,
                physical,
                logical,
                phase: if is_down {
                    KeyPhase::Down
                } else {
                    KeyPhase::Up
                },
                modifiers,
                text: None,
                synthesized: false,
            })
        }
        _ => None,
    }
}

/// Converts an AppKit `NSEvent` (mouse, stylus, scroll wheel, magnify, rotate) into a raw
/// physical [`PointerData`] sample.
///
/// # Safety
/// `event` must be a valid `NSEvent` reference on macOS.
pub unsafe fn nsevent_to_pointer_data(
    event: &NSEvent,
    view_height_pt: f64,
    backing_scale: f64,
    view_origin_in_window: [f64; 2],
    is_flipped: bool,
) -> Option<PointerData> {
    if !backing_scale.is_finite() || backing_scale <= 0.0 || !view_height_pt.is_finite() {
        return None;
    }

    let event_type = unsafe { event.r#type() };
    let timestamp_ns = (unsafe { event.timestamp() }.max(0.0) * 1_000_000_000.0) as u64;
    let loc_win = unsafe { event.locationInWindow() };
    let local_x_pt = loc_win.x - view_origin_in_window[0];
    let local_y_pt_raw = loc_win.y - view_origin_in_window[1];
    let local_y_top_left_pt = if is_flipped {
        local_y_pt_raw
    } else {
        view_height_pt - local_y_pt_raw
    };
    let physical_position = [
        local_x_pt * backing_scale,
        local_y_top_left_pt * backing_scale,
    ];
    let buttons = unsafe { NSEvent::pressedMouseButtons() } as u64;
    let device = unsafe { event.deviceID() } as u64;

    let subtype = unsafe { event.subtype() };
    let kind = if subtype == NSEventSubtype::TabletPoint || subtype == NSEventSubtype::TabletProximity
    {
        match unsafe { event.pointingDeviceType() } {
            NSPointingDeviceType::Eraser => PointerKind::InvertedStylus,
            _ => PointerKind::Stylus,
        }
    } else if matches!(
        event_type,
        NSEventType::Magnify
            | NSEventType::Rotate
            | NSEventType::BeginGesture
            | NSEventType::EndGesture
    ) {
        PointerKind::Trackpad
    } else {
        PointerKind::Mouse
    };

    let mut datum = PointerData::new(
        timestamp_ns,
        device,
        0,
        kind,
        PointerPhase::Hover,
        physical_position,
        buttons,
    );

    match event_type {
        NSEventType::MouseEntered => {
            datum.phase = PointerPhase::Add;
            datum.buttons = 0;
        }
        NSEventType::MouseExited => {
            datum.phase = PointerPhase::Remove;
            datum.buttons = 0;
        }
        NSEventType::MouseMoved => {
            datum.phase = PointerPhase::Hover;
            datum.physical_delta = [
                unsafe { event.deltaX() } * backing_scale,
                unsafe { event.deltaY() } * backing_scale,
            ];
        }
        NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown => {
            datum.phase = PointerPhase::Down;
            datum.buttons =
                unsafe { ensure_button_bit_for_macos_event(buttons, event_type, event, true) };
            let p = unsafe { event.pressure() };
            if p > 0.0 {
                datum.pressure = Some(Pressure::new(p, 0.0, 1.0));
            }
        }
        NSEventType::LeftMouseDragged
        | NSEventType::RightMouseDragged
        | NSEventType::OtherMouseDragged => {
            datum.phase = PointerPhase::Move;
            datum.physical_delta = [
                unsafe { event.deltaX() } * backing_scale,
                unsafe { event.deltaY() } * backing_scale,
            ];
            let p = unsafe { event.pressure() };
            if p > 0.0 {
                datum.pressure = Some(Pressure::new(p, 0.0, 1.0));
            }
        }
        NSEventType::LeftMouseUp | NSEventType::RightMouseUp | NSEventType::OtherMouseUp => {
            datum.phase = PointerPhase::Up;
            datum.buttons =
                unsafe { ensure_button_bit_for_macos_event(buttons, event_type, event, false) };
        }
        NSEventType::ScrollWheel => {
            datum.phase = PointerPhase::Hover;
            let phase = unsafe { event.phase() };
            let momentum = unsafe { event.momentumPhase() };
            if momentum.contains(NSEventPhase::Cancelled)
                || (phase.contains(NSEventPhase::MayBegin) && momentum.is_empty())
            {
                datum.signal = PointerSignal::ScrollInertiaCancel;
            } else {
                let precise = unsafe { event.hasPreciseScrollingDeltas() };
                let dx = -unsafe { event.scrollingDeltaX() };
                let dy = -unsafe { event.scrollingDeltaY() };
                let unit = if precise {
                    ScrollUnit::LogicalPixel
                } else {
                    ScrollUnit::Line
                };
                datum.signal = PointerSignal::Scroll {
                    delta: [dx, dy],
                    unit,
                };
            }
        }
        NSEventType::Magnify => {
            datum.phase = PointerPhase::Hover;
            let factor = (1.0 + unsafe { event.magnification() }).max(f64::EPSILON);
            datum.signal = PointerSignal::Scale { factor };
        }
        NSEventType::BeginGesture => {
            datum.phase = PointerPhase::PanZoomStart;
            datum.pan_zoom = Some(PanZoom::default());
        }
        NSEventType::Rotate => {
            datum.phase = PointerPhase::PanZoomUpdate;
            let rot_rad = f64::from(unsafe { event.rotation() }).to_radians();
            datum.pan_zoom = Some(PanZoom {
                pan: [0.0, 0.0],
                pan_delta: [0.0, 0.0],
                scale: 1.0,
                rotation: rot_rad,
            });
        }
        NSEventType::EndGesture => {
            datum.phase = PointerPhase::PanZoomEnd;
            datum.pan_zoom = Some(PanZoom::default());
        }
        _ => return None,
    }

    if matches!(kind, PointerKind::Stylus | PointerKind::InvertedStylus) {
        let tilt = unsafe { event.tilt() };
        datum.tilt = Some([tilt.x as f32, tilt.y as f32]);
    }

    Some(datum)
}

unsafe fn ensure_button_bit_for_macos_event(
    current: u64,
    event_type: NSEventType,
    event: &NSEvent,
    pressed: bool,
) -> u64 {
    let bit = match event_type {
        NSEventType::LeftMouseDown | NSEventType::LeftMouseUp => pointer_buttons::PRIMARY,
        NSEventType::RightMouseDown | NSEventType::RightMouseUp => pointer_buttons::SECONDARY,
        NSEventType::OtherMouseDown | NSEventType::OtherMouseUp => {
            let num = unsafe { event.buttonNumber() };
            match num {
                2 => pointer_buttons::MIDDLE,
                3 => pointer_buttons::BACK,
                4 => pointer_buttons::FORWARD,
                n if (0..64).contains(&n) => 1u64 << (n as u32),
                _ => 0,
            }
        }
        _ => 0,
    };
    if pressed { current | bit } else { current & !bit }
}
