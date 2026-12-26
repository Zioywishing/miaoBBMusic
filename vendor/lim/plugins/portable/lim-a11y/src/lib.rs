//! Portable, zero-unsafe accessibility tree plugin for LIM backed directly by `accesskit` and
//! `accesskit_consumer`.
//!
//! Design invariants (strictly aligned with `AGENTS.md`):
//! - Zero modifications or reverse dependencies on `lim-ui-core`; reads geometry and visual
//!   topology exclusively through public `UiEngine` and `SpatialSnapshot` APIs.
//! - Zero horizontal dependencies on other portable plugins (`lim-text`, `lim-scroll`,
//!   `lim-input-router`); cross-plugin wiring happens exclusively at the application assembly
//!   entrypoint.
//! - Native AccessKit schema exposure (`accesskit::{Role, Action, ActionData, ActionRequest,
//!   Toggled, Live, TreeUpdate, Node, ...}`) with zero lossy wrapper DSL.
//! - Lazy activation, incremental `TreeUpdate` diffing, zero-child-diff `ScrollView` content
//!   transforms, and optional spatial sync throttling (`take_update_at`) so 120Hz scrolling and
//!   animations remain silky smooth.
//! - Faithful visual-tree projection: respects `<LimPortal>` reparenting, `z_index` painting order,
//!   `taffy::Display::None` exclusion, semantic tree compression, automatic descendant text merging
//!   (`merge_descendants`), topmost active modal isolation, keyboard focus traversal, and
//!   `ScrollIntoView` geometry planning.

#![forbid(unsafe_code)]

pub mod web_dom;

use std::collections::{HashMap, HashSet};
use std::fmt;

pub use accesskit;
pub use accesskit_consumer;

use accesskit::{
    Action, ActionData, ActionRequest, Affine, Live, Node, NodeId as AkNodeId, Rect, Role,
    TextDirection, TextPosition, TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate, Vec2,
};
use lim_ui_core::{
    EngineError, NodeId, SpatialError, SpatialSnapshot, UiEngine, ViewportId, skia_safe as sk,
};

/// Reserved AccessKit ID for the synthetic viewport window root.
/// (`NodeId(0)` is reserved by AccessKit adapters as the internal placeholder root.)
pub const WINDOW_ROOT_ID: AkNodeId = AkNodeId(1);

/// Reserved AccessKit ID for the window-scoped live-region announcement node.
pub const LIVE_ANNOUNCER_ID: AkNodeId = AkNodeId(2);

/// Default minimum interval (80ms ≈ 12.5Hz) between purely spatial (scroll/animation) tree
/// updates in [`A11yTree::take_update_at`]. Semantic, focus, and modal mutations always flush
/// immediately with zero delay.
pub const DEFAULT_SPATIAL_THROTTLE_NS: u64 = 80_000_000;

/// First dynamically allocated AccessKit ID for UI nodes, scroll wrappers, and synthetic text runs.
const FIRST_DYNAMIC_ID: u64 = 16;

/// Explicit failure returned by `lim-a11y` operations.
#[derive(Debug, Clone, PartialEq)]
pub enum A11yError {
    /// Underlying `lim-ui-core` engine failure.
    Engine(EngineError),
    /// Underlying spatial coordinate mapping failure.
    Spatial(SpatialError),
    /// Invalid device pixel ratio (must be finite and `> 0.0`).
    InvalidDpr(f32),
    /// Non-finite numeric/scroll/bounds metadata supplied on a [`SemanticNode`].
    InvalidValue(&'static str),
    /// Unrecognized role, action, or protocol payload.
    InvalidProtocol(String),
}

impl fmt::Display for A11yError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine(err) => write!(f, "a11y engine error: {err}"),
            Self::Spatial(err) => write!(f, "a11y spatial error: {err}"),
            Self::InvalidDpr(dpr) => {
                write!(f, "invalid a11y dpr {dpr}: must be finite and > 0.0")
            }
            Self::InvalidValue(msg) => write!(f, "invalid a11y semantic value: {msg}"),
            Self::InvalidProtocol(msg) => write!(f, "invalid a11y protocol payload: {msg}"),
        }
    }
}

impl std::error::Error for A11yError {}

impl From<EngineError> for A11yError {
    fn from(value: EngineError) -> Self {
        Self::Engine(value)
    }
}

impl From<SpatialError> for A11yError {
    fn from(value: SpatialError) -> Self {
        Self::Spatial(value)
    }
}

/// Optional character-level run geometry for rich text navigation and caret tracking inside a
/// text or text-input semantic node.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRunSpec {
    /// UTF-8 text content of this visual line/run.
    pub text: String,
    /// Bounding rectangle in the owning UI node's local logical coordinate space
    /// `[left, top, right, bottom]`.
    pub local_bounds: [f32; 4],
    /// Inline reading direction for this run.
    pub direction: TextDirection,
    /// UTF-8 byte length of each character/grapheme cluster in `text`.
    pub character_lengths: Vec<u8>,
    /// Optional inline start positions (logical px relative to `local_bounds.left`).
    pub character_positions: Vec<f32>,
    /// Optional inline advance widths (logical px) matching `character_lengths`.
    pub character_widths: Vec<f32>,
    /// Optional sorted start character indices of words within this run.
    pub word_starts: Vec<u8>,
}

impl TextRunSpec {
    /// Validates geometry and vector length invariants before committing into [`A11yTree`].
    pub fn validate(&self) -> Result<(), A11yError> {
        if self.local_bounds.iter().any(|v| !v.is_finite()) {
            return Err(A11yError::InvalidValue(
                "TextRunSpec::local_bounds must be finite",
            ));
        }
        let sum: usize = self.character_lengths.iter().map(|&n| usize::from(n)).sum();
        if !self.character_lengths.is_empty() && sum != self.text.len() {
            return Err(A11yError::InvalidValue(
                "TextRunSpec::character_lengths must sum to text.len()",
            ));
        }
        if !self.character_positions.is_empty()
            && self.character_positions.len() != self.character_lengths.len()
        {
            return Err(A11yError::InvalidValue(
                "TextRunSpec::character_positions length must match character_lengths",
            ));
        }
        if !self.character_widths.is_empty()
            && self.character_widths.len() != self.character_lengths.len()
        {
            return Err(A11yError::InvalidValue(
                "TextRunSpec::character_widths length must match character_lengths",
            ));
        }
        if self.character_positions.iter().any(|v| !v.is_finite())
            || self.character_widths.iter().any(|v| !v.is_finite())
        {
            return Err(A11yError::InvalidValue(
                "TextRunSpec character positions and widths must be finite",
            ));
        }
        Ok(())
    }

    /// Helper that builds a single-run [`TextRunSpec`] from UTF-8 text and local box dimensions,
    /// computing UTF-8 character byte lengths and whitespace-delimited word starts cleanly.
    #[must_use]
    pub fn from_simple_text(text: impl Into<String>, local_bounds: [f32; 4]) -> Self {
        let text = text.into();
        let mut character_lengths = Vec::new();
        let mut word_starts = Vec::new();
        let mut prev_space = true;
        for (idx, ch) in text.chars().enumerate() {
            let len = ch.len_utf8();
            if let Ok(len_u8) = u8::try_from(len) {
                character_lengths.push(len_u8);
            }
            let is_space = ch.is_whitespace();
            if !is_space
                && prev_space
                && let Ok(idx_u8) = u8::try_from(idx)
            {
                word_starts.push(idx_u8);
            }
            prev_space = is_space;
        }
        Self {
            text,
            local_bounds,
            direction: TextDirection::LeftToRight,
            character_lengths,
            character_positions: Vec::new(),
            character_widths: Vec::new(),
            word_starts,
        }
    }
}

/// Text selection range expressed in `(run_index, utf8_byte_offset)` pairs within a node's
/// [`SemanticNode::text_runs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSelectionSpec {
    /// Index into [`SemanticNode::text_runs`] for selection anchor.
    pub anchor_run: usize,
    /// UTF-8 byte offset within `anchor_run` (`0..=run.text.len()`).
    pub anchor_offset: usize,
    /// Index into [`SemanticNode::text_runs`] for active caret/focus.
    pub focus_run: usize,
    /// UTF-8 byte offset within `focus_run` (`0..=run.text.len()`).
    pub focus_offset: usize,
}

/// Result returned by [`A11yTree::move_focus`] describing the newly focused interactive node and
/// its exact logical viewport bounding box `[x, y, width, height]` for rendering a zero-recompile
/// `Slot`-driven Focus Ring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocusMoveResult {
    /// Focused `lim-ui-core` UI node.
    pub node: NodeId,
    /// Corresponding stable AccessKit ID.
    pub accesskit_id: AkNodeId,
    /// Viewport-space logical bounding box `[x, y, width, height]`.
    pub rect: [f32; 4],
}

/// Minimal scroll delta computed by [`A11yTree::compute_scroll_into_view_delta`] to bring a target
/// node into the visible viewport of its nearest ancestor scroll container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollIntoViewPlan {
    /// Nearest ancestor scroll container node (`Role::ScrollView` or carrying `VisualSpec::scroll`).
    pub scroll_node: NodeId,
    /// Scroll offset delta `[dx, dy]` in logical px (positive `dy` scrolls downward to reveal
    /// content below the viewport; directly compatible with `lim-scroll` wheel/scroll deltas).
    pub delta: [f32; 2],
}

/// Side-table semantic metadata bound to a `lim-ui-core` [`NodeId`].
///
/// Directly embeds native `accesskit` enums (`Role`, `Action`, `Toggled`, `Live`) with zero lossy
/// duplicate abstractions.
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticNode {
    /// Native AccessKit role.
    pub role: Role,
    /// Primary accessible name (button label, heading text, field label, image alt text).
    pub label: Option<String>,
    /// Current textual value (e.g. text input contents, formatted slider value).
    pub value: Option<String>,
    /// Secondary accessible description / hint.
    pub description: Option<String>,
    /// Placeholder text for empty input controls.
    pub placeholder: Option<String>,
    /// Optional localized custom role description.
    pub role_description: Option<String>,
    /// Checkable / toggle state (`Toggled::False`, `Toggled::True`, `Toggled::Mixed`).
    pub toggled: Option<Toggled>,
    /// Selection state (e.g. active `Role::Tab` or list option).
    pub selected: Option<bool>,
    /// Expanded / collapsed state (disclosures, accordions, comboboxes).
    pub expanded: Option<bool>,
    /// Marks control disabled / non-interactive.
    pub disabled: bool,
    /// Marks input or selectable prose read-only.
    pub read_only: bool,
    /// Excludes this node and its entire visual subtree from the semantic tree.
    pub hidden: bool,
    /// Marks this container as an active modal overlay; the topmost visible modal isolates
    /// assistive technologies and traps keyboard Tab traversal inside the overlay.
    pub modal: bool,
    /// Indicates that children are visually clipped to this node's bounds (e.g. scroll views).
    pub clips_children: bool,
    /// Controls automatic merging of pure-display descendant text (`Label`/`Paragraph`/`Heading`)
    /// into this node's accessible label (Flutter `MergeSemantics` / SwiftUI `.combine` style).
    ///
    /// - `None` (default): automatically enabled for atomic interactive roles (`Button`, `Tab`,
    ///   `Switch`, `CheckBox`, `RadioButton`, `Link`, `MenuItem*`) and disabled for containers.
    /// - `Some(true)`: force merging pure-display descendants even on container roles.
    /// - `Some(false)`: keep pure-display descendants as separate accessible child nodes.
    pub merge_descendants: Option<bool>,
    /// Optional heading or tree outline level (`1..=6` for headings).
    pub level: Option<usize>,
    /// Optional live-region politeness (`Live::Off`, `Live::Polite`, `Live::Assertive`).
    pub live: Option<Live>,
    /// Current numeric value for sliders, progress bars, and spin buttons.
    pub numeric_value: Option<f64>,
    /// Minimum numeric value.
    pub min_numeric_value: Option<f64>,
    /// Maximum numeric value.
    pub max_numeric_value: Option<f64>,
    /// Increment/decrement step size.
    pub numeric_value_step: Option<f64>,
    /// Current horizontal scroll offset in logical px (auto-read from `VisualSpec::scroll` when `None`).
    pub scroll_x: Option<f64>,
    /// Minimum horizontal scroll offset in logical px.
    pub scroll_x_min: Option<f64>,
    /// Maximum horizontal scroll offset in logical px.
    pub scroll_x_max: Option<f64>,
    /// Current vertical scroll offset in logical px (auto-read from `VisualSpec::scroll` when `None`).
    pub scroll_y: Option<f64>,
    /// Minimum vertical scroll offset in logical px.
    pub scroll_y_min: Option<f64>,
    /// Maximum vertical scroll offset in logical px.
    pub scroll_y_max: Option<f64>,
    /// Explicit set of supported AccessKit actions (never guessed implicitly).
    pub actions: Vec<Action>,
    /// Optional inline text runs emitted as `Role::TextRun` children.
    pub text_runs: Vec<TextRunSpec>,
    /// Optional text selection across `text_runs`.
    pub text_selection: Option<TextSelectionSpec>,
}

impl SemanticNode {
    /// Creates a minimal [`SemanticNode`] with the given native [`Role`].
    #[must_use]
    pub fn new(role: Role) -> Self {
        Self {
            role,
            label: None,
            value: None,
            description: None,
            placeholder: None,
            role_description: None,
            toggled: None,
            selected: None,
            expanded: None,
            disabled: false,
            read_only: false,
            hidden: false,
            modal: false,
            clips_children: false,
            merge_descendants: None,
            level: None,
            live: None,
            numeric_value: None,
            min_numeric_value: None,
            max_numeric_value: None,
            numeric_value_step: None,
            scroll_x: None,
            scroll_x_min: None,
            scroll_x_max: None,
            scroll_y: None,
            scroll_y_min: None,
            scroll_y_max: None,
            actions: Vec::new(),
            text_runs: Vec::new(),
            text_selection: None,
        }
    }

    /// Builder setter for [`Self::label`].
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Builder setter for [`Self::value`].
    #[must_use]
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Builder setter appending a supported [`Action`] (deduplicated).
    #[must_use]
    pub fn with_action(mut self, action: Action) -> Self {
        if !self.actions.contains(&action) {
            self.actions.push(action);
        }
        self
    }

    /// Resolves whether pure-display text descendants should be merged into this node.
    #[inline]
    #[must_use]
    pub fn should_merge_descendants(&self) -> bool {
        if let Some(explicit) = self.merge_descendants {
            return explicit;
        }
        matches!(
            self.role,
            Role::Button
                | Role::DefaultButton
                | Role::Tab
                | Role::Switch
                | Role::CheckBox
                | Role::RadioButton
                | Role::Link
                | Role::MenuItem
                | Role::MenuItemCheckBox
                | Role::MenuItemRadio
        )
    }

    /// Returns `true` if this node participates in keyboard `Tab` / `Shift+Tab` traversal.
    #[inline]
    #[must_use]
    pub fn is_keyboard_focusable(&self) -> bool {
        if self.hidden || self.disabled {
            return false;
        }
        if self.actions.iter().any(|a| {
            matches!(
                a,
                Action::Focus
                    | Action::Click
                    | Action::SetValue
                    | Action::Increment
                    | Action::Decrement
            )
        }) {
            return true;
        }
        matches!(
            self.role,
            Role::Button
                | Role::DefaultButton
                | Role::Tab
                | Role::Link
                | Role::Switch
                | Role::CheckBox
                | Role::RadioButton
                | Role::Slider
                | Role::SpinButton
                | Role::TextInput
                | Role::SearchInput
                | Role::MultilineTextInput
                | Role::PasswordInput
                | Role::MenuItem
        )
    }

    /// Returns `true` if this node is a pure non-interactive display text element eligible to be
    /// merged into an ancestor interactive control when `should_merge_descendants()` is active.
    #[inline]
    #[must_use]
    fn is_mergeable_display_text(&self) -> bool {
        if !matches!(self.role, Role::Label | Role::Paragraph | Role::Heading) {
            return false;
        }
        !self.actions.iter().any(|a| {
            matches!(
                a,
                Action::Click
                    | Action::Focus
                    | Action::SetValue
                    | Action::Increment
                    | Action::Decrement
                    | Action::SetTextSelection
            )
        })
    }

    /// Validates numeric/scroll/text-run invariants explicitly.
    pub fn validate(&self) -> Result<(), A11yError> {
        for opt in [
            self.numeric_value,
            self.min_numeric_value,
            self.max_numeric_value,
            self.numeric_value_step,
            self.scroll_x,
            self.scroll_x_min,
            self.scroll_x_max,
            self.scroll_y,
            self.scroll_y_min,
            self.scroll_y_max,
        ] {
            if let Some(v) = opt
                && !v.is_finite()
            {
                return Err(A11yError::InvalidValue(
                    "numeric/scroll accessibility fields must be finite",
                ));
            }
        }
        if let (Some(min), Some(max)) = (self.min_numeric_value, self.max_numeric_value)
            && min > max
        {
            return Err(A11yError::InvalidValue(
                "min_numeric_value must be <= max_numeric_value",
            ));
        }
        if let Some(step) = self.numeric_value_step
            && step <= 0.0
        {
            return Err(A11yError::InvalidValue("numeric_value_step must be > 0.0"));
        }
        for run in &self.text_runs {
            run.validate()?;
        }
        if let Some(sel) = self.text_selection {
            let Some(anchor_run) = self.text_runs.get(sel.anchor_run) else {
                return Err(A11yError::InvalidValue(
                    "text_selection anchor_run out of bounds",
                ));
            };
            let Some(focus_run) = self.text_runs.get(sel.focus_run) else {
                return Err(A11yError::InvalidValue(
                    "text_selection focus_run out of bounds",
                ));
            };
            if sel.anchor_offset > anchor_run.text.len()
                || !anchor_run.text.is_char_boundary(sel.anchor_offset)
                || sel.focus_offset > focus_run.text.len()
                || !focus_run.text.is_char_boundary(sel.focus_offset)
            {
                return Err(A11yError::InvalidValue(
                    "text_selection byte offsets must lie on UTF-8 char boundaries",
                ));
            }
        }
        Ok(())
    }
}

/// Platform [`ActionRequest`] resolved back to its owning `lim-ui-core` [`NodeId`].
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedA11yAction {
    /// Target `lim-ui-core` UI node (`None` if the request targeted the window root itself).
    pub node: Option<NodeId>,
    /// Original AccessKit node ID.
    pub accesskit_id: AkNodeId,
    /// Native AccessKit action verb.
    pub action: Action,
    /// Optional native AccessKit action payload.
    pub data: Option<ActionData>,
}

/// Stable bidirectional ID allocator mapping `lim-ui-core::NodeId`, synthetic `ScrollView` content
/// transform wrappers, and `TextRun` entries to monotonic, non-reused `accesskit::NodeId` values.
#[derive(Debug)]
struct NodeIdMapper {
    next_id: u64,
    ui_to_ak: HashMap<NodeId, AkNodeId>,
    ak_to_ui: HashMap<AkNodeId, NodeId>,
    scroll_content_ids: HashMap<NodeId, AkNodeId>,
    text_run_ids: HashMap<(NodeId, usize), AkNodeId>,
    ak_to_text_owner: HashMap<AkNodeId, NodeId>,
}

impl Default for NodeIdMapper {
    fn default() -> Self {
        Self {
            next_id: FIRST_DYNAMIC_ID,
            ui_to_ak: HashMap::new(),
            ak_to_ui: HashMap::new(),
            scroll_content_ids: HashMap::new(),
            text_run_ids: HashMap::new(),
            ak_to_text_owner: HashMap::new(),
        }
    }
}

impl NodeIdMapper {
    fn alloc_id(&mut self) -> AkNodeId {
        let id = AkNodeId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn get_or_insert_ui(&mut self, node: NodeId) -> AkNodeId {
        if let Some(&ak) = self.ui_to_ak.get(&node) {
            return ak;
        }
        let ak = self.alloc_id();
        self.ui_to_ak.insert(node, ak);
        self.ak_to_ui.insert(ak, node);
        ak
    }

    fn get_or_insert_scroll_content(&mut self, owner: NodeId) -> AkNodeId {
        if let Some(&ak) = self.scroll_content_ids.get(&owner) {
            return ak;
        }
        let ak = self.alloc_id();
        self.scroll_content_ids.insert(owner, ak);
        ak
    }

    fn get_or_insert_text_run(&mut self, owner: NodeId, run_idx: usize) -> AkNodeId {
        if let Some(&ak) = self.text_run_ids.get(&(owner, run_idx)) {
            return ak;
        }
        let ak = self.alloc_id();
        self.text_run_ids.insert((owner, run_idx), ak);
        self.ak_to_text_owner.insert(ak, owner);
        ak
    }

    fn remove_ui(&mut self, node: NodeId) {
        if let Some(ak) = self.ui_to_ak.remove(&node) {
            self.ak_to_ui.remove(&ak);
        }
        self.scroll_content_ids.remove(&node);
        let mut stale_runs = Vec::new();
        for (&(owner, idx), &ak) in &self.text_run_ids {
            if owner == node {
                stale_runs.push(((owner, idx), ak));
            }
        }
        for (k, ak) in stale_runs {
            self.text_run_ids.remove(&k);
            self.ak_to_text_owner.remove(&ak);
        }
    }

    fn trim_text_runs(&mut self, owner: NodeId, keep_len: usize) {
        let mut stale = Vec::new();
        for (&(o, idx), &ak) in &self.text_run_ids {
            if o == owner && idx >= keep_len {
                stale.push(((o, idx), ak));
            }
        }
        for (k, ak) in stale {
            self.text_run_ids.remove(&k);
            self.ak_to_text_owner.remove(&ak);
        }
    }

    fn resolve_ui(&self, ak: AkNodeId) -> Option<NodeId> {
        self.ak_to_ui
            .get(&ak)
            .copied()
            .or_else(|| self.ak_to_text_owner.get(&ak).copied())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiveAnnouncement {
    message: String,
    polite: bool,
    seq: u64,
}

struct StructuralVisualGraph {
    spatial_version: u64,
    root_layout_size: [f32; 2],
    node_sizes: HashMap<NodeId, [f32; 2]>,
    scroll_slots: HashMap<NodeId, [f64; 2]>,
    visual_children: HashMap<Option<NodeId>, Vec<NodeId>>,
}

/// Viewport-scoped portable accessibility tree state machine & incremental AccessKit projector.
#[derive(Debug)]
pub struct A11yTree {
    viewport: ViewportId,
    title: String,
    active: bool,
    dirty: bool,
    semantics: HashMap<NodeId, SemanticNode>,
    focus: Option<NodeId>,
    mapper: NodeIdMapper,
    announcement: Option<LiveAnnouncement>,
    announcement_seq: u64,
    spatial_throttle_ns: u64,
    last_sync_ns: Option<u64>,
    // Last committed AccessKit snapshot for true incremental TreeUpdate diffing.
    committed_nodes: HashMap<AkNodeId, Node>,
    committed_focus: AkNodeId,
    committed_spatial_version: Option<u64>,
    committed_dpr: Option<f32>,
}

impl A11yTree {
    /// Creates an inactive [`A11yTree`] bound to `viewport`.
    ///
    /// Until [`Self::set_active`] (`true`) or [`Self::build_initial_tree`] is called, [`Self::take_update`]
    /// returns `Ok(None)` in O(1) with zero tree traversal or allocations.
    #[must_use]
    pub fn new(viewport: ViewportId, title: impl Into<String>) -> Self {
        Self {
            viewport,
            title: title.into(),
            active: false,
            dirty: true,
            semantics: HashMap::new(),
            focus: None,
            mapper: NodeIdMapper::default(),
            announcement: None,
            announcement_seq: 0,
            spatial_throttle_ns: DEFAULT_SPATIAL_THROTTLE_NS,
            last_sync_ns: None,
            committed_nodes: HashMap::new(),
            committed_focus: WINDOW_ROOT_ID,
            committed_spatial_version: None,
            committed_dpr: None,
        }
    }

    /// Target viewport ID.
    #[inline]
    #[must_use]
    pub fn viewport(&self) -> ViewportId {
        self.viewport
    }

    /// Returns `true` once assistive technology has activated this tree.
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Explicitly toggles activation state (resets committed baseline on deactivation).
    pub fn set_active(&mut self, active: bool) {
        if self.active == active {
            return;
        }
        self.active = active;
        self.dirty = true;
        if !active {
            self.committed_nodes.clear();
            self.committed_spatial_version = None;
            self.committed_dpr = None;
            self.last_sync_ns = None;
        }
    }

    /// Configures the minimum interval (in nanoseconds) between purely spatial (scroll/animation)
    /// updates in [`Self::take_update_at`]. Pass `0` to disable spatial throttling.
    pub fn set_spatial_throttle_ns(&mut self, interval_ns: u64) {
        self.spatial_throttle_ns = interval_ns;
    }

    /// Returns the configured spatial throttle interval in nanoseconds.
    #[inline]
    #[must_use]
    pub fn spatial_throttle_ns(&self) -> u64 {
        self.spatial_throttle_ns
    }

    /// Updates the accessible window/document title.
    pub fn set_title(&mut self, title: impl Into<String>) {
        let next = title.into();
        if self.title != next {
            self.title = next;
            self.dirty = true;
        }
    }

    /// Current accessible window title.
    #[inline]
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Registers or replaces semantic metadata for `node`.
    pub fn set_node(&mut self, node: NodeId, spec: SemanticNode) -> Result<(), A11yError> {
        spec.validate()?;
        if self.semantics.get(&node) == Some(&spec) {
            return Ok(());
        }
        self.mapper.get_or_insert_ui(node);
        self.mapper.trim_text_runs(node, spec.text_runs.len());
        self.semantics.insert(node, spec);
        self.dirty = true;
        Ok(())
    }

    /// Lightweight update of scroll range bounds on an existing semantic node without rebuilding
    /// its full [`SemanticNode`] payload.
    pub fn set_scroll_bounds(
        &mut self,
        node: NodeId,
        max_x: f64,
        max_y: f64,
    ) -> Result<(), A11yError> {
        if !max_x.is_finite() || !max_y.is_finite() || max_x < 0.0 || max_y < 0.0 {
            return Err(A11yError::InvalidValue(
                "scroll bounds must be finite and >= 0.0",
            ));
        }
        let Some(spec) = self.semantics.get_mut(&node) else {
            return Ok(());
        };
        let next_x_max = Some(max_x);
        let next_y_max = Some(max_y);
        if spec.scroll_x_min != Some(0.0)
            || spec.scroll_y_min != Some(0.0)
            || spec.scroll_x_max != next_x_max
            || spec.scroll_y_max != next_y_max
        {
            spec.scroll_x_min = Some(0.0);
            spec.scroll_y_min = Some(0.0);
            spec.scroll_x_max = next_x_max;
            spec.scroll_y_max = next_y_max;
            self.dirty = true;
        }
        Ok(())
    }

    /// Returns the registered [`SemanticNode`] for `node`, if any.
    #[must_use]
    pub fn get_node(&self, node: NodeId) -> Option<&SemanticNode> {
        self.semantics.get(&node)
    }

    /// Number of currently registered semantic UI nodes.
    #[inline]
    #[must_use]
    pub fn semantic_node_count(&self) -> usize {
        self.semantics.len()
    }

    /// Removes semantic metadata associated with `node`.
    pub fn remove_node(&mut self, node: NodeId) {
        let removed = self.semantics.remove(&node).is_some();
        self.mapper.remove_ui(node);
        if self.focus == Some(node) {
            self.focus = None;
            self.dirty = true;
        }
        if removed {
            self.dirty = true;
        }
    }

    /// Purges semantic entries for any UI nodes no longer alive in `engine`.
    pub fn prune_dead_nodes(&mut self, engine: &UiEngine) {
        let dead: Vec<NodeId> = self
            .semantics
            .keys()
            .copied()
            .filter(|&n| !engine.contains_node(n))
            .collect();
        for node in dead {
            self.remove_node(node);
        }
    }

    /// Sets the logical accessibility focus target (`None` returns focus to the window root).
    pub fn set_focus(&mut self, node: Option<NodeId>) {
        if self.focus != node {
            self.focus = node;
            self.dirty = true;
        }
    }

    /// Current logical focus target.
    #[inline]
    #[must_use]
    pub fn focus(&self) -> Option<NodeId> {
        self.focus
    }

    /// Queues a screen-reader live-region announcement (`polite = true` uses `Live::Polite`,
    /// `false` uses `Live::Assertive`).
    pub fn announce(&mut self, message: impl Into<String>, polite: bool) {
        let message = message.into();
        if message.is_empty() {
            return;
        }
        self.announcement_seq = self.announcement_seq.saturating_add(1);
        self.announcement = Some(LiveAnnouncement {
            message,
            polite,
            seq: self.announcement_seq,
        });
        self.dirty = true;
    }

    /// Maps a `lim-ui-core` [`NodeId`] to its current AccessKit ID, if registered.
    #[must_use]
    pub fn accesskit_id_for(&self, node: NodeId) -> Option<AkNodeId> {
        self.mapper.ui_to_ak.get(&node).copied()
    }

    /// Resolves an incoming [`ActionRequest`] back to its owning UI [`NodeId`] (or `None` for
    /// [`WINDOW_ROOT_ID`]). Returns `None` for stale/unknown AccessKit IDs.
    #[must_use]
    pub fn resolve_action(&self, request: &ActionRequest) -> Option<ResolvedA11yAction> {
        if request.target_node == WINDOW_ROOT_ID {
            return Some(ResolvedA11yAction {
                node: None,
                accesskit_id: request.target_node,
                action: request.action,
                data: request.data.clone(),
            });
        }
        let ui_node = self.mapper.resolve_ui(request.target_node)?;
        if !self.semantics.contains_key(&ui_node) {
            return None;
        }
        Some(ResolvedA11yAction {
            node: Some(ui_node),
            accesskit_id: request.target_node,
            action: request.action,
            data: request.data.clone(),
        })
    }

    /// Returns the ordered list of currently keyboard-focusable nodes in live visual paint order,
    /// automatically respecting hidden subtrees, `Display::None`, and topmost active modal focus
    /// trapping.
    pub fn focusable_order(&self, engine: &mut UiEngine) -> Result<Vec<NodeId>, A11yError> {
        let graph = self.collect_visual_graph(engine)?;
        Ok(self.collect_focusable_order_from_graph(&graph))
    }

    /// Advances (`forward = true`, `Tab`) or reverses (`forward = false`, `Shift+Tab`) keyboard
    /// focus through the live visual focusable order with automatic topmost-modal focus trapping.
    ///
    /// Works independently of [`Self::is_active`] so keyboard-only desktop users get full `Tab`
    /// navigation even when no screen reader is running.
    pub fn move_focus(
        &mut self,
        engine: &mut UiEngine,
        forward: bool,
    ) -> Result<Option<FocusMoveResult>, A11yError> {
        self.prune_dead_nodes(engine);
        let graph = self.collect_visual_graph(engine)?;
        let order = self.collect_focusable_order_from_graph(&graph);
        if order.is_empty() {
            self.set_focus(None);
            return Ok(None);
        }

        let next_node = match self.focus.and_then(|cur| order.iter().position(|&n| n == cur)) {
            Some(idx) => {
                if forward {
                    order[(idx + 1) % order.len()]
                } else {
                    order[(idx + order.len() - 1) % order.len()]
                }
            }
            None => {
                if forward {
                    order[0]
                } else {
                    order[order.len() - 1]
                }
            }
        };

        self.set_focus(Some(next_node));
        let ak_id = self.mapper.get_or_insert_ui(next_node);
        let size = graph.node_sizes.get(&next_node).copied().unwrap_or([0.0, 0.0]);
        let snapshot = engine.spatial_snapshot(self.viewport)?;
        let world = compute_node_world_rect(&snapshot, next_node, size)?;
        Ok(Some(FocusMoveResult {
            node: next_node,
            accesskit_id: ak_id,
            rect: [
                world.x0 as f32,
                world.y0 as f32,
                (world.x1 - world.x0).max(0.0) as f32,
                (world.y1 - world.y0).max(0.0) as f32,
            ],
        }))
    }

    /// Returns the exact viewport-space logical rect `[x, y, width, height]` of the currently
    /// focused semantic node, or `None` if no node is focused or the focused node is not currently
    /// visible in the spatial plan.
    pub fn focused_rect(&self, engine: &mut UiEngine) -> Result<Option<[f32; 4]>, A11yError> {
        let Some(node) = self.focus else {
            return Ok(None);
        };
        if !engine.contains_node(node) {
            return Ok(None);
        }
        let size = engine
            .layout(node)
            .map(|l| [l.size.width.max(0.0), l.size.height.max(0.0)])
            .unwrap_or([0.0, 0.0]);
        let snapshot = engine.spatial_snapshot(self.viewport)?;
        if !snapshot.contains(node) {
            return Ok(None);
        }
        let world = compute_node_world_rect(&snapshot, node, size)?;
        Ok(Some([
            world.x0 as f32,
            world.y0 as f32,
            (world.x1 - world.x0).max(0.0) as f32,
            (world.y1 - world.y0).max(0.0) as f32,
        ]))
    }

    /// Computes the minimal scroll offset delta `[dx, dy]` required to bring `target` into the
    /// visible viewport of its nearest ancestor scroll container (leaving `padding` logical px of
    /// breathing room).
    ///
    /// Returns `Ok(None)` if `target` has no ancestor scroll container or is already fully visible.
    pub fn compute_scroll_into_view_delta(
        &self,
        engine: &mut UiEngine,
        target: NodeId,
        padding: f32,
    ) -> Result<Option<ScrollIntoViewPlan>, A11yError> {
        if !padding.is_finite() || padding < 0.0 {
            return Err(A11yError::InvalidValue(
                "scroll_into_view padding must be finite and >= 0.0",
            ));
        }
        if !engine.contains_node(target) {
            return Ok(None);
        }

        // Phase 1: Ensure spatial plan is current and retrieve target's visual path.
        let path: Vec<NodeId> = {
            let snap = engine.spatial_snapshot(self.viewport)?;
            if !snap.contains(target) {
                return Ok(None);
            }
            snap.visual_path(target)?.into_iter().collect()
        };

        // Find nearest ancestor (excluding target itself) that is either registered as
        // `Role::ScrollView` or owns a `VisualSpec::scroll` slot.
        let scroll_node = path.iter().rev().skip(1).copied().find(|&anc| {
            self.semantics
                .get(&anc)
                .is_some_and(|s| s.role == Role::ScrollView)
                || engine.visual(anc).ok().is_some_and(|v| v.scroll.is_some())
        });
        let Some(scroll_node) = scroll_node else {
            return Ok(None);
        };

        let target_size = engine
            .layout(target)
            .map(|l| [l.size.width.max(0.0), l.size.height.max(0.0)])
            .unwrap_or([0.0, 0.0]);
        let scroll_size = engine
            .layout(scroll_node)
            .map(|l| [l.size.width.max(0.0), l.size.height.max(0.0)])
            .unwrap_or([0.0, 0.0]);

        let snap = engine.spatial_snapshot(self.viewport)?;
        let target_r = compute_node_world_rect(&snap, target, target_size)?;
        let view_r = compute_node_world_rect(&snap, scroll_node, scroll_size)?;

        let pad_x = f64::from(padding).min(view_r.width() * 0.25);
        let pad_y = f64::from(padding).min(view_r.height() * 0.25);
        let vis_x0 = view_r.x0 + pad_x;
        let vis_x1 = view_r.x1 - pad_x;
        let vis_y0 = view_r.y0 + pad_y;
        let vis_y1 = view_r.y1 - pad_y;

        let dx = if target_r.x0 < vis_x0 {
            target_r.x0 - vis_x0
        } else if target_r.x1 > vis_x1 {
            (target_r.x1 - vis_x1).min(target_r.x0 - vis_x0)
        } else {
            0.0
        };

        let dy = if target_r.y0 < vis_y0 {
            target_r.y0 - vis_y0
        } else if target_r.y1 > vis_y1 {
            (target_r.y1 - vis_y1).min(target_r.y0 - vis_y0)
        } else {
            0.0
        };

        if dx.abs() < 0.5 && dy.abs() < 0.5 {
            return Ok(None);
        }

        Ok(Some(ScrollIntoViewPlan {
            scroll_node,
            delta: [dx as f32, dy as f32],
        }))
    }

    /// Activates the accessibility tree and builds a full initial [`TreeUpdate`] (with `TreeInfo`).
    ///
    /// Called synchronously from platform `ActivationHandler::request_initial_tree()`.
    pub fn build_initial_tree(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
    ) -> Result<TreeUpdate, A11yError> {
        validate_dpr(dpr)?;
        self.active = true;
        self.prune_dead_nodes(engine);

        let (next_nodes, next_focus, spatial_version) = self.project_full_tree(engine, dpr)?;

        let mut nodes_vec: Vec<(AkNodeId, Node)> = next_nodes
            .iter()
            .map(|(&id, node)| (id, node.clone()))
            .collect();
        nodes_vec.sort_by_key(|(id, _)| id.0);

        self.committed_nodes = next_nodes;
        self.committed_focus = next_focus;
        self.committed_spatial_version = Some(spatial_version);
        self.committed_dpr = Some(dpr);
        self.dirty = false;

        Ok(TreeUpdate {
            nodes: nodes_vec,
            tree: Some(TreeInfo::new(WINDOW_ROOT_ID)),
            tree_id: TreeId::ROOT,
            focus: next_focus,
        })
    }

    /// Computes an incremental [`TreeUpdate`] immediately if active and either semantics, focus,
    /// spatial version, or DPR changed since the last committed update.
    ///
    /// Returns `Ok(None)` with O(1) cost when inactive or completely clean.
    pub fn take_update(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
    ) -> Result<Option<TreeUpdate>, A11yError> {
        self.take_update_internal(engine, dpr, None)
    }

    /// Throttled variant of [`Self::take_update`] for 120Hz frame loops:
    /// - Semantic, focus, DPR, or modal mutations ALWAYS flush immediately with zero delay.
    /// - Purely spatial mutations (e.g. 120Hz inertial scrolling) are throttled to
    ///   [`Self::spatial_throttle_ns`] so assistive technology IPC never degrades frame pacing.
    pub fn take_update_at(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
        now_ns: u64,
    ) -> Result<Option<TreeUpdate>, A11yError> {
        self.take_update_internal(engine, dpr, Some(now_ns))
    }

    fn take_update_internal(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
        now_ns: Option<u64>,
    ) -> Result<Option<TreeUpdate>, A11yError> {
        if !self.active {
            return Ok(None);
        }
        validate_dpr(dpr)?;

        let current_version = {
            let snap = engine.spatial_snapshot(self.viewport)?;
            snap.version()
        };

        let spatial_changed = self.committed_spatial_version != Some(current_version);
        let dpr_changed = self.committed_dpr != Some(dpr);
        if !self.dirty && !spatial_changed && !dpr_changed {
            return Ok(None);
        }

        // Throttle purely spatial updates during continuous 120Hz scrolling/animations.
        if !self.dirty
            && !dpr_changed
            && let Some(now) = now_ns
            && self.spatial_throttle_ns > 0
            && let Some(prev) = self.last_sync_ns
            && now.saturating_sub(prev) < self.spatial_throttle_ns
        {
            return Ok(None);
        }

        // If `set_active(true)` was called before `build_initial_tree`, emit a full initial update.
        if self.committed_nodes.is_empty() {
            let init = self.build_initial_tree(engine, dpr)?;
            if let Some(now) = now_ns {
                self.last_sync_ns = Some(now);
            }
            return Ok(Some(init));
        }

        self.prune_dead_nodes(engine);
        let (next_nodes, next_focus, spatial_version) = self.project_full_tree(engine, dpr)?;

        let mut changed: Vec<(AkNodeId, Node)> = Vec::new();
        for (&id, node) in &next_nodes {
            if self.committed_nodes.get(&id) != Some(node) {
                changed.push((id, node.clone()));
            }
        }
        changed.sort_by_key(|(id, _)| id.0);

        let focus_changed = next_focus != self.committed_focus;
        self.committed_nodes = next_nodes;
        self.committed_focus = next_focus;
        self.committed_spatial_version = Some(spatial_version);
        self.committed_dpr = Some(dpr);
        self.dirty = false;
        if let Some(now) = now_ns {
            self.last_sync_ns = Some(now);
        }

        if changed.is_empty() && !focus_changed {
            return Ok(None);
        }

        Ok(Some(TreeUpdate {
            nodes: changed,
            tree: None,
            tree_id: TreeId::ROOT,
            focus: next_focus,
        }))
    }

    fn collect_visual_graph(&self, engine: &mut UiEngine) -> Result<StructuralVisualGraph, A11yError> {
        let spatial_version = {
            let snap = engine.spatial_snapshot(self.viewport)?;
            snap.version()
        };

        let root_ui = engine.viewport_root(self.viewport)?;
        let root_layout_size = engine
            .layout(root_ui)
            .map(|l| [l.size.width.max(0.0), l.size.height.max(0.0)])
            .unwrap_or([0.0, 0.0]);

        let mut structural_nodes: Vec<NodeId> = Vec::new();
        let mut preorder: HashMap<NodeId, usize> = HashMap::new();
        let mut z_indices: HashMap<NodeId, i32> = HashMap::new();
        let mut node_sizes: HashMap<NodeId, [f32; 2]> = HashMap::new();
        let mut scroll_slots: HashMap<NodeId, [f64; 2]> = HashMap::new();
        let mut stack = vec![root_ui];
        while let Some(n) = stack.pop() {
            if !engine.contains_node(n) {
                continue;
            }
            let ord = structural_nodes.len();
            preorder.insert(n, ord);
            structural_nodes.push(n);
            if let Ok(vis) = engine.visual(n) {
                z_indices.insert(n, vis.z_index);
                if let Some(slot) = vis.scroll
                    && let Ok(off) = engine.get_slot(slot)
                {
                    let sx = if off[0].is_finite() { f64::from(off[0]) } else { 0.0 };
                    let sy = if off[1].is_finite() { f64::from(off[1]) } else { 0.0 };
                    scroll_slots.insert(n, [sx, sy]);
                }
            }
            if let Ok(layout) = engine.layout(n) {
                node_sizes.insert(n, [layout.size.width.max(0.0), layout.size.height.max(0.0)]);
            }
            if let Ok(children) = engine.children(n) {
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
        }

        let snapshot = engine.spatial_snapshot(self.viewport)?;
        let mut visual_children: HashMap<Option<NodeId>, Vec<NodeId>> = HashMap::new();
        for &n in &structural_nodes {
            if !snapshot.contains(n) {
                continue;
            }
            let vparent = snapshot.visual_parent(n)?;
            visual_children.entry(vparent).or_default().push(n);
        }
        for children in visual_children.values_mut() {
            children.sort_by_key(|&c| {
                let z = z_indices.get(&c).copied().unwrap_or(0);
                let ord = preorder.get(&c).copied().unwrap_or(usize::MAX);
                (z, ord)
            });
        }

        Ok(StructuralVisualGraph {
            spatial_version,
            root_layout_size,
            node_sizes,
            scroll_slots,
            visual_children,
        })
    }

    fn collect_focusable_order_from_graph(&self, graph: &StructuralVisualGraph) -> Vec<NodeId> {
        let mut active_modals: Vec<NodeId> = Vec::new();
        let mut visited_modal = HashSet::new();

        fn find_modals(
            ui_node: NodeId,
            visual_children: &HashMap<Option<NodeId>, Vec<NodeId>>,
            semantics: &HashMap<NodeId, SemanticNode>,
            active_modals: &mut Vec<NodeId>,
            visited: &mut HashSet<NodeId>,
        ) {
            if !visited.insert(ui_node) {
                return;
            }
            if let Some(spec) = semantics.get(&ui_node) {
                if spec.hidden {
                    return;
                }
                if spec.modal {
                    active_modals.push(ui_node);
                }
            }
            if let Some(children) = visual_children.get(&Some(ui_node)) {
                for &child in children {
                    find_modals(child, visual_children, semantics, active_modals, visited);
                }
            }
        }

        if let Some(top_roots) = graph.visual_children.get(&None) {
            for &r in top_roots {
                find_modals(
                    r,
                    &graph.visual_children,
                    &self.semantics,
                    &mut active_modals,
                    &mut visited_modal,
                );
            }
        }

        let start_roots: Vec<NodeId> = if let Some(&top_modal) = active_modals.last() {
            vec![top_modal]
        } else {
            graph.visual_children.get(&None).cloned().unwrap_or_default()
        };

        let mut focusables = Vec::new();
        let mut visited = HashSet::new();

        fn collect_focus(
            ui_node: NodeId,
            visual_children: &HashMap<Option<NodeId>, Vec<NodeId>>,
            semantics: &HashMap<NodeId, SemanticNode>,
            out: &mut Vec<NodeId>,
            visited: &mut HashSet<NodeId>,
        ) {
            if !visited.insert(ui_node) {
                return;
            }
            if let Some(spec) = semantics.get(&ui_node) {
                if spec.hidden {
                    return;
                }
                if spec.is_keyboard_focusable() {
                    out.push(ui_node);
                }
            }
            if let Some(children) = visual_children.get(&Some(ui_node)) {
                for &child in children {
                    collect_focus(child, visual_children, semantics, out, visited);
                }
            }
        }

        for r in start_roots {
            collect_focus(
                r,
                &graph.visual_children,
                &self.semantics,
                &mut focusables,
                &mut visited,
            );
        }

        focusables
    }

    /// Projects the live visual tree (`SpatialSnapshot` + `UiEngine`) into a complete AccessKit
    /// node map (`WINDOW_ROOT_ID` scaled by `dpr`, `ScrollView` content wrappers carrying
    /// `Affine::translate(-scroll_x, -scroll_y)` for zero-child-diff scrolling, and merged
    /// descendant labels on atomic interactive roles).
    fn project_full_tree(
        &mut self,
        engine: &mut UiEngine,
        dpr: f32,
    ) -> Result<(HashMap<AkNodeId, Node>, AkNodeId, u64), A11yError> {
        let graph = self.collect_visual_graph(engine)?;
        let snapshot = engine.spatial_snapshot(self.viewport)?;

        struct IncludedNode {
            ui_node: NodeId,
            ak_id: AkNodeId,
            anc_scroll_offset: [f64; 2],
            inside_scroll_view: bool,
            scroll_content_wrapper: Option<(AkNodeId, [f64; 2])>,
            merged_label_override: Option<String>,
        }

        let mut sem_children: HashMap<AkNodeId, Vec<AkNodeId>> = HashMap::new();
        let mut included: Vec<IncludedNode> = Vec::new();
        let mut active_modals: Vec<AkNodeId> = Vec::new();

        #[allow(clippy::too_many_arguments)]
        fn walk_visual(
            ui_node: NodeId,
            sem_parent: AkNodeId,
            anc_scroll: [f64; 2],
            inside_scroll_view: bool,
            merging_into: Option<&mut Vec<String>>,
            graph: &StructuralVisualGraph,
            semantics: &HashMap<NodeId, SemanticNode>,
            mapper: &mut NodeIdMapper,
            sem_children: &mut HashMap<AkNodeId, Vec<AkNodeId>>,
            included: &mut Vec<IncludedNode>,
            active_modals: &mut Vec<AkNodeId>,
            visited: &mut HashSet<NodeId>,
        ) {
            if !visited.insert(ui_node) {
                return;
            }

            if let Some(spec) = semantics.get(&ui_node) {
                if spec.hidden {
                    return;
                }

                // If an ancestor interactive node is merging display descendants, absorb pure
                // non-interactive text nodes into the ancestor's label without emitting duplicate
                // child nodes.
                if let Some(merged_buf) = merging_into
                    && spec.is_mergeable_display_text()
                {
                    if let Some(lbl) = &spec.label {
                        let trimmed = lbl.trim();
                        if !trimmed.is_empty() {
                            merged_buf.push(trimmed.to_owned());
                        }
                    } else if let Some(val) = &spec.value {
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            merged_buf.push(trimmed.to_owned());
                        }
                    }
                    // Continue scanning children in case nested display labels exist, still
                    // passing `merged_buf` down.
                    if let Some(children) = graph.visual_children.get(&Some(ui_node)) {
                        for &child in children {
                            walk_visual(
                                child,
                                sem_parent,
                                anc_scroll,
                                inside_scroll_view,
                                Some(merged_buf),
                                graph,
                                semantics,
                                mapper,
                                sem_children,
                                included,
                                active_modals,
                                visited,
                            );
                        }
                    }
                    return;
                }

                let ak_id = mapper.get_or_insert_ui(ui_node);
                sem_children.entry(sem_parent).or_default().push(ak_id);
                if spec.modal {
                    active_modals.push(ak_id);
                }

                // Check if this semantic node is a `ScrollView` with a live scroll transform.
                let own_scroll_offset = if spec.role == Role::ScrollView {
                    let slot_off = graph.scroll_slots.get(&ui_node).copied();
                    let sx = spec.scroll_x.or_else(|| slot_off.map(|o| o[0]));
                    let sy = spec.scroll_y.or_else(|| slot_off.map(|o| o[1]));
                    if sx.is_some() || sy.is_some() || slot_off.is_some() {
                        Some([sx.unwrap_or(0.0), sy.unwrap_or(0.0)])
                    } else {
                        None
                    }
                } else {
                    None
                };

                let (child_sem_parent, next_anc_scroll, scroll_content_wrapper) =
                    if let Some(off) = own_scroll_offset {
                        let content_id = mapper.get_or_insert_scroll_content(ui_node);
                        sem_children.entry(ak_id).or_default().push(content_id);
                        (
                            content_id,
                            [anc_scroll[0] + off[0], anc_scroll[1] + off[1]],
                            Some((content_id, off)),
                        )
                    } else {
                        (ak_id, anc_scroll, None)
                    };

                let next_inside_scroll = inside_scroll_view || spec.role == Role::ScrollView;

                let entry_idx = included.len();
                included.push(IncludedNode {
                    ui_node,
                    ak_id,
                    anc_scroll_offset: anc_scroll,
                    inside_scroll_view,
                    scroll_content_wrapper,
                    merged_label_override: None,
                });

                let mut collected_labels: Vec<String> = Vec::new();
                let do_merge = spec.should_merge_descendants();

                if let Some(children) = graph.visual_children.get(&Some(ui_node)) {
                    for &child in children {
                        walk_visual(
                            child,
                            child_sem_parent,
                            next_anc_scroll,
                            next_inside_scroll,
                            if do_merge {
                                Some(&mut collected_labels)
                            } else {
                                None
                            },
                            graph,
                            semantics,
                            mapper,
                            sem_children,
                            included,
                            active_modals,
                            visited,
                        );
                    }
                }

                if do_merge && !collected_labels.is_empty() {
                    let has_explicit_label =
                        spec.label.as_deref().is_some_and(|s| !s.trim().is_empty());
                    if !has_explicit_label {
                        included[entry_idx].merged_label_override =
                            Some(collected_labels.join(", "));
                    }
                }
            } else if let Some(children) = graph.visual_children.get(&Some(ui_node)) {
                // Transparent non-semantic wrapper node: pass current parent & merge buffer through.
                if let Some(merged_buf) = merging_into {
                    for &child in children {
                        walk_visual(
                            child,
                            sem_parent,
                            anc_scroll,
                            inside_scroll_view,
                            Some(merged_buf),
                            graph,
                            semantics,
                            mapper,
                            sem_children,
                            included,
                            active_modals,
                            visited,
                        );
                    }
                } else {
                    for &child in children {
                        walk_visual(
                            child,
                            sem_parent,
                            anc_scroll,
                            inside_scroll_view,
                            None,
                            graph,
                            semantics,
                            mapper,
                            sem_children,
                            included,
                            active_modals,
                            visited,
                        );
                    }
                }
            }
        }

        let mut visited = HashSet::with_capacity(graph.node_sizes.len());
        if let Some(top_roots) = graph.visual_children.get(&None) {
            for &r in top_roots {
                walk_visual(
                    r,
                    WINDOW_ROOT_ID,
                    [0.0, 0.0],
                    false,
                    None,
                    &graph,
                    &self.semantics,
                    &mut self.mapper,
                    &mut sem_children,
                    &mut included,
                    &mut active_modals,
                    &mut visited,
                );
            }
        }

        // Enforce topmost active modal isolation so assistive technologies cannot leak behind an
        // open modal overlay (e.g. SearchOverlay / dialog portal).
        let top_modal = active_modals.last().copied();
        let mut root_children = if let Some(modal_id) = top_modal {
            vec![modal_id]
        } else {
            sem_children.remove(&WINDOW_ROOT_ID).unwrap_or_default()
        };

        let mut reachable: HashSet<AkNodeId> = HashSet::new();
        {
            let mut q: Vec<AkNodeId> = root_children.clone();
            while let Some(id) = q.pop() {
                if reachable.insert(id)
                    && let Some(kids) = sem_children.get(&id)
                {
                    q.extend(kids.iter().copied());
                }
            }
        }

        let mut out_nodes: HashMap<AkNodeId, Node> = HashMap::with_capacity(reachable.len() + 2);

        if let Some(ann) = &self.announcement {
            let mut live_node = Node::new(Role::Status);
            live_node.set_live(if ann.polite {
                Live::Polite
            } else {
                Live::Assertive
            });
            live_node.set_live_atomic();
            live_node.set_label(ann.message.clone());
            live_node.set_bounds(Rect::new(0.0, 0.0, 1.0, 1.0));
            out_nodes.insert(LIVE_ANNOUNCER_ID, live_node);
            root_children.push(LIVE_ANNOUNCER_ID);
        }

        let mut window_node = Node::new(Role::Window);
        if !self.title.is_empty() {
            window_node.set_label(self.title.clone());
        }
        window_node.set_transform(Affine::scale(f64::from(dpr)));
        window_node.set_bounds(Rect::new(
            0.0,
            0.0,
            f64::from(graph.root_layout_size[0]),
            f64::from(graph.root_layout_size[1]),
        ));
        if !root_children.is_empty() {
            window_node.set_children(root_children);
        }
        out_nodes.insert(WINDOW_ROOT_ID, window_node);

        for entry in included {
            if !reachable.contains(&entry.ak_id) {
                continue;
            }
            let Some(mut spec) = self.semantics.get(&entry.ui_node).cloned() else {
                continue;
            };
            if let Some(merged_label) = entry.merged_label_override {
                spec.label = Some(merged_label);
            }
            if entry.inside_scroll_view && !spec.actions.contains(&Action::ScrollIntoView) {
                spec.actions.push(Action::ScrollIntoView);
            }
            if let Some((_, off)) = entry.scroll_content_wrapper {
                spec.clips_children = true;
                if spec.scroll_x.is_none() {
                    spec.scroll_x = Some(round_subpixel(off[0]));
                }
                if spec.scroll_y.is_none() {
                    spec.scroll_y = Some(round_subpixel(off[1]));
                }
            }

            let size = graph
                .node_sizes
                .get(&entry.ui_node)
                .copied()
                .unwrap_or([0.0, 0.0]);
            let world_rect = compute_node_world_rect(&snapshot, entry.ui_node, size)?;
            // Compensate ancestor `ScrollView` content wrapper transform so child bounds remain
            // invariant (0 child diffs!) while scrolling at 120Hz.
            let compensated_rect = compensate_scroll_offset(world_rect, entry.anc_scroll_offset);
            let mut ak_node = build_accesskit_node(&spec, compensated_rect);

            let mut children = sem_children.remove(&entry.ak_id).unwrap_or_default();
            if let Some((content_id, off)) = entry.scroll_content_wrapper {
                let mut content_node = Node::new(Role::GenericContainer);
                content_node.set_transform(Affine::translate(Vec2::new(
                    -round_subpixel(off[0]),
                    -round_subpixel(off[1]),
                )));
                let content_kids = sem_children.remove(&content_id).unwrap_or_default();
                if !content_kids.is_empty() {
                    content_node.set_children(content_kids);
                }
                out_nodes.insert(content_id, content_node);
            }

            if !spec.text_runs.is_empty() {
                let mut run_ids = Vec::with_capacity(spec.text_runs.len());
                for (run_idx, run) in spec.text_runs.iter().enumerate() {
                    let run_id = self.mapper.get_or_insert_text_run(entry.ui_node, run_idx);
                    let run_world_rect =
                        compute_local_rect_in_world(&snapshot, entry.ui_node, run.local_bounds)?;
                    let run_comp = compensate_scroll_offset(run_world_rect, entry.anc_scroll_offset);
                    let run_node = build_text_run_node(run, run_comp);
                    out_nodes.insert(run_id, run_node);
                    run_ids.push(run_id);
                    children.push(run_id);
                }
                if let Some(sel) = spec.text_selection
                    && let (Some(&anchor_id), Some(&focus_id)) =
                        (run_ids.get(sel.anchor_run), run_ids.get(sel.focus_run))
                {
                    ak_node.set_text_selection(TextSelection {
                        anchor: TextPosition {
                            node: anchor_id,
                            character_index: sel.anchor_offset,
                        },
                        focus: TextPosition {
                            node: focus_id,
                            character_index: sel.focus_offset,
                        },
                    });
                }
            }

            if !children.is_empty() {
                ak_node.set_children(children);
            }
            out_nodes.insert(entry.ak_id, ak_node);
        }

        let resolved_focus = self
            .focus
            .and_then(|ui| self.mapper.ui_to_ak.get(&ui).copied())
            .filter(|id| out_nodes.contains_key(id))
            .unwrap_or(WINDOW_ROOT_ID);

        Ok((out_nodes, resolved_focus, graph.spatial_version))
    }
}

#[inline]
fn round_subpixel(v: f64) -> f64 {
    if !v.is_finite() {
        0.0
    } else {
        (v * 100.0).round() / 100.0
    }
}

#[inline]
fn compensate_scroll_offset(rect: Rect, anc_scroll: [f64; 2]) -> Rect {
    Rect::new(
        round_subpixel(rect.x0 + anc_scroll[0]),
        round_subpixel(rect.y0 + anc_scroll[1]),
        round_subpixel(rect.x1 + anc_scroll[0]),
        round_subpixel(rect.y1 + anc_scroll[1]),
    )
}

fn validate_dpr(dpr: f32) -> Result<(), A11yError> {
    if !dpr.is_finite() || dpr <= 0.0 {
        return Err(A11yError::InvalidDpr(dpr));
    }
    Ok(())
}

fn compute_node_world_rect(
    snapshot: &SpatialSnapshot<'_>,
    node: NodeId,
    size: [f32; 2],
) -> Result<Rect, A11yError> {
    let w = size[0].max(0.0);
    let h = size[1].max(0.0);
    if w > 0.0 && h > 0.0 {
        let mapped = snapshot.map_rect(Some(node), None, sk::Rect::from_wh(w, h))?;
        Ok(Rect::new(
            f64::from(mapped.left),
            f64::from(mapped.top),
            f64::from(mapped.right),
            f64::from(mapped.bottom),
        ))
    } else {
        let pt = snapshot.map_point(Some(node), None, sk::Point::new(0.0, 0.0))?;
        Ok(Rect::new(
            f64::from(pt.x),
            f64::from(pt.y),
            f64::from(pt.x + w),
            f64::from(pt.y + h),
        ))
    }
}

fn compute_local_rect_in_world(
    snapshot: &SpatialSnapshot<'_>,
    node: NodeId,
    local_bounds: [f32; 4],
) -> Result<Rect, A11yError> {
    let r = sk::Rect::from_ltrb(
        local_bounds[0],
        local_bounds[1],
        local_bounds[2],
        local_bounds[3],
    )
    .sorted();
    if !r.is_empty() {
        let mapped = snapshot.map_rect(Some(node), None, r)?;
        Ok(Rect::new(
            f64::from(mapped.left),
            f64::from(mapped.top),
            f64::from(mapped.right),
            f64::from(mapped.bottom),
        ))
    } else {
        let pt = snapshot.map_point(Some(node), None, sk::Point::new(r.left, r.top))?;
        Ok(Rect::new(
            f64::from(pt.x),
            f64::from(pt.y),
            f64::from(pt.x),
            f64::from(pt.y),
        ))
    }
}

fn build_accesskit_node(spec: &SemanticNode, bounds: Rect) -> Node {
    let mut node = Node::new(spec.role);
    node.set_bounds(bounds);

    if let Some(label) = &spec.label {
        node.set_label(label.clone());
    }
    if let Some(value) = &spec.value {
        node.set_value(value.clone());
    }
    if let Some(description) = &spec.description {
        node.set_description(description.clone());
    }
    if let Some(placeholder) = &spec.placeholder {
        node.set_placeholder(placeholder.clone());
    }
    if let Some(role_desc) = &spec.role_description {
        node.set_role_description(role_desc.clone());
    }
    if let Some(toggled) = spec.toggled {
        node.set_toggled(toggled);
    }
    if let Some(selected) = spec.selected {
        node.set_selected(selected);
    }
    if let Some(expanded) = spec.expanded {
        node.set_expanded(expanded);
    }
    if spec.disabled {
        node.set_disabled();
    }
    if spec.read_only {
        node.set_read_only();
    }
    if spec.modal {
        node.set_modal();
    }
    if spec.clips_children {
        node.set_clips_children();
    }
    if let Some(level) = spec.level {
        node.set_level(level);
    }
    if let Some(live) = spec.live {
        node.set_live(live);
    }
    if let Some(v) = spec.numeric_value {
        node.set_numeric_value(v);
    }
    if let Some(v) = spec.min_numeric_value {
        node.set_min_numeric_value(v);
    }
    if let Some(v) = spec.max_numeric_value {
        node.set_max_numeric_value(v);
    }
    if let Some(v) = spec.numeric_value_step {
        node.set_numeric_value_step(v);
    }
    if let Some(v) = spec.scroll_x {
        node.set_scroll_x(v);
    }
    if let Some(v) = spec.scroll_x_min {
        node.set_scroll_x_min(v);
    }
    if let Some(v) = spec.scroll_x_max {
        node.set_scroll_x_max(v);
    }
    if let Some(v) = spec.scroll_y {
        node.set_scroll_y(v);
    }
    if let Some(v) = spec.scroll_y_min {
        node.set_scroll_y_min(v);
    }
    if let Some(v) = spec.scroll_y_max {
        node.set_scroll_y_max(v);
    }
    for &action in &spec.actions {
        node.add_action(action);
    }
    node
}

fn build_text_run_node(run: &TextRunSpec, bounds: Rect) -> Node {
    let mut node = Node::new(Role::TextRun);
    node.set_bounds(bounds);
    node.set_value(run.text.clone());
    node.set_text_direction(run.direction);
    if !run.character_lengths.is_empty() {
        node.set_character_lengths(run.character_lengths.clone());
    }
    if !run.character_positions.is_empty() {
        node.set_character_positions(run.character_positions.clone());
    }
    if !run.character_widths.is_empty() {
        node.set_character_widths(run.character_widths.clone());
    }
    if !run.word_starts.is_empty() {
        node.set_word_starts(run.word_starts.clone());
    }
    node
}

/// Parses a camelCase or PascalCase AccessKit [`Role`] name (used by JS adapters and protocol bridges).
pub fn parse_role_name(name: &str) -> Result<Role, A11yError> {
    let normalized = name.trim();
    match normalized {
        "window" | "Window" => Ok(Role::Window),
        "genericContainer" | "GenericContainer" | "container" => Ok(Role::GenericContainer),
        "group" | "Group" => Ok(Role::Group),
        "region" | "Region" => Ok(Role::Region),
        "main" | "Main" => Ok(Role::Main),
        "navigation" | "Navigation" => Ok(Role::Navigation),
        "toolbar" | "Toolbar" => Ok(Role::Toolbar),
        "dialog" | "Dialog" => Ok(Role::Dialog),
        "alertDialog" | "AlertDialog" => Ok(Role::AlertDialog),
        "alert" | "Alert" => Ok(Role::Alert),
        "status" | "Status" => Ok(Role::Status),
        "button" | "Button" => Ok(Role::Button),
        "defaultButton" | "DefaultButton" => Ok(Role::DefaultButton),
        "link" | "Link" => Ok(Role::Link),
        "checkBox" | "checkbox" | "CheckBox" => Ok(Role::CheckBox),
        "switch" | "Switch" => Ok(Role::Switch),
        "radioButton" | "RadioButton" => Ok(Role::RadioButton),
        "radioGroup" | "RadioGroup" => Ok(Role::RadioGroup),
        "slider" | "Slider" => Ok(Role::Slider),
        "progressIndicator" | "ProgressIndicator" => Ok(Role::ProgressIndicator),
        "spinButton" | "SpinButton" => Ok(Role::SpinButton),
        "tabList" | "TabList" => Ok(Role::TabList),
        "tab" | "Tab" => Ok(Role::Tab),
        "tabPanel" | "TabPanel" => Ok(Role::TabPanel),
        "list" | "List" => Ok(Role::List),
        "listItem" | "ListItem" => Ok(Role::ListItem),
        "scrollView" | "ScrollView" => Ok(Role::ScrollView),
        "label" | "Label" => Ok(Role::Label),
        "heading" | "Heading" => Ok(Role::Heading),
        "paragraph" | "Paragraph" => Ok(Role::Paragraph),
        "image" | "Image" => Ok(Role::Image),
        "video" | "Video" => Ok(Role::Video),
        "textInput" | "TextInput" => Ok(Role::TextInput),
        "multilineTextInput" | "MultilineTextInput" => Ok(Role::MultilineTextInput),
        "searchInput" | "SearchInput" => Ok(Role::SearchInput),
        "passwordInput" | "PasswordInput" => Ok(Role::PasswordInput),
        "search" | "Search" => Ok(Role::Search),
        "article" | "Article" => Ok(Role::Article),
        "menu" | "Menu" => Ok(Role::Menu),
        "menuItem" | "MenuItem" => Ok(Role::MenuItem),
        "tooltip" | "Tooltip" => Ok(Role::Tooltip),
        _ => Err(A11yError::InvalidProtocol(format!(
            "unsupported accessibility role '{name}'"
        ))),
    }
}

/// Parses a camelCase or PascalCase AccessKit [`Action`] name.
pub fn parse_action_name(name: &str) -> Result<Action, A11yError> {
    match name.trim() {
        "click" | "Click" => Ok(Action::Click),
        "focus" | "Focus" => Ok(Action::Focus),
        "blur" | "Blur" => Ok(Action::Blur),
        "collapse" | "Collapse" => Ok(Action::Collapse),
        "expand" | "Expand" => Ok(Action::Expand),
        "increment" | "Increment" => Ok(Action::Increment),
        "decrement" | "Decrement" => Ok(Action::Decrement),
        "setValue" | "SetValue" => Ok(Action::SetValue),
        "replaceSelectedText" | "ReplaceSelectedText" => Ok(Action::ReplaceSelectedText),
        "setTextSelection" | "SetTextSelection" => Ok(Action::SetTextSelection),
        "scrollUp" | "ScrollUp" => Ok(Action::ScrollUp),
        "scrollDown" | "ScrollDown" => Ok(Action::ScrollDown),
        "scrollLeft" | "ScrollLeft" => Ok(Action::ScrollLeft),
        "scrollRight" | "ScrollRight" => Ok(Action::ScrollRight),
        "scrollIntoView" | "ScrollIntoView" => Ok(Action::ScrollIntoView),
        "showContextMenu" | "ShowContextMenu" => Ok(Action::ShowContextMenu),
        _ => Err(A11yError::InvalidProtocol(format!(
            "unsupported accessibility action '{name}'"
        ))),
    }
}

/// Returns the canonical camelCase protocol name for an AccessKit [`Action`].
#[must_use]
pub fn action_name(action: Action) -> &'static str {
    match action {
        Action::Click => "click",
        Action::Focus => "focus",
        Action::Blur => "blur",
        Action::Collapse => "collapse",
        Action::Expand => "expand",
        Action::Increment => "increment",
        Action::Decrement => "decrement",
        Action::SetValue => "setValue",
        Action::ReplaceSelectedText => "replaceSelectedText",
        Action::SetTextSelection => "setTextSelection",
        Action::ScrollUp => "scrollUp",
        Action::ScrollDown => "scrollDown",
        Action::ScrollLeft => "scrollLeft",
        Action::ScrollRight => "scrollRight",
        Action::ScrollIntoView => "scrollIntoView",
        Action::ShowContextMenu => "showContextMenu",
        _ => "other",
    }
}

/// Parses a [`Toggled`] state name (`"false"`, `"true"`, `"mixed"`).
pub fn parse_toggled_name(name: &str) -> Result<Toggled, A11yError> {
    match name.trim() {
        "false" | "False" => Ok(Toggled::False),
        "true" | "True" => Ok(Toggled::True),
        "mixed" | "Mixed" => Ok(Toggled::Mixed),
        _ => Err(A11yError::InvalidProtocol(format!(
            "invalid toggled value '{name}'"
        ))),
    }
}

/// Parses a [`Live`] region politeness name (`"off"`, `"polite"`, `"assertive"`).
pub fn parse_live_name(name: &str) -> Result<Live, A11yError> {
    match name.trim() {
        "off" | "Off" => Ok(Live::Off),
        "polite" | "Polite" => Ok(Live::Polite),
        "assertive" | "Assertive" => Ok(Live::Assertive),
        _ => Err(A11yError::InvalidProtocol(format!(
            "invalid live politeness '{name}'"
        ))),
    }
}

/// Builds a native [`ActionRequest`] from protocol arguments (shared by Web Emscripten bridge and
/// headless/test drivers).
pub fn build_action_request(
    target_id: u64,
    action_str: &str,
    text_value: Option<&str>,
    numeric_value: Option<f64>,
) -> Result<ActionRequest, A11yError> {
    let action = parse_action_name(action_str)?;
    let data = if let Some(num) = numeric_value {
        if !num.is_finite() {
            return Err(A11yError::InvalidValue(
                "numeric action payload must be finite",
            ));
        }
        Some(ActionData::NumericValue(num))
    } else {
        text_value.map(|s| ActionData::Value(s.to_owned().into_boxed_str()))
    };

    Ok(ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: AkNodeId(target_id),
        data,
    })
}
