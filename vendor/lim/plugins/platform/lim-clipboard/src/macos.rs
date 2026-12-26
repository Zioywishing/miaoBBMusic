//! Native macOS clipboard implementation backed by AppKit `NSPasteboard`.

#[cfg(test)]
use objc2::rc::Retained;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

use crate::{ClipboardBackend, ClipboardError};

/// Reads plain UTF-8 text from the given `NSPasteboard`.
fn read_from_pasteboard(pasteboard: &NSPasteboard) -> Result<Option<String>, ClipboardError> {
    autoreleasepool(|_| {
        // SAFETY: `NSPasteboardTypeString` is a valid immutable AppKit constant,
        // and `stringForType:` returns either `nil` or a valid `NSString`.
        let text = unsafe { pasteboard.stringForType(NSPasteboardTypeString) };
        Ok(text.map(|s| s.to_string()))
    })
}

/// Clears the given `NSPasteboard` and writes plain UTF-8 text to it.
fn write_to_pasteboard(pasteboard: &NSPasteboard, text: &str) -> Result<(), ClipboardError> {
    autoreleasepool(|_| {
        let ns_string = NSString::from_str(text);
        // SAFETY: `clearContents` prepares the pasteboard for new ownership, and
        // `setString:forType:` copies the string into the pasteboard for `NSPasteboardTypeString`.
        let wrote = unsafe {
            pasteboard.clearContents();
            pasteboard.setString_forType(&ns_string, NSPasteboardTypeString)
        };
        if wrote {
            Ok(())
        } else {
            Err(ClipboardError::Unavailable(
                "NSPasteboard failed to write UTF-8 string".to_string(),
            ))
        }
    })
}

/// macOS clipboard handle targeting `NSPasteboard::generalPasteboard()`.
#[derive(Debug, Default)]
pub(crate) struct MacOsClipboard;

impl MacOsClipboard {
    pub(crate) fn new() -> Self {
        Self
    }
}

impl ClipboardBackend for MacOsClipboard {
    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        autoreleasepool(|_| {
            // SAFETY: `+[NSPasteboard generalPasteboard]` always returns the system general pasteboard.
            let pasteboard = unsafe { NSPasteboard::generalPasteboard() };
            read_from_pasteboard(&pasteboard)
        })
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        autoreleasepool(|_| {
            // SAFETY: `+[NSPasteboard generalPasteboard]` always returns the system general pasteboard.
            let pasteboard = unsafe { NSPasteboard::generalPasteboard() };
            write_to_pasteboard(&pasteboard, text)
        })
    }
}

/// Isolated `NSPasteboard` backed by `pasteboardWithUniqueName()` for safe automated testing
/// without mutating the user's real general clipboard.
#[cfg(test)]
pub(crate) struct UniquePasteboard {
    pasteboard: Retained<NSPasteboard>,
}

#[cfg(test)]
impl UniquePasteboard {
    pub(crate) fn new() -> Self {
        // SAFETY: `+[NSPasteboard pasteboardWithUniqueName]` creates a private pasteboard
        // isolated from the user's general pasteboard.
        let pasteboard = unsafe { NSPasteboard::pasteboardWithUniqueName() };
        Self { pasteboard }
    }
}

#[cfg(test)]
impl ClipboardBackend for UniquePasteboard {
    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        read_from_pasteboard(&self.pasteboard)
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        write_to_pasteboard(&self.pasteboard, text)
    }
}

#[cfg(test)]
impl Drop for UniquePasteboard {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            // SAFETY: Clearing contents before releasing our private unique pasteboard.
            unsafe {
                self.pasteboard.clearContents();
            }
        });
    }
}
