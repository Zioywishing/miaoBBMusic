//! Native system clipboard primitive for LIM (`NSPasteboard` / `ClipboardManager` / `navigator.clipboard`).
//!
//! Provides a minimal, zero-subprocess plain-text clipboard abstraction with:
//! - [`ClipboardBackend`] trait for pluggable platform and test implementations.
//! - [`PlatformClipboard`] backed by AppKit `NSPasteboard` on macOS and native shell hooks on
//!   Android (`ClipboardManager`) and Web (`navigator.clipboard`).
//! - [`MemoryClipboard`] for deterministic tests that never mutate the developer's system clipboard.
//! - [`contract_tests`] for shared behavioral verification across backends.

use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(target_os = "macos")]
mod macos;

/// Errors returned by clipboard operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    /// The system clipboard service is currently unavailable or failed to complete the operation.
    Unavailable(String),
    /// The host or user denied permission to access the clipboard (e.g. Web permission policy).
    PermissionDenied,
    /// Clipboard operations are not supported on the current target or execution context.
    Unsupported(&'static str),
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(f, "clipboard unavailable: {reason}"),
            Self::PermissionDenied => write!(f, "clipboard permission denied"),
            Self::Unsupported(reason) => write!(f, "clipboard unsupported: {reason}"),
        }
    }
}

impl std::error::Error for ClipboardError {}

/// Minimal synchronous backend trait for plain-text system clipboard access.
pub trait ClipboardBackend {
    /// Reads plain UTF-8 text from the clipboard, returning `Ok(None)` when no text is present.
    fn read_text(&self) -> Result<Option<String>, ClipboardError>;

    /// Replaces the clipboard contents with the given plain UTF-8 text.
    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError>;
}

/// Deterministic in-memory clipboard backend for tests and headless environments.
#[derive(Debug, Default, Clone)]
pub struct MemoryClipboard {
    content: Option<String>,
}

impl MemoryClipboard {
    /// Creates an empty in-memory clipboard (`read_text()` returns `Ok(None)`).
    #[must_use]
    pub fn new() -> Self {
        Self { content: None }
    }

    /// Creates an in-memory clipboard pre-populated with `text`.
    #[must_use]
    pub fn with_text(text: impl Into<String>) -> Self {
        Self {
            content: Some(text.into()),
        }
    }

    /// Clears the clipboard so `read_text()` returns `Ok(None)`.
    pub fn clear(&mut self) {
        self.content = None;
    }
}

impl ClipboardBackend for MemoryClipboard {
    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        Ok(self.content.clone())
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.content = Some(text.to_owned());
        Ok(())
    }
}

type ClipboardReader = Arc<dyn Fn() -> Result<Option<String>, ClipboardError> + Send + Sync>;
type ClipboardWriter = Arc<dyn Fn(&str) -> Result<(), ClipboardError> + Send + Sync>;

/// Callback pair registered by an Android (`ClipboardManager`) or Web (`navigator.clipboard`)
/// native shell to service clipboard requests without FFI/ABI bloat.
#[derive(Clone)]
pub struct ClipboardBridge {
    reader: ClipboardReader,
    writer: ClipboardWriter,
}

impl fmt::Debug for ClipboardBridge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClipboardBridge").finish_non_exhaustive()
    }
}

impl ClipboardBridge {
    /// Creates a new hookable clipboard bridge from native shell reader and writer callbacks.
    #[must_use]
    pub fn new<R, W>(reader: R, writer: W) -> Self
    where
        R: Fn() -> Result<Option<String>, ClipboardError> + Send + Sync + 'static,
        W: Fn(&str) -> Result<(), ClipboardError> + Send + Sync + 'static,
    {
        Self {
            reader: Arc::new(reader),
            writer: Arc::new(writer),
        }
    }
}

impl ClipboardBackend for ClipboardBridge {
    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        (self.reader)()
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        (self.writer)(text)
    }
}

fn global_bridge_slot() -> &'static Mutex<Option<ClipboardBridge>> {
    static BRIDGE: OnceLock<Mutex<Option<ClipboardBridge>>> = OnceLock::new();
    BRIDGE.get_or_init(|| Mutex::new(None))
}

/// Registers the native shell clipboard bridge (used by Android `ClipboardManager` and
/// Web `navigator.clipboard` hosts).
///
/// Passing `None` clears the registered bridge.
pub fn set_native_clipboard_bridge(bridge: Option<ClipboardBridge>) {
    let mut guard = global_bridge_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = bridge;
}

/// Returns a clone of the currently registered native shell clipboard bridge, if any.
#[must_use]
pub fn native_clipboard_bridge() -> Option<ClipboardBridge> {
    let guard = global_bridge_slot()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.clone()
}

/// Native platform clipboard implementation.
///
/// - **macOS**: uses AppKit `NSPasteboard::generalPasteboard()` directly via `objc2-app-kit`.
/// - **Android**: delegates to the registered [`ClipboardBridge`] (`ClipboardManager`).
/// - **Web (Emscripten)**: delegates to the registered [`ClipboardBridge`] (`navigator.clipboard`).
/// - **Other targets**: returns [`ClipboardError::Unsupported`].
#[derive(Debug, Default)]
pub struct PlatformClipboard {
    #[cfg(target_os = "macos")]
    inner: macos::MacOsClipboard,
    #[cfg(any(target_os = "android", target_os = "emscripten"))]
    bridge: Option<ClipboardBridge>,
}

impl PlatformClipboard {
    /// Creates a handle to the native system clipboard.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                inner: macos::MacOsClipboard::new(),
            }
        }
        #[cfg(any(target_os = "android", target_os = "emscripten"))]
        {
            Self { bridge: None }
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "emscripten")))]
        {
            Self {}
        }
    }

    /// Creates a `PlatformClipboard` bound to an explicit native shell [`ClipboardBridge`].
    #[cfg(any(target_os = "android", target_os = "emscripten"))]
    #[must_use]
    pub fn with_bridge(bridge: ClipboardBridge) -> Self {
        Self {
            bridge: Some(bridge),
        }
    }
}

impl ClipboardBackend for PlatformClipboard {
    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        #[cfg(target_os = "macos")]
        {
            self.inner.read_text()
        }
        #[cfg(any(target_os = "android", target_os = "emscripten"))]
        {
            if let Some(bridge) = &self.bridge {
                return bridge.read_text();
            }
            if let Some(bridge) = native_clipboard_bridge() {
                return bridge.read_text();
            }
            Err(ClipboardError::Unavailable(
                "native clipboard bridge not registered by platform shell".to_string(),
            ))
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "emscripten")))]
        {
            Err(ClipboardError::Unsupported(
                "native clipboard backend not implemented for this target",
            ))
        }
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        #[cfg(target_os = "macos")]
        {
            self.inner.write_text(text)
        }
        #[cfg(any(target_os = "android", target_os = "emscripten"))]
        {
            if let Some(bridge) = &mut self.bridge {
                return bridge.write_text(text);
            }
            if let Some(mut bridge) = native_clipboard_bridge() {
                return bridge.write_text(text);
            }
            Err(ClipboardError::Unavailable(
                "native clipboard bridge not registered by platform shell".to_string(),
            ))
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "emscripten")))]
        {
            let _ = text;
            Err(ClipboardError::Unsupported(
                "native clipboard backend not implemented for this target",
            ))
        }
    }
}

/// Reads plain UTF-8 text from the native system clipboard (Blueprint §9.1 async entrypoint).
pub async fn read_text() -> Result<Option<String>, ClipboardError> {
    let clipboard = PlatformClipboard::new();
    clipboard.read_text()
}

/// Writes plain UTF-8 text to the native system clipboard (Blueprint §9.1 async entrypoint).
pub async fn write_text(text: &str) -> Result<(), ClipboardError> {
    let mut clipboard = PlatformClipboard::new();
    clipboard.write_text(text)
}

/// Reads plain UTF-8 text asynchronously using an explicit [`ClipboardBackend`].
pub async fn read_text_with<B: ClipboardBackend>(
    backend: &B,
) -> Result<Option<String>, ClipboardError> {
    backend.read_text()
}

/// Writes plain UTF-8 text asynchronously using an explicit [`ClipboardBackend`].
pub async fn write_text_with<B: ClipboardBackend>(
    backend: &mut B,
    text: &str,
) -> Result<(), ClipboardError> {
    backend.write_text(text)
}

/// Shared behavioral contract tests for any [`ClipboardBackend`] implementation.
pub mod contract_tests {
    use super::ClipboardBackend;

    /// Verifies that a fresh, empty clipboard reports `Ok(None)`.
    ///
    /// # Panics
    ///
    /// Panics if `read_text` does not return `Ok(None)`.
    pub fn verify_empty_state<B: ClipboardBackend>(backend: &B) {
        let initial = backend
            .read_text()
            .expect("empty clipboard read_text should succeed");
        assert_eq!(initial, None, "fresh clipboard should contain None");
    }

    /// Runs the full clipboard behavioral contract against `backend`:
    /// empty initial state, ASCII roundtrip, empty string, Unicode/Emoji/CJK/RTL/newlines,
    /// and shorter/longer overwrites.
    ///
    /// # Panics
    ///
    /// Panics if any contract assertion fails.
    pub fn verify_clipboard_contract<B: ClipboardBackend>(backend: &mut B) {
        verify_empty_state(backend);

        // 1. Basic ASCII roundtrip
        backend
            .write_text("hello LIM clipboard")
            .expect("ASCII write should succeed");
        assert_eq!(
            backend.read_text().expect("ASCII read should succeed"),
            Some("hello LIM clipboard".to_string())
        );

        // 2. Empty string is distinct from None once written
        backend
            .write_text("")
            .expect("empty string write should succeed");
        assert_eq!(
            backend.read_text().expect("empty string read should succeed"),
            Some(String::new())
        );

        // 3. Unicode, CJK, combining marks, ZWJ family emoji, RTL, and multiline text
        let rich_unicode = "你好世界 日本語 한국어 e\u{0301} 🚀👨‍👩‍👧‍👦 مرحبا\nline2\t\"quoted\"";
        backend
            .write_text(rich_unicode)
            .expect("Unicode write should succeed");
        assert_eq!(
            backend.read_text().expect("Unicode read should succeed"),
            Some(rich_unicode.to_string())
        );

        // 4. Overwrite with shorter text must completely replace previous content
        backend
            .write_text("ok")
            .expect("overwrite write should succeed");
        assert_eq!(
            backend.read_text().expect("overwrite read should succeed"),
            Some("ok".to_string())
        );
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Wake, Waker};

    use super::*;

    struct NoopWake;
    impl Wake for NoopWake {
        fn wake(self: Arc<Self>) {}
    }

    fn poll_ready<F: Future>(future: F) -> F::Output {
        let waker = Waker::from(Arc::new(NoopWake));
        let mut cx = Context::from_waker(&waker);
        let mut pinned = pin!(future);
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("expected synchronous clipboard future to be Ready immediately"),
        }
    }

    #[test]
    fn memory_clipboard_passes_contract() {
        let mut clipboard = MemoryClipboard::new();
        contract_tests::verify_clipboard_contract(&mut clipboard);

        clipboard.clear();
        contract_tests::verify_empty_state(&clipboard);
    }

    #[test]
    fn async_helpers_work_with_memory_backend() {
        let mut clipboard = MemoryClipboard::new();
        assert_eq!(poll_ready(read_text_with(&clipboard)), Ok(None));
        assert_eq!(poll_ready(write_text_with(&mut clipboard, "async-ok")), Ok(()));
        assert_eq!(
            poll_ready(read_text_with(&clipboard)),
            Ok(Some("async-ok".to_string()))
        );
    }

    #[test]
    fn bridge_passes_contract_and_error_propagation() {
        let state: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let r_state = Arc::clone(&state);
        let w_state = Arc::clone(&state);
        let mut bridge = ClipboardBridge::new(
            move || Ok(r_state.lock().unwrap().clone()),
            move |text| {
                *w_state.lock().unwrap() = Some(text.to_owned());
                Ok(())
            },
        );
        contract_tests::verify_clipboard_contract(&mut bridge);

        let mut denied = ClipboardBridge::new(
            || Err(ClipboardError::PermissionDenied),
            |_| Err(ClipboardError::PermissionDenied),
        );
        assert_eq!(denied.read_text(), Err(ClipboardError::PermissionDenied));
        assert_eq!(denied.write_text("x"), Err(ClipboardError::PermissionDenied));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_isolated_nspasteboard_passes_contract_without_touching_general_pasteboard() {
        let mut isolated = macos::UniquePasteboard::new();
        contract_tests::verify_clipboard_contract(&mut isolated);
    }
}
