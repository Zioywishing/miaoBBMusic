//! Narrow platform boundary decoupling MiaoBili's core `HostApp` from OS shells.
//!
//! Strictly implements `artifacts/lim-030/INTERFACE_CONTRACT.md` so desktop Winit,
//! macOS Metal, HeadlessHost, and Android GL/Media3 shells communicate through
//! explicit commands and events with zero synchronous reverse JNI.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

#[cfg(not(target_os = "android"))]
use lim_clipboard::ClipboardError;
use lim_clipboard::{ClipboardBackend, MemoryClipboard, PlatformClipboard};
use serde_json::Value;

/// Video presentation mode shared across all hosts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoMode {
    /// Video frames are presented as `sk::Image` directly by Skia
    /// (desktop libmpv RGBA + Android Route B GPU `GL_TEXTURE_2D`).
    SkiaImage,
}

/// Media3 playback status snapshot pushed asynchronously from Android to core.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AndroidMediaSnapshot {
    pub epoch: u64,
    pub base_position_ms: i64,
    pub base_elapsed_ms: i64,
    pub duration_ms: i64,
    pub speed: f32,
    pub flags: i32,
    pub error_code: i32,
    pub video_width: i32,
    pub video_height: i32,
    pub stream_info: Value,
}

impl AndroidMediaSnapshot {
    pub const FLAG_PLAYING: i32 = 1 << 0;
    pub const FLAG_PAUSED: i32 = 1 << 1;
    pub const FLAG_BUFFERING: i32 = 1 << 2;
    pub const FLAG_ENDED: i32 = 1 << 3;
    pub const FLAG_VIDEO_READY: i32 = 1 << 4;
    pub const FLAG_AUDIO_ONLY: i32 = 1 << 5;
    pub const FLAG_LIVE: i32 = 1 << 6;
    pub const FLAG_UNSUPPORTED_TRACK: i32 = 1 << 7;

    #[inline]
    pub const fn playing(&self) -> bool {
        (self.flags & Self::FLAG_PLAYING) != 0
    }
    #[inline]
    pub const fn paused(&self) -> bool {
        (self.flags & Self::FLAG_PAUSED) != 0
    }
    #[inline]
    pub const fn buffering(&self) -> bool {
        (self.flags & Self::FLAG_BUFFERING) != 0
    }
    #[inline]
    pub const fn ended(&self) -> bool {
        (self.flags & Self::FLAG_ENDED) != 0
    }
    #[inline]
    pub const fn video_ready(&self) -> bool {
        (self.flags & Self::FLAG_VIDEO_READY) != 0
    }
    #[inline]
    pub const fn audio_only(&self) -> bool {
        (self.flags & Self::FLAG_AUDIO_ONLY) != 0
    }
    #[inline]
    pub const fn live(&self) -> bool {
        (self.flags & Self::FLAG_LIVE) != 0
    }
    #[inline]
    pub const fn unsupported_track(&self) -> bool {
        (self.flags & Self::FLAG_UNSUPPORTED_TRACK) != 0
    }
}

/// Engine-to-host asynchronous outbound commands (see `INTERFACE_CONTRACT.md` §1.2).
#[derive(Clone, Debug, PartialEq)]
pub enum PlatformCommand {
    CopyText(String),
    OpenExternalUrl(String),

    OpenDocument {
        request_id: i64,
        kind: String,
    },
    SaveDocument {
        request_id: i64,
        source_path: PathBuf,
        display_name: String,
    },
    InstallApk {
        request_id: u64,
        apk_path: PathBuf,
    },

    MediaOpen {
        epoch: u64,
        video_url: String,
        audio_url: String,
        hls: bool,
        start_ms: i64,
        paused: bool,
        volume: f64,
        speed: f64,
        audio_only: bool,
        live: bool,
    },
    MediaStop {
        epoch: u64,
    },
    MediaSetPaused {
        epoch: u64,
        paused: bool,
    },
    MediaSeek {
        epoch: u64,
        position_ms: i64,
    },
    MediaSetVolume {
        epoch: u64,
        volume: f64,
    },
    MediaSetSpeed {
        epoch: u64,
        speed: f64,
    },
    MediaSetAudioOnly {
        epoch: u64,
        audio_only: bool,
    },
    MediaTraceResolve {
        queue: u64,
        settings: u64,
        history: u64,
        resolve: u64,
        poll: u64,
    },

    MediaSessionState {
        title: String,
        artist: String,
        cover_url: String,
        position_ms: i64,
        duration_ms: i64,
        speed: f32,
        playing: bool,
        loading: bool,
        live: bool,
        can_prev: bool,
        can_next: bool,
    },
    MediaSessionStopped,
    MediaArtwork {
        cover_url: String,
        png_bytes: Vec<u8>,
    },

    ExtensionCommand {
        seq: u64,
        method: String,
        payload: Value,
    },

    PresentWindow {
        video_rect: [f32; 4],
        back: bool,
        hand: bool,
        fullscreen: bool,
        keep_screen_on: bool,
        in_stage: bool,
        auto_rotate_fullscreen: bool,
        portrait_video: bool,
        screen_locked: bool,
        light_status_bar: bool,
        light_nav_bar: bool,
    },
    PositionEditor {
        id: u64,
        initial: Option<String>,
        hint: Option<String>,
        bounds: [f32; 4],
        top: f32,
        alpha: f32,
        size: f32,
        ink: i32,
        muted: i32,
        active: bool,
        search: bool,
        multiline: bool,
        comment: bool,
        grid: bool,
        sending: bool,
        selection_base: i32,
        caret: i32,
    },
    CorrectEditor {
        id: u64,
        revision: u64,
        text: String,
        base: i32,
        extent: i32,
        comp_start: i32,
        comp_end: i32,
    },
    DecorateComment {
        id: u64,
        token: String,
        png_bytes: Vec<u8>,
    },
}

/// Asynchronous outcome of an Android in-app APK installation request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallApkStatus {
    /// System installer confirmation UI was launched.
    Launched,
    /// Unknown-sources permission is missing; system settings screen was opened.
    NeedsPermission,
    /// User cancelled the system installer confirmation.
    Cancelled,
    /// Pre-check or system PackageInstaller failed.
    Failed,
}

/// Host-to-engine asynchronous inbound events (see `INTERFACE_CONTRACT.md` §1.3).
#[derive(Clone, Debug, PartialEq)]
pub enum PlatformEvent {
    DocumentResult {
        request_id: i64,
        result: Result<Option<PathBuf>, String>,
    },
    InstallApkResult {
        request_id: u64,
        status: InstallApkStatus,
        message: Option<String>,
    },
    MediaSnapshot(AndroidMediaSnapshot),
    MediaSessionAction {
        command: String,
        position_ms: i64,
    },
    VideoColorMatrix(Option<[f32; 20]>),
    ExtensionsState(Value),
    ExtensionReply {
        seq: u64,
        method: String,
        reply: Result<Value, String>,
    },
    EditorSnapshot {
        id: u64,
        revision: u64,
        text: String,
        base: i32,
        extent: i32,
        comp_start: i32,
        comp_end: i32,
    },
    EditorFocus {
        id: u64,
        focused: bool,
    },
    ImageMemoryPressure(lim_image::ImageCachePressure),
    NetworkChanged {
        available: bool,
        unmetered: bool,
        initial: bool,
    },
}

/// Result of dispatching an MBX 3 extension command across platforms.
///
/// Desktop/Headless execute immediately against the local `desktop_store::Store`,
/// while Android enqueues a non-blocking [`PlatformCommand::ExtensionCommand`]
/// answered later via [`PlatformEvent::ExtensionReply`].
#[derive(Debug)]
pub enum ExtensionOutcome {
    Immediate(Result<Value, String>),
    Pending(u64),
}

/// Pure-Rust URL whitelist enforcement shared across all platforms before any
/// external browser open command leaves the core.
pub fn validate_external_url(url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    let allowed_bilibili =
        matches!(host, "bilibili.com" | "b23.tv" | "www.b23.tv") || host.ends_with(".bilibili.com");
    let allowed_release = host == "github.com"
        && (parsed.path() == "/Zioywishing/miaoBBMusic/releases"
            || parsed
                .path()
                .starts_with("/Zioywishing/miaoBBMusic/releases/"));
    if parsed.scheme() != "https"
        || !(allowed_bilibili || allowed_release)
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("仅支持 B 站或官方发布页 HTTPS 链接".into());
    }
    Ok(parsed.into())
}

/// Narrow platform bridge owned by [`crate::app::MiaoBiliHostApp`].
pub trait PlatformBridge {
    /// Native host platform identifier (`"desktop"` or `"android"`).
    fn platform_id(&self) -> &'static str;

    /// Video presentation mode (`VideoMode::SkiaImage` across all 0.3.0 hosts).
    fn video_mode(&self) -> VideoMode {
        VideoMode::SkiaImage
    }

    /// Whether desktop-style always-on-top Picture-in-Picture windows are supported.
    fn supports_pip(&self) -> bool;

    /// Whether the shell renders text inputs with a native OS editable view overlay
    /// (Android `LimEditText`) instead of Skia-drawn text fields.
    fn uses_native_editor(&self) -> bool {
        false
    }

    /// Whether document import/export uses an OS asynchronous picker (Android SAF).
    fn uses_native_document_picker(&self) -> bool {
        false
    }

    /// Synchronous plain-text clipboard backend implementing `lim-clipboard`.
    fn clipboard(&mut self) -> &mut dyn ClipboardBackend;

    /// Opens an already-validated Bilibili HTTPS URL in the OS browser.
    fn open_external_url(&mut self, url: &str) -> Result<(), String>;

    /// Executes or enqueues an MBX 3 extension command without blocking the UI/GL thread.
    fn extension_command(&mut self, method: &str, payload: &Value) -> ExtensionOutcome;

    /// Imports a local `.mbx` package directly (desktop CLI `--import-mbx` & tests).
    fn import_mbx(&mut self, _file: &Path) -> anyhow::Result<()> {
        anyhow::bail!("当前平台不支持直接导入本地 .mbx 文件")
    }

    /// Requests opening a document via the OS picker.
    fn open_document(&mut self, _request_id: i64, _kind: &str) -> Result<(), String> {
        Err("当前平台不支持系统文件选择器".into())
    }

    /// Requests saving an exported file via the OS picker.
    fn save_document(
        &mut self,
        _request_id: i64,
        _source_path: &Path,
        _display_name: &str,
    ) -> Result<(), String> {
        Err("当前平台不支持系统文件保存器".into())
    }

    /// Requests installing a verified local APK package (Android in-app update).
    fn install_apk(&mut self, _request_id: u64, _apk_path: &Path) -> Result<(), String> {
        Err("当前平台不支持应用内安装".into())
    }

    /// Enqueues an outbound asynchronous platform command (used by Android bridge).
    fn push_command(&mut self, _command: PlatformCommand) {}

    /// Drains all pending outbound platform commands in FIFO order.
    fn drain_commands(&mut self) -> Vec<PlatformCommand> {
        Vec::new()
    }
}

/// Desktop `lim-clipboard::ClipboardBackend` adapter backed by `arboard` for Linux/Windows.
///
/// Retains the clipboard instance for the lifetime of the app so X11 selection ownership
/// survives until process exit.
#[cfg(not(target_os = "android"))]
#[derive(Default)]
pub struct ArboardClipboard {
    inner: std::cell::RefCell<Option<arboard::Clipboard>>,
}

#[cfg(not(target_os = "android"))]
impl ArboardClipboard {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn with_clipboard_raw<T>(
        &self,
        f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
    ) -> Result<Result<T, arboard::Error>, ClipboardError> {
        let mut guard = self.inner.borrow_mut();
        let clip = match guard.as_mut() {
            Some(c) => c,
            None => {
                let created = arboard::Clipboard::new()
                    .map_err(|e| ClipboardError::Unavailable(e.to_string()))?;
                guard.insert(created)
            }
        };
        Ok(f(clip))
    }
}

#[cfg(not(target_os = "android"))]
impl ClipboardBackend for ArboardClipboard {
    fn read_text(&self) -> Result<Option<String>, ClipboardError> {
        match self.with_clipboard_raw(arboard::Clipboard::get_text)? {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(err) => Err(ClipboardError::Unavailable(err.to_string())),
        }
    }

    fn write_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.with_clipboard_raw(|clip| clip.set_text(text.to_owned()))?
            .map_err(|err| ClipboardError::Unavailable(err.to_string()))
    }
}

/// Standard desktop platform implementation (Linux/Windows via `arboard`, macOS via AppKit).
#[cfg(not(target_os = "android"))]
pub struct DesktopPlatform {
    #[cfg(target_os = "macos")]
    clipboard: PlatformClipboard,
    #[cfg(not(target_os = "macos"))]
    clipboard: ArboardClipboard,
    store: crate::app::desktop_store::Store,
}

#[cfg(not(target_os = "android"))]
impl DesktopPlatform {
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            #[cfg(target_os = "macos")]
            clipboard: PlatformClipboard::new(),
            #[cfg(not(target_os = "macos"))]
            clipboard: ArboardClipboard::new(),
            store: crate::app::desktop_store::Store::open(data_dir),
        }
    }
}

#[cfg(not(target_os = "android"))]
impl PlatformBridge for DesktopPlatform {
    fn platform_id(&self) -> &'static str {
        "desktop"
    }

    fn supports_pip(&self) -> bool {
        !(cfg!(target_os = "macos") && cfg!(feature = "macos-metal"))
    }

    fn clipboard(&mut self) -> &mut dyn ClipboardBackend {
        &mut self.clipboard
    }

    fn open_external_url(&mut self, url: &str) -> Result<(), String> {
        let valid = validate_external_url(url)?;
        #[cfg(target_os = "macos")]
        let mut cmd = {
            let mut c = std::process::Command::new("open");
            c.arg(&valid);
            c
        };
        #[cfg(target_os = "windows")]
        let mut cmd = {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", "start", "", &valid]);
            c
        };
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let mut cmd = {
            let mut c = std::process::Command::new("xdg-open");
            c.arg(&valid);
            c
        };
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    fn extension_command(&mut self, method: &str, payload: &Value) -> ExtensionOutcome {
        ExtensionOutcome::Immediate(self.store.command(method, payload))
    }

    fn import_mbx(&mut self, file: &Path) -> anyhow::Result<()> {
        self.store.import_mbx(file)
    }
}

/// Deterministic headless/test platform using [`MemoryClipboard`] and no external processes.
pub struct HeadlessPlatform {
    clipboard: MemoryClipboard,
    opened_urls: Vec<String>,
    #[cfg(not(target_os = "android"))]
    store: crate::app::desktop_store::Store,
}

impl HeadlessPlatform {
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        #[cfg(target_os = "android")]
        let _ = data_dir;
        Self {
            clipboard: MemoryClipboard::new(),
            opened_urls: Vec::new(),
            #[cfg(not(target_os = "android"))]
            store: crate::app::desktop_store::Store::open(data_dir),
        }
    }

    #[must_use]
    pub fn opened_urls(&self) -> &[String] {
        &self.opened_urls
    }
}

impl PlatformBridge for HeadlessPlatform {
    fn platform_id(&self) -> &'static str {
        "desktop"
    }

    fn supports_pip(&self) -> bool {
        true
    }

    fn clipboard(&mut self) -> &mut dyn ClipboardBackend {
        &mut self.clipboard
    }

    fn open_external_url(&mut self, url: &str) -> Result<(), String> {
        let valid = validate_external_url(url)?;
        self.opened_urls.push(valid);
        Ok(())
    }

    fn extension_command(&mut self, method: &str, payload: &Value) -> ExtensionOutcome {
        #[cfg(not(target_os = "android"))]
        {
            ExtensionOutcome::Immediate(self.store.command(method, payload))
        }
        #[cfg(target_os = "android")]
        {
            let _ = (method, payload);
            ExtensionOutcome::Immediate(Err("headless extension store unavailable".into()))
        }
    }

    fn import_mbx(&mut self, file: &Path) -> anyhow::Result<()> {
        #[cfg(not(target_os = "android"))]
        {
            self.store.import_mbx(file)
        }
        #[cfg(target_os = "android")]
        {
            let _ = file;
            anyhow::bail!("headless extension store unavailable")
        }
    }
}

/// Android non-blocking command-outbox platform implementation consumed by `src/android.rs`
/// in Commit 3 (and unit-testable on any host OS).
pub struct AndroidBridgePlatform {
    clipboard: PlatformClipboard,
    fallback_clipboard: MemoryClipboard,
    next_ext_seq: u64,
    outbox: Vec<PlatformCommand>,
}

impl Default for AndroidBridgePlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl AndroidBridgePlatform {
    #[must_use]
    pub fn new() -> Self {
        Self {
            clipboard: PlatformClipboard::new(),
            fallback_clipboard: MemoryClipboard::new(),
            next_ext_seq: 1,
            outbox: Vec::new(),
        }
    }
}

impl PlatformBridge for AndroidBridgePlatform {
    fn platform_id(&self) -> &'static str {
        "android"
    }

    fn supports_pip(&self) -> bool {
        false
    }

    fn uses_native_editor(&self) -> bool {
        true
    }

    fn uses_native_document_picker(&self) -> bool {
        true
    }

    fn clipboard(&mut self) -> &mut dyn ClipboardBackend {
        if cfg!(target_os = "android") && lim_clipboard::native_clipboard_bridge().is_some() {
            &mut self.clipboard
        } else {
            &mut self.fallback_clipboard
        }
    }

    fn open_external_url(&mut self, url: &str) -> Result<(), String> {
        let valid = validate_external_url(url)?;
        self.outbox.push(PlatformCommand::OpenExternalUrl(valid));
        Ok(())
    }

    fn extension_command(&mut self, method: &str, payload: &Value) -> ExtensionOutcome {
        let seq = self.next_ext_seq;
        self.next_ext_seq = self.next_ext_seq.wrapping_add(1).max(1);
        self.outbox.push(PlatformCommand::ExtensionCommand {
            seq,
            method: method.to_owned(),
            payload: payload.clone(),
        });
        ExtensionOutcome::Pending(seq)
    }

    fn open_document(&mut self, request_id: i64, kind: &str) -> Result<(), String> {
        self.outbox.push(PlatformCommand::OpenDocument {
            request_id,
            kind: kind.to_owned(),
        });
        Ok(())
    }

    fn save_document(
        &mut self,
        request_id: i64,
        source_path: &Path,
        display_name: &str,
    ) -> Result<(), String> {
        self.outbox.push(PlatformCommand::SaveDocument {
            request_id,
            source_path: source_path.to_path_buf(),
            display_name: display_name.to_owned(),
        });
        Ok(())
    }

    fn install_apk(&mut self, request_id: u64, apk_path: &Path) -> Result<(), String> {
        self.outbox.push(PlatformCommand::InstallApk {
            request_id,
            apk_path: apk_path.to_path_buf(),
        });
        Ok(())
    }

    fn push_command(&mut self, command: PlatformCommand) {
        self.outbox.push(command);
    }

    fn drain_commands(&mut self) -> Vec<PlatformCommand> {
        std::mem::take(&mut self.outbox)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn url_validation_permits_only_bilibili_and_official_releases_https() {
        assert!(validate_external_url("https://www.bilibili.com/video/BV1xx411c7mD").is_ok());
        assert!(validate_external_url("https://b23.tv/abc123").is_ok());
        assert!(validate_external_url("https://live.bilibili.com/123").is_ok());
        assert!(
            validate_external_url("https://github.com/Zioywishing/miaoBBMusic/releases").is_ok()
        );
        assert!(
            validate_external_url("https://github.com/Zioywishing/miaoBBMusic/releases/tag/v0.3.3")
                .is_ok()
        );
        for bad in [
            "http://www.bilibili.com/video/BV1",
            "https://evil.example.com/bilibili.com",
            "https://user:pass@www.bilibili.com/",
            "https://www.bilibili.com:8443/",
            "https://github.com/other/repo/releases/tag/v1.0.0",
            "https://github.com/Zioywishing/miaoBBMusic/releases/../issues",
            "https://github.com/Zioywishing/miaoBBMusic/issues/1",
            "javascript:alert(1)",
        ] {
            assert!(validate_external_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn android_bridge_enqueues_commands_without_blocking() {
        let mut bridge = AndroidBridgePlatform::new();
        assert_eq!(bridge.platform_id(), "android");
        assert!(!bridge.supports_pip());
        assert!(bridge.uses_native_editor());
        assert!(bridge.uses_native_document_picker());

        let ExtensionOutcome::Pending(seq) = bridge.extension_command("state", &json!({})) else {
            panic!("expected async Pending outcome");
        };
        assert_eq!(seq, 1);
        bridge
            .open_external_url("https://www.bilibili.com/video/BV1")
            .unwrap();
        bridge.open_document(7, "json").unwrap();
        bridge
            .save_document(8, Path::new("/tmp/a.json"), "a.json")
            .unwrap();

        let cmds = bridge.drain_commands();
        assert_eq!(cmds.len(), 4);
        assert!(matches!(
            cmds[0],
            PlatformCommand::ExtensionCommand { seq: 1, .. }
        ));
        assert!(matches!(cmds[1], PlatformCommand::OpenExternalUrl(_)));
        assert!(matches!(
            cmds[2],
            PlatformCommand::OpenDocument { request_id: 7, .. }
        ));
        assert!(matches!(
            cmds[3],
            PlatformCommand::SaveDocument { request_id: 8, .. }
        ));
        assert!(bridge.drain_commands().is_empty());
    }
}
