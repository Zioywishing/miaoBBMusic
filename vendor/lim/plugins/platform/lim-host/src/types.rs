//! Core platform-agnostic host types, metrics, settings, events, and application callbacks.

#![forbid(unsafe_code)]

use std::fmt;

use lim_ui_core::{Damage, EngineError, PaintStats, UiEngine, ViewportId, skia_safe as sk};

use crate::gpu_scope::GpuImportContext;
use crate::schedule::{HostScheduleHint, HostWakeup};

/// Explicit failure returned by `lim-host` operations.
///
/// Errors are never silently swallowed or replaced with fake fallback values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostError {
    /// Invalid host, window, metric, or budget configuration.
    InvalidConfig(&'static str),
    /// Callback or operation referenced a destroyed or superseded view generation.
    StaleView(ViewToken),
    /// Failed to allocate or wrap a CPU/GPU render surface.
    SurfaceCreation(String),
    /// Failed to initialize, access, or recover a GPU context.
    GpuContext(String),
    /// Failed to flush, submit, or present a rendered frame.
    PresentFailed(String),
    /// Transient display/drawable unavailability (e.g. minimized or occluded window; caller
    /// should skip this tick without terminating the host).
    TransientUnavailable(String),
    /// Native window or event-loop creation/control failure.
    Window(String),
    /// Underlying `lim-ui-core` engine failure.
    Engine(EngineError),
}

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "invalid host configuration: {msg}"),
            Self::StaleView(token) => write!(
                f,
                "stale view token {:?} (generation {})",
                token.viewport, token.generation
            ),
            Self::SurfaceCreation(msg) => write!(f, "surface creation failed: {msg}"),
            Self::GpuContext(msg) => write!(f, "GPU context error: {msg}"),
            Self::PresentFailed(msg) => write!(f, "frame presentation failed: {msg}"),
            Self::TransientUnavailable(msg) => write!(f, "display transiently unavailable: {msg}"),
            Self::Window(msg) => write!(f, "native window error: {msg}"),
            Self::Engine(err) => write!(f, "UI engine error: {err}"),
        }
    }
}

impl std::error::Error for HostError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Engine(err) => Some(err),
            _ => None,
        }
    }
}

impl From<EngineError> for HostError {
    fn from(value: EngineError) -> Self {
        Self::Engine(value)
    }
}

/// Edge insets in logical pixels (SafeArea padding, soft-keyboard occlusion, or system gesture zones).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Insets {
    /// Top inset in logical pixels.
    pub top: f32,
    /// Right inset in logical pixels.
    pub right: f32,
    /// Bottom inset in logical pixels.
    pub bottom: f32,
    /// Left inset in logical pixels.
    pub left: f32,
}

impl Insets {
    /// Zero insets on all four edges.
    pub const ZERO: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };

    /// Constructs edge insets from explicit top, right, bottom, and left values.
    #[inline]
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Constructs uniform insets across all four edges.
    #[inline]
    pub const fn uniform(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    /// Computes effective SafeArea padding per Blueprint §9.1:
    /// `max(view_padding - view_insets, 0.0)` on each edge, preserving raw `view_padding` and
    /// `view_insets` on [`ViewMetrics`].
    #[inline]
    pub fn effective_padding(view_padding: Self, view_insets: Self) -> Self {
        Self {
            top: (view_padding.top - view_insets.top).max(0.0),
            right: (view_padding.right - view_insets.right).max(0.0),
            bottom: (view_padding.bottom - view_insets.bottom).max(0.0),
            left: (view_padding.left - view_insets.left).max(0.0),
        }
    }

    /// Returns `true` if all four edges are finite and non-negative.
    #[inline]
    pub fn is_valid(&self) -> bool {
        self.top.is_finite()
            && self.right.is_finite()
            && self.bottom.is_finite()
            && self.left.is_finite()
            && self.top >= 0.0
            && self.right >= 0.0
            && self.bottom >= 0.0
            && self.left >= 0.0
    }
}

/// Physical and logical geometry metrics of a host view (Blueprint §3.2 & §9.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewMetrics {
    /// Physical framebuffer dimensions `[width, height]` in device pixels.
    pub physical_size: [u32; 2],
    /// Device pixel ratio (`physical / logical`), strictly finite and `> 0.0`.
    pub device_pixel_ratio: f32,
    /// Permanent system UI encroachments (status bar, notch, home indicator) in logical pixels.
    pub view_padding: Insets,
    /// Temporary window occlusions (e.g. soft keyboard / IME panel) in logical pixels.
    pub view_insets: Insets,
    /// Edge zones reserved for OS gestures (e.g. Android back swipe) in logical pixels.
    pub system_gesture_insets: Insets,
}

impl ViewMetrics {
    /// Creates metrics with zero insets for the given physical pixel size and DPR.
    #[inline]
    pub const fn new(physical_size: [u32; 2], device_pixel_ratio: f32) -> Self {
        Self {
            physical_size,
            device_pixel_ratio,
            view_padding: Insets::ZERO,
            view_insets: Insets::ZERO,
            system_gesture_insets: Insets::ZERO,
        }
    }

    /// Validates that dimensions, DPR, and all insets are finite and strictly within domain.
    pub fn validate(&self) -> Result<(), HostError> {
        if self.physical_size[0] == 0 || self.physical_size[1] == 0 {
            return Err(HostError::InvalidConfig(
                "ViewMetrics::physical_size width and height must be > 0",
            ));
        }
        if !self.device_pixel_ratio.is_finite() || self.device_pixel_ratio <= 0.0 {
            return Err(HostError::InvalidConfig(
                "ViewMetrics::device_pixel_ratio must be finite and > 0.0",
            ));
        }
        let logical = self.logical_size();
        if !logical[0].is_finite()
            || !logical[1].is_finite()
            || logical[0] <= 0.0
            || logical[1] <= 0.0
        {
            return Err(HostError::InvalidConfig(
                "ViewMetrics logical size must be finite and > 0.0",
            ));
        }
        if !self.view_padding.is_valid()
            || !self.view_insets.is_valid()
            || !self.system_gesture_insets.is_valid()
        {
            return Err(HostError::InvalidConfig(
                "ViewMetrics insets must be finite and >= 0.0",
            ));
        }
        Ok(())
    }

    /// Returns logical viewport dimensions `[width, height]` derived from `physical_size / dpr`.
    #[inline]
    pub fn logical_size(&self) -> [f32; 2] {
        [
            self.physical_size[0] as f32 / self.device_pixel_ratio,
            self.physical_size[1] as f32 / self.device_pixel_ratio,
        ]
    }

    /// Returns logical viewport dimensions as native `skia_safe::Size`.
    #[inline]
    pub fn logical_sk_size(&self) -> sk::Size {
        let [w, h] = self.logical_size();
        sk::Size::new(w, h)
    }

    /// Returns effective SafeArea padding `max(view_padding - view_insets, 0.0)`.
    #[inline]
    pub fn effective_padding(&self) -> Insets {
        Insets::effective_padding(self.view_padding, self.view_insets)
    }
}

/// System color scheme polarity reported by the host environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Brightness {
    /// Light appearance.
    Light,
    /// Dark appearance.
    Dark,
}

/// Host accessibility and environment preferences (Blueprint §9.1).
///
/// Unsupported settings on a platform MUST remain `None` — never synthesize `Some(false)` or
/// `Some(1.0)`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlatformSettings {
    /// System light/dark appearance, or `None` if unavailable.
    pub brightness: Option<Brightness>,
    /// System reduce-transparency accessibility preference, or `None` if unsupported.
    pub reduced_transparency: Option<bool>,
    /// System reduce-motion accessibility preference, or `None` if unsupported.
    pub reduced_motion: Option<bool>,
    /// System high-contrast / increase-contrast accessibility preference, or `None` if unsupported.
    pub high_contrast: Option<bool>,
    /// System dynamic text scaling factor (e.g. Android `Configuration.fontScale`, iOS Dynamic
    /// Type multiplier, Web root font scale; strictly finite and `> 0.0`), or `None` if unsupported.
    pub font_scale: Option<f32>,
}

/// Monotonic Vsync timestamp pair for a scheduled frame (Blueprint §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameTiming {
    /// Monotonic timestamp (nanoseconds) when this frame tick began.
    pub frame_time_ns: u64,
    /// Target presentation timestamp (nanoseconds) for the next scanout.
    pub target_time_ns: u64,
}

impl FrameTiming {
    /// Returns the target frame budget in milliseconds when `target_time_ns > frame_time_ns`.
    #[inline]
    pub fn budget_ms(&self) -> Option<f32> {
        self.target_time_ns
            .checked_sub(self.frame_time_ns)
            .filter(|&ns| ns > 0)
            .map(|ns| (ns as f64 / 1_000_000.0) as f32)
    }
}

/// Generational view handle that rejects stale platform callbacks after destroy/recreate
/// (Blueprint §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewToken {
    /// Target viewport identifier inside `UiEngine`.
    pub viewport: ViewportId,
    /// Strictly increasing view lifetime generation.
    pub generation: u64,
}

impl ViewToken {
    /// Constructs a new `ViewToken`.
    #[inline]
    pub const fn new(viewport: ViewportId, generation: u64) -> Self {
        Self {
            viewport,
            generation,
        }
    }

    /// Validates that `other` matches this active view token, otherwise returns `StaleView`.
    #[inline]
    pub fn validate(self, expected: Self) -> Result<(), HostError> {
        if self == expected {
            Ok(())
        } else {
            Err(HostError::StaleView(self))
        }
    }

    /// Converts this host view token into a `lim-input` [`lim_input::InputViewToken`].
    #[inline]
    pub const fn to_input_view_token(self) -> lim_input::InputViewToken {
        lim_input::InputViewToken::new(self.viewport.0, self.generation)
    }
}

/// Per-frame host diagnostics returned by [`crate::FramePump::draw_frame`] (Blueprint §15.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HostFrameStats {
    /// Logical-coordinate damage reported by `PreparedFrame::logical_damage`.
    pub logical_damage: Damage,
    /// Whether the actual surface replay used `RepaintRegion::Full`.
    pub repaint_full: bool,
    /// Whether replay & present were skipped because damage and repair region were empty.
    pub skipped_empty: bool,
    /// Total device-pixel area covered by the replay region (`0` when `skipped_empty`).
    pub repaint_area_px: u64,
    /// Current surface generation from [`crate::DamageHistory`].
    pub surface_generation: u64,
    /// Current successful present serial from [`crate::DamageHistory`].
    pub present_serial: u64,
    /// Underlying `lim-ui-core` paint stats when replay executed, or `None` when skipped.
    pub paint_stats: Option<PaintStats>,
}

/// Requested screen orientation lock policy for mobile/tablet hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OrientationLock {
    /// Follow sensor/system orientation automatically.
    #[default]
    Auto,
    /// Lock to portrait orientation.
    Portrait,
    /// Lock to landscape orientation.
    Landscape,
}

/// Asynchronous window / power / orientation command returned by [`HostApp::take_window_commands`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostWindowCommand {
    /// Request entering or exiting fullscreen (`idempotent`: never toggles against target state).
    SetFullscreen {
        /// Monotonic request identifier correlated with [`WindowCommandOutcome`].
        request_id: u64,
        /// Target fullscreen state.
        enabled: bool,
    },
    /// Request acquiring or releasing an OS display wake-lock / idle-sleep prevention token.
    SetKeepAwake {
        /// Monotonic request identifier.
        request_id: u64,
        /// Whether display sleep should be inhibited.
        enabled: bool,
    },
    /// Request locking or unlocking screen orientation.
    SetOrientation {
        /// Monotonic request identifier.
        request_id: u64,
        /// Target orientation policy.
        lock: OrientationLock,
    },
}

/// Authoritative snapshot distinguishing requested vs actual host window/power/orientation states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowStateSnapshot {
    /// Whether fullscreen was last requested by the app.
    pub fullscreen_requested: bool,
    /// Actual OS fullscreen state.
    pub fullscreen_actual: bool,
    /// Whether display wake-lock was last requested by the app.
    pub keep_awake_requested: bool,
    /// Actual active wake-lock state (becomes `false` if browser WakeLock is passively revoked).
    pub keep_awake_actual: bool,
    /// Last orientation lock requested by the app.
    pub orientation_requested: OrientationLock,
    /// Actual active orientation lock.
    pub orientation_actual: OrientationLock,
}

/// Asynchronous result of applying a [`HostWindowCommand`] on the platform shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCommandOutcome {
    /// Correlated command request ID.
    pub request_id: u64,
    /// `true` if the platform accepted/applied the command; `false` if rejected or unsupported.
    pub accepted: bool,
    /// Optional rejection or platform diagnostic message.
    pub reason: Option<String>,
}

/// Predictive back gesture progression (Android 14+ `OnBackPressedCallback`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PredictiveBackPhase {
    /// User initiated edge back gesture.
    Begin,
    /// Back gesture progress updated in `[0.0, 1.0]`.
    Progress(f32),
    /// User cancelled the back gesture.
    Cancel,
    /// User committed the back gesture.
    Commit,
}

/// Normalized host lifecycle, input, and environment event delivered to [`HostApp::on_event`].
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    /// Window or surface size / DPR metrics changed.
    MetricsChanged(ViewMetrics),
    /// Platform environment/accessibility settings changed.
    PlatformSettingsChanged(PlatformSettings),
    /// Normalized native pointer event (mouse, touch, stylus, scroll, trackpad gesture).
    Pointer(lim_input::PointerEvent),
    /// Normalized hardware keyboard event with USB HID physical + logical key identity.
    Key(lim_input::KeyEvent),
    /// Generational native IME event (editing state sync, submit action, edit command, close).
    Ime(lim_input::ImeEvent),
    /// Event emitted back from the OS native text context menu.
    TextMenu(TextMenuEvent),
    /// Accessibility action dispatched from OS assistive technology (VoiceOver, TalkBack, ARIA).
    #[cfg(feature = "a11y")]
    A11yAction(lim_a11y::accesskit::ActionRequest),
    /// Authoritative window/fullscreen/wake-lock/orientation state changed (including passive
    /// OS changes such as user pressing Escape out of fullscreen or browser releasing WakeLock).
    WindowStateChanged(WindowStateSnapshot),
    /// Async acceptance or rejection outcome for a prior [`HostWindowCommand`].
    WindowCommandResult(WindowCommandOutcome),
    /// Platform back navigation was requested (e.g. Android back button/gesture when app owns back).
    BackRequested,
    /// Predictive back gesture progress (Android 14+).
    PredictiveBack(PredictiveBackPhase),
    /// Window gained (`true`) or lost (`false`) keyboard focus.
    Focused(bool),
    /// Window became occluded/minimized (`true`) or visible again (`false`).
    Occluded(bool),
    /// Native window close was requested.
    CloseRequested,
    /// Render surface was lost/recreated while GPU context stayed alive.
    SurfaceLost {
        /// New surface generation after reset.
        surface_generation: u64,
    },
    /// Underlying GPU context/device was lost and rebuilt.
    GpuContextLost {
        /// New host GPU context generation.
        gpu_generation: u64,
    },
}

/// Result returned by [`HostApp::on_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EventResult {
    /// Whether the event was consumed (for [`HostEvent::Key`], prevents macOS
    /// `interpretKeyEvents:` IME fallback).
    pub handled: bool,
    /// Whether the host should schedule a redraw.
    pub needs_redraw: bool,
}

impl EventResult {
    /// Event ignored; no redraw needed.
    pub const IGNORED: Self = Self {
        handled: false,
        needs_redraw: false,
    };
    /// Event not exclusively consumed, but requires a redraw.
    pub const REDRAW: Self = Self {
        handled: false,
        needs_redraw: true,
    };
    /// Event consumed; no redraw needed.
    pub const HANDLED: Self = Self {
        handled: true,
        needs_redraw: false,
    };
    /// Event consumed and requires a redraw.
    pub const HANDLED_REDRAW: Self = Self {
        handled: true,
        needs_redraw: true,
    };
}

/// Bidirectional connection-scoped IME command returned by [`HostApp::take_ime_commands`] and
/// applied to the native platform text input bridge (macOS `NSTextInputClient`, Android
/// `InputConnection`, Web `<textarea>`).
#[derive(Debug, Clone, PartialEq)]
pub enum HostImeCommand {
    /// Opens (or supersedes) an active native IME session with configuration, initial UTF-16
    /// mirror state, and optional caret/composing geometry for candidate window placement.
    Open {
        /// Generational IME connection ID identifying this editing session.
        connection: lim_input::ImeConnectionId,
        /// Input content kind, submit action, obscure, multiline, and autocorrect hints.
        config: lim_input::ImeConfig,
        /// Initial authoritative UTF-16 text, selection, and composing range snapshot.
        state: lim_input::ImeState,
        /// Optional initial editable caret/composing geometry in view-local logical coordinates.
        geometry: Option<lim_input::ImeGeometry>,
    },
    /// Synchronizes the application's authoritative editing state into the active native IME
    /// session mirror if `connection` matches the currently open connection.
    SetState {
        /// Target IME connection ID.
        connection: lim_input::ImeConnectionId,
        /// Authoritative UTF-16 text, selection, and composing range snapshot.
        state: lim_input::ImeState,
    },
    /// Updates caret and composing geometry so the native OS positions candidate popups accurately
    /// if `connection` matches the currently open connection.
    SetGeometry {
        /// Target IME connection ID.
        connection: lim_input::ImeConnectionId,
        /// Updated caret and optional composing geometry with view transform.
        geometry: lim_input::ImeGeometry,
    },
    /// Closes the active native IME session and discards any active marked text if `connection`
    /// matches the currently open connection.
    Close {
        /// Target IME connection ID.
        connection: lim_input::ImeConnectionId,
    },
}

impl HostImeCommand {
    /// Returns the [`lim_input::ImeConnectionId`] targeted by this command.
    #[inline]
    pub const fn connection(&self) -> lim_input::ImeConnectionId {
        match self {
            Self::Open { connection, .. }
            | Self::SetState { connection, .. }
            | Self::SetGeometry { connection, .. }
            | Self::Close { connection } => *connection,
        }
    }
}

/// Generational token identifying one native OS text context menu presentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextMenuToken(pub u64);

/// Standard editing action triggered by the user from a native OS text context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextMenuAction {
    /// Cut selected text into the system clipboard (editable targets only).
    Cut,
    /// Copy selected text into the system clipboard.
    Copy,
    /// Paste clipboard text at the caret / over selection (editable targets only).
    Paste,
    /// Select all text in the active target.
    SelectAll,
}

/// Bitmask of actions permitted for a native OS text context menu presentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextMenuActions(pub u32);

impl TextMenuActions {
    /// Empty action mask permitting no menu items.
    pub const NONE: Self = Self(0);
    /// Permit cutting selected text (editable targets only).
    pub const CUT: Self = Self(1 << 0);
    /// Permit copying selected text.
    pub const COPY: Self = Self(1 << 1);
    /// Permit pasting clipboard text (editable targets only).
    pub const PASTE: Self = Self(1 << 2);
    /// Permit selecting all text in the active target.
    pub const SELECT_ALL: Self = Self(1 << 3);
    /// Permit invoking the OS share sheet on the selected text.
    pub const SHARE: Self = Self(1 << 4);
    /// Permit platform text-processing extensions (Android `ACTION_PROCESS_TEXT` such as XiaoAi
    /// Search/Translate, macOS Look Up/Services).
    pub const PROCESS_TEXT: Self = Self(1 << 5);

    /// Returns `true` if all bits in `flag` are set in `self`.
    #[inline]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Returns the bitwise union of `self` and `other`.
    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` if no action bits are set.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Request payload to display the platform's native text context menu.
#[derive(Debug, Clone, PartialEq)]
pub struct TextMenuRequest {
    /// Generational menu token (must be `> 0`) correlating callbacks and rejecting stale events.
    pub token: TextMenuToken,
    /// Selection bounding rectangle in view-local logical pixels (top-left origin).
    pub anchor_rect: lim_input::InputRect,
    /// Currently selected UTF-8 text (used by OS Share, Android `ACTION_PROCESS_TEXT`, macOS Look Up).
    pub selected_text: String,
    /// Whether the target text is editable (`false` for read-only selectable prose).
    pub editable: bool,
    /// Permitted actions bitmask.
    pub actions: TextMenuActions,
}

impl TextMenuRequest {
    /// Validates that `token` is non-zero and `anchor_rect` is finite with non-negative size.
    pub fn validate(&self) -> Result<(), HostError> {
        if self.token.0 == 0 {
            return Err(HostError::InvalidConfig(
                "TextMenuRequest::token must be > 0",
            ));
        }
        if !self.anchor_rect.is_valid() {
            return Err(HostError::InvalidConfig(
                "TextMenuRequest::anchor_rect must be finite with non-negative width and height",
            ));
        }
        Ok(())
    }
}

/// Bidirectional native OS text context menu command returned by [`HostApp::take_text_menu_commands`].
#[derive(Debug, Clone, PartialEq)]
pub enum HostTextMenuCommand {
    /// Show (or replace) the OS native text context menu anchored to `anchor_rect`.
    Show(TextMenuRequest),
    /// Update the anchor rectangle of an already visible menu (e.g. during scroll/relayout).
    UpdateAnchor {
        /// Token of the currently visible menu.
        token: TextMenuToken,
        /// Updated selection bounding rect in view-local logical pixels (top-left origin).
        anchor_rect: lim_input::InputRect,
    },
    /// Dismiss the currently visible native text context menu if `token` matches (or `token.0 == 0` for any).
    Hide {
        /// Token of the menu to dismiss (`TextMenuToken(0)` dismisses any open menu).
        token: TextMenuToken,
    },
}

impl HostTextMenuCommand {
    /// Returns the [`TextMenuToken`] targeted by this command.
    #[inline]
    pub const fn token(&self) -> TextMenuToken {
        match self {
            Self::Show(req) => req.token,
            Self::UpdateAnchor { token, .. } | Self::Hide { token } => *token,
        }
    }
}

/// Events emitted back from the OS native text context menu into [`HostApp::on_event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextMenuEvent {
    /// User chose a standard Cut / Copy / Paste / SelectAll item in the native menu.
    Action {
        /// Token of the menu presentation.
        token: TextMenuToken,
        /// Triggered standard action.
        action: TextMenuAction,
    },
    /// User invoked a platform text-processing extension (e.g. Android `ACTION_PROCESS_TEXT`
    /// translator) that returned replacement text for an editable selection.
    ReplaceSelection {
        /// Token of the menu presentation.
        token: TextMenuToken,
        /// Replacement UTF-8 text.
        text: String,
    },
    /// Native menu was dismissed without choosing a standard action.
    Dismissed {
        /// Token of the dismissed menu presentation.
        token: TextMenuToken,
    },
}

/// Native pointer cursor shape requested by a [`HostApp`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HostCursor {
    /// Platform default arrow cursor.
    #[default]
    Default,
    /// Text-editing I-beam cursor.
    IBeam,
    /// Interactive pointing-hand cursor.
    Pointer,
}

/// Configuration for creating a native host window and binding it to a `UiEngine` viewport.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowConfig {
    /// Native window title.
    pub title: String,
    /// Initial logical window dimensions `[width, height]`.
    pub logical_size: [u32; 2],
    /// Whether the window can be resized by the user.
    pub resizable: bool,
    /// Whether the window surface allows transparency.
    pub transparent: bool,
    /// Target `ViewportId` created inside `UiEngine`.
    pub viewport: ViewportId,
    /// Target frame rate used for [`crate::FrameBudgetMonitor`] (e.g. `60.0` or `120.0`).
    pub target_fps: f32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: String::from("LIM"),
            logical_size: [1280, 800],
            resizable: true,
            transparent: false,
            viewport: ViewportId(0),
            target_fps: 60.0,
        }
    }
}

impl WindowConfig {
    /// Validates window configuration parameters.
    pub fn validate(&self) -> Result<(), HostError> {
        if self.logical_size[0] == 0 || self.logical_size[1] == 0 {
            return Err(HostError::InvalidConfig(
                "WindowConfig::logical_size width and height must be > 0",
            ));
        }
        if !self.target_fps.is_finite() || self.target_fps <= 0.0 {
            return Err(HostError::InvalidConfig(
                "WindowConfig::target_fps must be finite and > 0.0",
            ));
        }
        Ok(())
    }
}

/// Application callback interface driven on the single UI/Engine owner thread (Blueprint §3.3).
pub trait HostApp {
    /// Called once after the native view, GPU context, and viewport are ready.
    fn on_init(
        &mut self,
        engine: &mut UiEngine,
        view: ViewToken,
        metrics: &ViewMetrics,
        settings: &PlatformSettings,
    ) -> Result<(), HostError>;

    /// Called whenever physical size, DPR, or insets change.
    ///
    /// Default implementation synchronizes the `UiEngine` viewport size and DPR.
    fn on_metrics_changed(
        &mut self,
        engine: &mut UiEngine,
        view: ViewToken,
        metrics: &ViewMetrics,
    ) -> Result<(), HostError> {
        engine.set_viewport_size(
            view.viewport,
            metrics.logical_sk_size(),
            metrics.device_pixel_ratio,
        )?;
        Ok(())
    }

    /// Called whenever OS brightness, reduced transparency, or reduced motion changes.
    fn on_platform_settings_changed(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _settings: &PlatformSettings,
    ) -> Result<(), HostError> {
        Ok(())
    }

    /// Called for each normalized host event.
    ///
    /// Returns [`EventResult`] indicating whether the event was consumed (preventing macOS
    /// `interpretKeyEvents:` IME fallback for [`HostEvent::Key`]) and whether a redraw is needed.
    fn on_event(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _event: HostEvent,
    ) -> Result<EventResult, HostError> {
        Ok(EventResult::IGNORED)
    }

    /// Returns pending platform IME commands (open, sync state, anchor caret geometry, close)
    /// to apply to the native OS text input bridge (e.g. macOS `NSTextInputClient`).
    fn take_ime_commands(&mut self) -> Vec<HostImeCommand> {
        Vec::new()
    }

    /// Returns pending native OS text context menu commands (show, update anchor, hide)
    /// to present via the platform host (e.g. macOS `NSMenu`, Android `ActionMode`).
    fn take_text_menu_commands(&mut self) -> Vec<HostTextMenuCommand> {
        Vec::new()
    }

    /// Returns pending asynchronous window/fullscreen/wake-lock/orientation commands.
    fn take_window_commands(&mut self) -> Vec<HostWindowCommand> {
        Vec::new()
    }

    /// Publishes whether this application currently intercepts platform back navigation (used by
    /// Android UI thread `OnBackPressedCallback.setEnabled(...)` without blocking the UI thread).
    fn owns_back_navigation(&self) -> bool {
        false
    }

    /// Called synchronously when OS assistive technology first queries the view's accessibility
    /// tree. Returns the initial full [`lim_a11y::accesskit::TreeUpdate`] when supported.
    #[cfg(feature = "a11y")]
    fn on_a11y_activate(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
    ) -> Result<Option<lim_a11y::accesskit::TreeUpdate>, HostError> {
        Ok(None)
    }

    /// Called after input dispatch or rendering when OS assistive technology is active to pull
    /// any incremental [`lim_a11y::accesskit::TreeUpdate`].
    #[cfg(feature = "a11y")]
    fn take_a11y_update(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
    ) -> Result<Option<lim_a11y::accesskit::TreeUpdate>, HostError> {
        Ok(None)
    }

    /// Called when the host binds a generation-scoped [`HostWakeup`] handle to `view`.
    ///
    /// Applications may clone `wakeup` into background worker pools (image decode, fetch, storage,
    /// filesystem, media codecs) so completions wake an idle host without continuous 120Hz polling.
    fn on_wakeup_attached(&mut self, _view: ViewToken, _wakeup: HostWakeup) {}

    /// Called on the UI owner thread with an **unclamped** absolute monotonic timestamp (`now_ns`)
    /// to process ready asynchronous completions and due timers **without** acquiring a GPU
    /// drawable.
    ///
    /// Returns `Ok(true)` if UI state changed and the host should schedule a redraw, or `Ok(false)`
    /// when only non-visual work completed.
    fn on_async_tick(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _now_ns: u64,
    ) -> Result<bool, HostError> {
        Ok(false)
    }

    /// Called right before `prepare_frame` on each rendered tick to advance animations/slots.
    fn on_frame(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _timing: FrameTiming,
    ) -> Result<(), HostError> {
        Ok(())
    }

    /// Called on the GPU owner thread with a narrowly scoped [`GpuImportContext`] immediately
    /// before `prepare_frame` when a frame is about to render.
    ///
    /// Allows application assembly to execute external hardware texture imports (e.g. `lim-codecs`
    /// Route B blits) while keeping `lim-host` completely decoupled from media plugins and
    /// preventing script code from retaining GPU borrows.
    fn on_gpu_import(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _gpu: &mut GpuImportContext<'_>,
    ) -> Result<(), HostError> {
        Ok(())
    }

    /// Returns `true` when the app has active animations/video/scroll physics and needs the host
    /// to schedule the next vsync frame continuously. Defaults to `false` (idle-wait).
    fn wants_continuous_redraw(&self) -> bool {
        false
    }

    /// Returns the full 4-concept scheduling hint separating continuous GPU animation, ready
    /// non-visual async completions, and the earliest future monotonic deadline.
    ///
    /// Defaults to forwarding [`Self::wants_continuous_redraw`].
    fn schedule_hint(&self) -> HostScheduleHint {
        HostScheduleHint {
            continuous_redraw: self.wants_continuous_redraw(),
            has_ready_work: false,
            next_deadline_ns: None,
        }
    }

    /// Native pointer cursor shape currently requested by the app. Defaults to
    /// [`HostCursor::Default`].
    fn cursor(&self) -> HostCursor {
        HostCursor::Default
    }

    /// Explicit background clear color passed to `PreparedFrame::replay_frame` via
    /// `Background::Clear` (Blueprint §15.4).
    fn background(&self) -> sk::Color4f {
        sk::Color4f::new(0.0, 0.0, 0.0, 1.0)
    }

    /// Called after GPU context loss has invalidated `UiEngine` GPU resources and the host has
    /// rebuilt its GPU context/surfaces.
    fn on_gpu_context_lost(
        &mut self,
        _engine: &mut UiEngine,
        _view: ViewToken,
        _gpu_generation: u64,
    ) -> Result<(), HostError> {
        Ok(())
    }
}
