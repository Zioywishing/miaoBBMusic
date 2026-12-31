//! Typed interaction intents, pointer context, capability masks, engine/a11y access traits,
//! and application callback sink.

#![forbid(unsafe_code)]

use std::cell::RefCell;

use lim_a11y::{A11yTree, ResolvedA11yAction};
use lim_host::TextMenuEvent;
use lim_input::{ImeState, KeyEvent, PointerKind, PointerPhase};
use lim_ui_core::{EngineError, NodeId, UiEngine};

/// Explicit failure returned by [`crate::AppInteraction`] operations.
#[derive(Debug)]
pub enum InteractionError<E = String> {
    /// Underlying `lim-ui-core` engine failure.
    Engine(EngineError),
    /// Gesture, scroll, input, or accessibility plugin failure.
    Plugin(String),
    /// Failure returned by the application's [`InteractionSink`] or [`EngineAccess`].
    Sink(E),
}

impl<E: std::fmt::Display> std::fmt::Display for InteractionError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Engine(e) => write!(f, "interaction engine error: {e}"),
            Self::Plugin(msg) => write!(f, "interaction plugin error: {msg}"),
            Self::Sink(e) => write!(f, "interaction sink error: {e}"),
        }
    }
}

impl<E: std::fmt::Debug + std::fmt::Display> std::error::Error for InteractionError<E> {}

impl<E> From<EngineError> for InteractionError<E> {
    fn from(value: EngineError) -> Self {
        Self::Engine(value)
    }
}

/// Scoped mutable access to [`UiEngine`].
///
/// Guarantees [`crate::AppInteraction`] releases every [`UiEngine`] and `SpatialSnapshot` borrow
/// before invoking any [`InteractionSink`] callback (strictly upholding `AGENTS.md` §4.3).
pub trait EngineAccess {
    /// Error type returned when engine access fails (e.g. re-entrant borrow).
    type Error;

    /// Borrows [`UiEngine`] mutably for the duration of `f`.
    fn with_engine<R>(
        &self,
        f: impl FnOnce(&mut UiEngine) -> Result<R, EngineError>,
    ) -> Result<R, Self::Error>;
}

impl EngineAccess for RefCell<UiEngine> {
    type Error = EngineError;

    fn with_engine<R>(
        &self,
        f: impl FnOnce(&mut UiEngine) -> Result<R, EngineError>,
    ) -> Result<R, Self::Error> {
        let mut eng = self.borrow_mut();
        f(&mut eng)
    }
}

/// Scoped access to the shared [`A11yTree`] without requiring a wrapper crate.
pub trait A11yTreeAccess {
    /// Borrows [`A11yTree`] immutably for the duration of `f`.
    fn with_a11y_tree<R>(&self, f: impl FnOnce(&A11yTree) -> R) -> R;

    /// Borrows [`A11yTree`] mutably for the duration of `f`.
    fn with_a11y_tree_mut<R>(&self, f: impl FnOnce(&mut A11yTree) -> R) -> R;
}

impl A11yTreeAccess for RefCell<A11yTree> {
    fn with_a11y_tree<R>(&self, f: impl FnOnce(&A11yTree) -> R) -> R {
        f(&self.borrow())
    }

    fn with_a11y_tree_mut<R>(&self, f: impl FnOnce(&mut A11yTree) -> R) -> R {
        f(&mut self.borrow_mut())
    }
}

/// Logical phase of a custom registered drag-target gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPhase {
    /// Pointer pressed on the drag target.
    Down,
    /// Pointer moved while dragging the target.
    Move,
    /// Pointer lifted cleanly from the drag target.
    Up,
    /// Drag was cancelled (e.g. OS cancel, router cancel, or target unmapped).
    Cancel,
}

impl DragPhase {
    /// Stable lowercase wire name for script bridges.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Move => "move",
            Self::Up => "up",
            Self::Cancel => "cancel",
        }
    }
}

/// Preferred gesture arbitration axis for a registered custom drag target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DragAxis {
    /// Claims drags along any direction (default).
    #[default]
    Any,
    /// Claims primarily horizontal drags, allowing vertical gestures to defer to scrolling.
    Horizontal,
    /// Claims primarily vertical drags, allowing horizontal gestures to defer to scrolling.
    Vertical,
}

impl DragAxis {
    /// Stable lowercase wire name for script bridges.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// Normalized pointer device label shared across semantic, drag, text-selection, and passive
/// pointer intents (`"mouse"`, `"touch"`, or `"stylus"`).
#[inline]
#[must_use]
pub const fn pointer_kind_to_device_str(kind: PointerKind) -> &'static str {
    match kind {
        PointerKind::Touch => "touch",
        PointerKind::Stylus | PointerKind::InvertedStylus => "stylus",
        PointerKind::Mouse | PointerKind::Trackpad | PointerKind::Unknown => "mouse",
    }
}

/// Stable camelCase wire name for [`PointerPhase`].
#[inline]
#[must_use]
pub const fn pointer_phase_to_str(phase: PointerPhase) -> &'static str {
    match phase {
        PointerPhase::Down => "down",
        PointerPhase::Move => "move",
        PointerPhase::Up => "up",
        PointerPhase::Cancel => "cancel",
        PointerPhase::Hover => "hover",
        PointerPhase::Add => "add",
        PointerPhase::Remove => "remove",
        PointerPhase::PanZoomStart => "panZoomStart",
        PointerPhase::PanZoomUpdate => "panZoomUpdate",
        PointerPhase::PanZoomEnd => "panZoomEnd",
    }
}

/// Unified normalized pointer context carried by semantic and passive interaction intents.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerDetail {
    /// Normalized pointer contact sequence ID (`PointerEvent::pointer`).
    pub pointer_id: u64,
    /// Originating pointer device kind (`Mouse`, `Touch`, `Stylus`, etc.).
    pub kind: PointerKind,
    /// Pointer lifecycle phase (`Down`, `Move`, `Up`, `Cancel`, `Hover`, `Remove`, ...).
    pub phase: PointerPhase,
    /// Current pointer coordinates in logical viewport space `[x, y]`.
    pub viewport_pos: [f32; 2],
    /// Initial contact coordinates in logical viewport space `[x, y]` for pressed sequences.
    pub down_pos: Option<[f32; 2]>,
    /// Pointer coordinates mapped into the owning receiving node's local space, when available.
    pub local_pos: Option<[f32; 2]>,
    /// Monotonic event timestamp in nanoseconds.
    pub timestamp_ns: u64,
    /// Whether Shift was held at dispatch time.
    pub shift: bool,
    /// Whether this event originated from a secondary button (e.g. right mouse button).
    pub secondary: bool,
}

impl PointerDetail {
    /// Stable lowercase device name (`"touch"`, `"stylus"`, or `"mouse"`).
    #[inline]
    #[must_use]
    pub const fn device_str(&self) -> &'static str {
        pointer_kind_to_device_str(self.kind)
    }

    /// Stable wire name for `self.phase`.
    #[inline]
    #[must_use]
    pub const fn phase_str(&self) -> &'static str {
        pointer_phase_to_str(self.phase)
    }

    /// Monotonic event timestamp converted to seconds.
    #[inline]
    #[must_use]
    pub fn timestamp_secs(&self) -> f64 {
        (self.timestamp_ns as f64) / 1_000_000_000.0
    }

    /// Returns a copy of `self` with `local_pos` replaced.
    #[inline]
    #[must_use]
    pub const fn with_local_pos(mut self, local_pos: Option<[f32; 2]>) -> Self {
        self.local_pos = local_pos;
        self
    }
}

/// Reason a tactile press interaction changed state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressEndReason {
    /// Initial pointer press down.
    Down,
    /// Clean pointer release within click/press slop.
    Up,
    /// Pointer drifted past the click/press slop threshold.
    Slop,
    /// Enclosing scroll container claimed the touch gesture.
    Scroll,
    /// OS pointer cancel, focus loss, long-press takeover, or explicit cancel.
    Cancel,
    /// Pressed target node was removed or exited the visual plan mid-gesture.
    TargetLost,
}

impl PressEndReason {
    /// Stable camelCase wire name for script bridges.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::Slop => "slop",
            Self::Scroll => "scroll",
            Self::Cancel => "cancel",
            Self::TargetLost => "targetLost",
        }
    }
}

/// 3-bit subscription mask gating passive [`InteractionIntent::Pointer`] emissions in Rust.
///
/// When [`Self::NONE`] (the default), passive pointer observation incurs **zero** sink callbacks
/// and zero script VM crossings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointerObservationMask(u8);

impl PointerObservationMask {
    /// No passive pointer callbacks.
    pub const NONE: Self = Self(0);
    /// Subscribe to physical contact lifecycle transitions (`Down`, `Up`, `Cancel`).
    pub const CONTACT: Self = Self(1 << 0);
    /// Subscribe to active pressed `Move` updates.
    pub const MOVE: Self = Self(1 << 1);
    /// Subscribe to unpressed `Hover` and viewport `Remove` updates.
    pub const HOVER: Self = Self(1 << 2);
    /// Subscribe to all passive pointer phases (`CONTACT | MOVE | HOVER`).
    pub const ALL: Self = Self(Self::CONTACT.0 | Self::MOVE.0 | Self::HOVER.0);

    /// Creates a mask from raw wire bits, masking off unknown bits.
    #[inline]
    #[must_use]
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// Raw bit representation.
    #[inline]
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` when no passive pointer channels are subscribed.
    #[inline]
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if all bits in `flag` are present in `self`.
    #[inline]
    #[must_use]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Returns the bitwise union of `self` and `other`.
    #[inline]
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Static per-node interaction capabilities mirrored from widget/application registrations into
/// Rust so hit-target resolution, local coordinate projection, and zero-callback gating run
/// natively without per-event script probing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NodeInteractionCapabilities(u8);

impl NodeInteractionCapabilities {
    /// No interactive capabilities registered on this node.
    pub const NONE: Self = Self(0);
    /// Node handles semantic clicks (`onClick`).
    pub const CLICK: Self = Self(1 << 0);
    /// Node handles tactile press transitions (`onPressChange`).
    pub const PRESS: Self = Self(1 << 1);
    /// Node handles click-compatible pressed move updates (`onPressMove`).
    pub const PRESS_MOVE: Self = Self(1 << 2);
    /// Node opts in to tactile press feedback on touch down even inside a scroll container.
    pub const PRESS_IN_SCROLL: Self = Self(1 << 3);
    /// Node handles hover enter/leave transitions (`onHoverChange`).
    pub const HOVER: Self = Self(1 << 4);
    /// Node claims exclusive drag gestures (`onDrag` / `onDragEvent`).
    pub const DRAG: Self = Self(1 << 5);
    /// Node handles general-purpose widget long-press (`onLongPress`).
    pub const LONG_PRESS: Self = Self(1 << 6);
    /// Node handles secondary-button context menu invocations (`onContextMenu`).
    pub const CONTEXT_MENU: Self = Self(1 << 7);

    const ALL_BITS: u8 = Self::CLICK.0
        | Self::PRESS.0
        | Self::PRESS_MOVE.0
        | Self::PRESS_IN_SCROLL.0
        | Self::HOVER.0
        | Self::DRAG.0
        | Self::LONG_PRESS.0
        | Self::CONTEXT_MENU.0;

    /// Creates capabilities from raw wire bits, masking off unknown bits.
    #[inline]
    #[must_use]
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Self(bits & Self::ALL_BITS)
    }

    /// Raw bit representation.
    #[inline]
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` when no capabilities are set.
    #[inline]
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if all bits in `flag` are present in `self`.
    #[inline]
    #[must_use]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    /// Returns `true` if any bit in `flag` is present in `self`.
    #[inline]
    #[must_use]
    pub const fn intersects(self, flag: Self) -> bool {
        (self.0 & flag.0) != 0
    }

    /// Returns the bitwise union of `self` and `other`.
    #[inline]
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Inserts `flag` into `self`.
    #[inline]
    pub fn insert(&mut self, flag: Self) {
        self.0 |= flag.0;
    }

    /// Removes `flag` from `self`.
    #[inline]
    pub fn remove(&mut self, flag: Self) {
        self.0 &= !flag.0;
    }
}

/// Semantic gesture kind emitted for registered text-selection targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionGestureKind {
    /// Initial pointer contact on a text target.
    TapDown,
    /// Clean tap lift on a text target (single/double/triple tap count in `tap_count`).
    TapUp,
    /// Selection drag started.
    DragStart,
    /// Selection drag moved by `delta`.
    DragUpdate,
    /// Selection drag finished.
    DragEnd,
    /// Touch long-press won the gesture arena (word selection / ActionMode).
    LongPressStart,
    /// Touch long-press drag update.
    LongPressUpdate,
    /// Touch long-press lifted.
    LongPressEnd,
    /// Desktop secondary (right-click) on a text target.
    SecondaryClick,
    /// Text selection gesture cancelled.
    Cancel,
}

impl SelectionGestureKind {
    /// Stable camelCase wire name for script bridges.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TapDown => "tapDown",
            Self::TapUp => "tapUp",
            Self::DragStart => "dragStart",
            Self::DragUpdate => "dragUpdate",
            Self::DragEnd => "dragEnd",
            Self::LongPressStart => "longPressStart",
            Self::LongPressUpdate => "longPressUpdate",
            Self::LongPressEnd => "longPressEnd",
            Self::SecondaryClick => "secondaryClick",
            Self::Cancel => "cancel",
        }
    }
}

/// Text-selection gesture payload dispatched to [`InteractionSink`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionGestureEvent {
    /// Owning registered text target node.
    pub target: NodeId,
    /// Gesture transition kind.
    pub kind: SelectionGestureKind,
    /// Originating pointer device kind.
    pub device: PointerKind,
    /// Pointer coordinates in logical viewport space `[x, y]`.
    pub viewport_pos: [f32; 2],
    /// Pointer coordinates mapped into `target`'s local space (if mapping succeeded).
    pub local_pos: Option<[f32; 2]>,
    /// Incremental drag delta in logical dp.
    pub delta: [f32; 2],
    /// Consecutive tap count (`1`, `2`, `3`, ...).
    pub tap_count: u32,
    /// Whether Shift was held at dispatch time.
    pub shift: bool,
}

impl SelectionGestureEvent {
    /// Stable lowercase device name (`"touch"`, `"stylus"`, or `"mouse"`).
    #[inline]
    #[must_use]
    pub const fn device_str(&self) -> &'static str {
        pointer_kind_to_device_str(self.device)
    }
}

/// Typed editing / navigation / clipboard command for editable or read-only text targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEditCommand<'a> {
    /// Select all text.
    SelectAll,
    /// Copy selection to clipboard.
    Copy,
    /// Cut selection to clipboard.
    Cut,
    /// Paste UTF-8 text from clipboard.
    Paste(&'a str),
    /// Undo last edit.
    Undo,
    /// Redo last undone edit.
    Redo,
    /// Insert UTF-8 text at caret/selection (e.g. hardware keyboard on Android).
    InsertText(&'a str),
    /// Delete one character / selection backward.
    DeleteBackward,
    /// Delete one character / selection forward.
    DeleteForward,
    /// Delete previous word.
    DeleteWordBackward,
    /// Delete next word.
    DeleteWordForward,
    /// Delete to start of line.
    DeleteToLineStart,
    /// Delete to end of line.
    DeleteToLineEnd,
    /// Move caret left (optionally extending selection).
    MoveLeft {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret right (optionally extending selection).
    MoveRight {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret one word left.
    MoveWordLeft {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret one word right.
    MoveWordRight {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret to line start.
    MoveLineStart {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret to line end.
    MoveLineEnd {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret to document start.
    MoveDocStart {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Move caret to document end.
    MoveDocEnd {
        /// Whether Shift selection extension is active.
        select: bool,
    },
    /// Submit active editable input (Enter / IME action).
    Submit,
    /// Cancel active editing or read-only selection (Escape).
    Cancel,
    /// Blur active editable input after platform-initiated IME dismissal.
    Blur,
}

impl<'a> TextEditCommand<'a> {
    /// Stable camelCase wire action name for script bridges.
    #[must_use]
    pub const fn as_name(&self) -> &'static str {
        match self {
            Self::SelectAll => "selectAll",
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::Paste(_) => "paste",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::InsertText(_) => "insertText",
            Self::DeleteBackward => "deleteBackward",
            Self::DeleteForward => "deleteForward",
            Self::DeleteWordBackward => "deleteWordBackward",
            Self::DeleteWordForward => "deleteWordForward",
            Self::DeleteToLineStart => "deleteToLineStart",
            Self::DeleteToLineEnd => "deleteToLineEnd",
            Self::MoveLeft { .. } => "moveLeft",
            Self::MoveRight { .. } => "moveRight",
            Self::MoveWordLeft { .. } => "moveWordLeft",
            Self::MoveWordRight { .. } => "moveWordRight",
            Self::MoveLineStart { .. } => "moveLineStart",
            Self::MoveLineEnd { .. } => "moveLineEnd",
            Self::MoveDocStart { .. } => "moveDocStart",
            Self::MoveDocEnd { .. } => "moveDocEnd",
            Self::Submit => "submit",
            Self::Cancel => "cancel",
            Self::Blur => "blur",
        }
    }

    /// Returns `Some(select)` for movement commands that carry a selection-extension flag.
    #[must_use]
    pub const fn select_flag(&self) -> Option<bool> {
        match self {
            Self::MoveLeft { select }
            | Self::MoveRight { select }
            | Self::MoveWordLeft { select }
            | Self::MoveWordRight { select }
            | Self::MoveLineStart { select }
            | Self::MoveLineEnd { select }
            | Self::MoveDocStart { select }
            | Self::MoveDocEnd { select } => Some(*select),
            _ => None,
        }
    }

    /// Returns `Some(text)` for commands carrying an inline UTF-8 text payload.
    #[must_use]
    pub const fn text_payload(&self) -> Option<&'a str> {
        match self {
            Self::Paste(t) | Self::InsertText(t) => Some(t),
            _ => None,
        }
    }
}

/// Typed interaction intent emitted by [`crate::AppInteraction`] to the owning application or
/// script bridge.
#[derive(Debug)]
pub enum InteractionIntent<'a> {
    /// Clean tap/click along `visual_path` (`[deepest, ..., root]`).
    ///
    /// `pointer` is `Some(detail)` for pointer-originated taps (with `local_pos` projected into
    /// `target`'s coordinate space when statically resolved, or `visual_path[0]` otherwise), and
    /// `None` for non-pointer activations (keyboard / assistive technology).
    Click {
        /// Hit visual ancestor path from deepest node to viewport root.
        visual_path: &'a [NodeId],
        /// Statically resolved click-capable receiving node, when capabilities are registered.
        target: Option<NodeId>,
        /// Real pointer context for pointer-originated clicks (`None` for keyboard/a11y).
        pointer: Option<PointerDetail>,
    },
    /// Mouse/stylus hover target path changed (`[]` when pointer leaves).
    Hover {
        /// Hovered visual ancestor path from deepest node to viewport root.
        visual_path: &'a [NodeId],
        /// Current hover pointer context, when triggered by a hover-capable pointer.
        pointer: Option<PointerDetail>,
    },
    /// Interactive tactile press state changed for `pointer_id`.
    Press {
        /// Visual path pressed (`[deepest, ..., root]`; preserved on release when known).
        visual_path: &'a [NodeId],
        /// Statically resolved press-capable receiving node, when capabilities are registered.
        target: Option<NodeId>,
        /// `true` on press down, `false` on release/slop/scroll/cancel/target-loss.
        pressed: bool,
        /// Monotonic pointer identifier.
        pointer_id: u64,
        /// Real pointer context (local coordinates projected into Down-captured target space).
        pointer: Option<PointerDetail>,
        /// Structured reason for this press state transition.
        reason: PressEndReason,
    },
    /// Non-exclusive pointer movement while a click-eligible press is active on `target`.
    ///
    /// Emitted only when `target` explicitly registered [`NodeInteractionCapabilities::PRESS_MOVE`]
    /// and the press has not exceeded slop or yielded to scroll/drag/long-press.
    PressMove {
        /// Owning pressed node registered with `PRESS_MOVE`.
        target: NodeId,
        /// Pointer context with `local_pos` mapped into `target`'s Down-captured coordinate space.
        pointer: PointerDetail,
    },
    /// General-purpose widget long-press fired on `target`.
    ///
    /// Emitted only when `target` explicitly registered [`NodeInteractionCapabilities::LONG_PRESS`].
    LongPress {
        /// Owning node registered with `LONG_PRESS`.
        target: NodeId,
        /// Pointer context at long-press trigger time (`local_pos` mapped into `target`).
        pointer: PointerDetail,
    },
    /// Custom exclusive registered drag-target event.
    Drag {
        /// Owning registered drag target node.
        target: NodeId,
        /// Drag lifecycle phase (`Down`, `Move`, `Up`, `Cancel`).
        phase: DragPhase,
        /// Pointer context (`local_pos` is `Some` when mapped into `target`, `None` when unmapped).
        pointer: PointerDetail,
    },
    /// Text selection gesture event for a registered editable or read-only text target.
    SelectionGesture(SelectionGestureEvent),
    /// Directed edge auto-scroll tick for the single active dragging text input.
    AutoScrollTick {
        /// Owning text input node.
        target: NodeId,
        /// Frame horizontal/vertical displacement in logical dp.
        delta_px: f32,
        /// Clamped frame delta time in seconds.
        dt_secs: f32,
    },
    /// Collapsed caret visibility toggled on the 0.53s presentation blink clock.
    CaretBlink {
        /// New caret visibility phase.
        visible: bool,
    },
    /// Platform-originated IME editing state snapshot.
    ImeState(&'a ImeState),
    /// Typed editing / navigation / clipboard / blur command.
    TextEdit(TextEditCommand<'a>),
    /// Native OS text context menu callback event.
    TextMenu(&'a TextMenuEvent),
    /// Request to clear active read-only prose selections (e.g. on outside tap or scroll).
    ClearReadOnlySelections,
    /// Assistive-technology action already resolved against [`A11yTree`].
    A11yAction(&'a ResolvedA11yAction),
    /// Unconsumed hardware keyboard event forwarded for application shortcuts.
    KeyShortcut(&'a KeyEvent),
    /// Passive pointer observation event decoupled from gesture arbitration and hit-testing.
    ///
    /// Strictly gated by [`crate::InteractionRegistry::pointer_observation_mask`]: never emitted
    /// unless the matching phase bit (`CONTACT`, `MOVE`, or `HOVER`) is subscribed.
    Pointer {
        /// Real normalized pointer context (viewport space; never fabricated on Cancel).
        detail: PointerDetail,
        /// Real clamped sample delta time in seconds.
        dt_secs: f32,
        /// Whether any physical pointer contact is currently pressed after this event.
        pressed: bool,
    },
}

/// Application callback interface implemented by pure-Rust apps or thin script bridges.
pub trait InteractionSink {
    /// Application-specific error type.
    type Error;

    /// Dispatches a typed [`InteractionIntent`] after all `UiEngine` / store borrows are released.
    ///
    /// Returns `Ok(true)` if the application consumed the intent.
    fn dispatch(&mut self, intent: InteractionIntent<'_>) -> Result<bool, Self::Error>;

    /// Optional dynamic drag-target resolver along `visual_path` (`[deepest, ..., root]`).
    ///
    /// Prefer [`crate::InteractionRegistry::set_node_capabilities`] or
    /// [`crate::InteractionRegistry::register_drag_target`] at mount time to avoid per-Down script
    /// queries; invoked only when no static node capabilities are registered.
    fn resolve_drag_target(
        &mut self,
        _visual_path: &[NodeId],
    ) -> Result<Option<NodeId>, Self::Error> {
        Ok(None)
    }

    /// Reads current UTF-8 text from the platform clipboard for keyboard `Paste` shortcuts.
    fn read_clipboard_text(&mut self) -> Option<String> {
        None
    }
}
