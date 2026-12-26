//! Pure-Rust Web ARIA DOM diff adapter built directly on `accesskit_consumer::Tree`.
//!
//! Because AccessKit does not yet ship an official Web adapter—and LIM's Web target compiles via
//! `wasm32-unknown-emscripten` rather than `wasm-bindgen`—this module consumes standard
//! `accesskit::TreeUpdate` packets in Rust, computes deterministic incremental ARIA DOM mutations,
//! and serializes them to compact UTF-8 JSON for `shells/web/lim_web_host.js` to apply onto a
//! lazily-activated semantic overlay layer.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use accesskit::{Action, Live, NodeId as AkNodeId, Role, Toggled, TreeUpdate};
use accesskit_consumer::{
    FilterResult, FullNodeId, NodeRef, Tree, TreeChangeHandler, common_filter,
};

use crate::{A11yError, action_name};

/// Minimal HTML element tag recommended for a semantic ARIA node in the Web overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomTag {
    /// `<div role="...">`
    Div,
    /// `<button>`
    Button,
    /// `<input type="text">`
    InputText,
    /// `<input type="search">`
    InputSearch,
    /// `<input type="range">`
    InputRange,
    /// `<input type="checkbox">`
    InputCheckbox,
    /// `<textarea>`
    Textarea,
    /// `<a>`
    Anchor,
}

impl DomTag {
    /// Lowercase HTML tag name.
    #[inline]
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Div => "div",
            Self::Button => "button",
            Self::InputText | Self::InputSearch | Self::InputRange | Self::InputCheckbox => "input",
            Self::Textarea => "textarea",
            Self::Anchor => "a",
        }
    }

    /// Optional HTML `type="..."` attribute for `<input>` tags.
    #[inline]
    #[must_use]
    pub const fn input_type(self) -> Option<&'static str> {
        match self {
            Self::InputText => Some("text"),
            Self::InputSearch => Some("search"),
            Self::InputRange => Some("range"),
            Self::InputCheckbox => Some("checkbox"),
            _ => None,
        }
    }
}

/// Complete snapshot of a single ARIA DOM node emitted inside [`DomMutation::UpsertNode`].
#[derive(Debug, Clone, PartialEq)]
pub struct DomNodeSnapshot {
    /// Stable AccessKit node ID.
    pub id: u64,
    /// Parent AccessKit node ID (`None` for the root container).
    pub parent_id: Option<u64>,
    /// Position among filtered sibling elements under `parent_id`.
    pub index: usize,
    /// Recommended HTML tag.
    pub tag: DomTag,
    /// Explicit WAI-ARIA role string (`None` when implicit from native HTML tag).
    pub aria_role: Option<&'static str>,
    /// Accessible label (`aria-label` or text content).
    pub label: Option<String>,
    /// Textual value (`value` or `aria-valuetext`).
    pub value: Option<String>,
    /// Accessible description (`aria-description`).
    pub description: Option<String>,
    /// Input placeholder.
    pub placeholder: Option<String>,
    /// Localized custom role description (`aria-roledescription`).
    pub role_description: Option<String>,
    /// Viewport-relative logical CSS rect `[x, y, width, height]`.
    pub rect_css: [f64; 4],
    /// Disabled state (`aria-disabled` / `disabled`).
    pub disabled: bool,
    /// Read-only state (`aria-readonly` / `readOnly`).
    pub read_only: bool,
    /// Checked/pressed state (`"false"`, `"true"`, `"mixed"`).
    pub checked: Option<&'static str>,
    /// Selected state (`aria-selected`).
    pub selected: Option<bool>,
    /// Expanded state (`aria-expanded`).
    pub expanded: Option<bool>,
    /// Modal dialog flag (`aria-modal`).
    pub modal: bool,
    /// Whether the element should receive keyboard focus (`tabIndex = 0` vs `-1`).
    pub focusable: bool,
    /// Live region politeness (`"polite"` or `"assertive"`).
    pub live: Option<&'static str>,
    /// Heading/outline level (`aria-level`).
    pub level: Option<usize>,
    /// Numeric value (`aria-valuenow`).
    pub numeric_value: Option<f64>,
    /// Minimum numeric value (`aria-valuemin`).
    pub numeric_min: Option<f64>,
    /// Maximum numeric value (`aria-valuemax`).
    pub numeric_max: Option<f64>,
    /// Step size (`step`).
    pub numeric_step: Option<f64>,
    /// Supported camelCase AccessKit action names.
    pub actions: Vec<&'static str>,
}

/// Deterministic incremental mutation emitted by [`WebDomAdapter`].
#[derive(Debug, Clone, PartialEq)]
pub enum DomMutation {
    /// Initializes or updates the semantic root container.
    SetRoot {
        /// Root AccessKit ID.
        id: u64,
        /// Window accessible title.
        label: Option<String>,
        /// Logical CSS viewport width.
        width: f64,
        /// Logical CSS viewport height.
        height: f64,
    },
    /// Inserts or updates a semantic ARIA element.
    UpsertNode(Box<DomNodeSnapshot>),
    /// Removes an obsolete semantic ARIA element.
    RemoveNode {
        /// Removed AccessKit ID.
        id: u64,
    },
    /// Synchronizes DOM focus to the active AccessKit focus node (`None` if root/unfocused).
    SetFocus {
        /// Focused AccessKit ID.
        id: Option<u64>,
    },
}

fn web_filter(node: &NodeRef<'_>) -> FilterResult {
    // TextRun children are already summarized on their parent TextInput/Label in ARIA DOM; keep
    // them out of the HTML shadow overlay so screen readers do not duplicate text nodes.
    if node.role() == Role::TextRun {
        return FilterResult::ExcludeSubtree;
    }
    common_filter(node)
}

#[derive(Default)]
struct ChangeCollector {
    added: BTreeSet<u64>,
    updated: BTreeSet<u64>,
    removed: BTreeSet<u64>,
    focus_changed: bool,
}

impl TreeChangeHandler for ChangeCollector {
    fn node_added(&mut self, node: &NodeRef<'_>) {
        let (id, _) = node.locate();
        self.added.insert(id.0);
    }

    fn node_updated(&mut self, _old_node: &NodeRef<'_>, new_node: &NodeRef<'_>) {
        let (id, _) = new_node.locate();
        self.updated.insert(id.0);
    }

    fn focus_moved(&mut self, _old_node: Option<&NodeRef<'_>>, _new_node: Option<&NodeRef<'_>>) {
        self.focus_changed = true;
    }

    fn node_removed(&mut self, node: &NodeRef<'_>) {
        let (id, _) = node.locate();
        self.removed.insert(id.0);
    }
}

/// Stateful consumer converting incremental `accesskit::TreeUpdate`s into minimal ARIA DOM diffs.
#[derive(Debug, Default)]
pub struct WebDomAdapter {
    tree: Option<Tree>,
    dpr: f64,
    emitted: HashMap<u64, DomNodeSnapshot>,
    emitted_root: Option<(u64, Option<String>, f64, f64)>,
    emitted_focus: Option<u64>,
}

impl WebDomAdapter {
    /// Creates an uninitialized [`WebDomAdapter`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            tree: None,
            dpr: 1.0,
            emitted: HashMap::new(),
            emitted_root: None,
            emitted_focus: None,
        }
    }

    /// Returns `true` once an initial tree has been installed.
    #[inline]
    #[must_use]
    pub fn is_initialized(&self) -> bool {
        self.tree.is_some()
    }

    /// Resets the consumer state (e.g. on deactivation or host reset).
    pub fn reset(&mut self) {
        self.tree = None;
        self.emitted.clear();
        self.emitted_root = None;
        self.emitted_focus = None;
    }

    /// Applies an initial or incremental [`TreeUpdate`] and returns the minimal ordered list of
    /// [`DomMutation`] operations required to synchronize the browser's ARIA overlay.
    pub fn apply_update(
        &mut self,
        update: TreeUpdate,
        dpr: f32,
        is_host_focused: bool,
    ) -> Result<Vec<DomMutation>, A11yError> {
        if !dpr.is_finite() || dpr <= 0.0 {
            return Err(A11yError::InvalidDpr(dpr));
        }
        self.dpr = f64::from(dpr);

        let mut collector = ChangeCollector::default();
        match &mut self.tree {
            None => {
                if update.tree.is_none() {
                    return Err(A11yError::InvalidProtocol(
                        "initial WebDomAdapter TreeUpdate must include TreeInfo".into(),
                    ));
                }
                self.tree = Some(Tree::new(update, is_host_focused));
            }
            Some(tree) => {
                tree.update_and_process_changes(update, &mut collector);
            }
        }

        Ok(self.reconcile_mutations())
    }

    /// Updates host window focus state and returns any focus mutation.
    pub fn set_host_focused(&mut self, is_focused: bool) -> Vec<DomMutation> {
        let Some(tree) = &mut self.tree else {
            return Vec::new();
        };
        let mut collector = ChangeCollector::default();
        tree.update_host_focus_state_and_process_changes(is_focused, &mut collector);
        self.reconcile_mutations()
    }

    /// Number of currently projected ARIA DOM child nodes (excluding the root container).
    #[inline]
    #[must_use]
    pub fn live_node_count(&self) -> usize {
        self.emitted.len()
    }

    /// Looks up the latest emitted snapshot for `id` (useful for tests and inspection).
    #[must_use]
    pub fn node_snapshot(&self, id: u64) -> Option<&DomNodeSnapshot> {
        self.emitted.get(&id)
    }

    fn reconcile_mutations(&mut self) -> Vec<DomMutation> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let state = tree.state();
        let root = state.root();
        let (root_id, _) = root.locate();
        let root_bbox = root
            .bounding_box()
            .map(|r| scale_rect_to_css(r, self.dpr))
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);
        let root_label = root.label();
        let next_root = (root_id.0, root_label.clone(), root_bbox[2], root_bbox[3]);

        let mut mutations = Vec::new();
        if self.emitted_root.as_ref() != Some(&next_root) {
            self.emitted_root = Some(next_root);
            mutations.push(DomMutation::SetRoot {
                id: root_id.0,
                label: root_label,
                width: root_bbox[2],
                height: root_bbox[3],
            });
        }

        // Collect all live filtered nodes in pre-order so parents always precede children.
        let mut live_order: Vec<DomNodeSnapshot> = Vec::new();
        let mut live_map: HashMap<u64, DomNodeSnapshot> = HashMap::new();
        collect_filtered_subtree(root, root_id.0, self.dpr, &mut live_order, &mut live_map);

        // 1. Emit removals for obsolete nodes first (deterministic ascending ID order).
        let mut stale_ids: Vec<u64> = self
            .emitted
            .keys()
            .copied()
            .filter(|id| !live_map.contains_key(id))
            .collect();
        stale_ids.sort_unstable();
        for id in stale_ids {
            self.emitted.remove(&id);
            mutations.push(DomMutation::RemoveNode { id });
        }

        // 2. Emit upserts in pre-order for newly added or modified nodes.
        for snap in live_order {
            let changed = self.emitted.get(&snap.id) != Some(&snap);
            if changed {
                self.emitted.insert(snap.id, snap.clone());
                mutations.push(DomMutation::UpsertNode(Box::new(snap)));
            }
        }

        // 3. Emit focus synchronization if focus changed.
        let next_focus = state
            .focus()
            .map(|n| n.locate().0.0)
            .filter(|id| *id != root_id.0 && self.emitted.contains_key(id));
        if next_focus != self.emitted_focus {
            self.emitted_focus = next_focus;
            mutations.push(DomMutation::SetFocus { id: next_focus });
        }

        mutations
    }
}

fn collect_filtered_subtree(
    parent: NodeRef<'_>,
    parent_id: u64,
    dpr: f64,
    out_order: &mut Vec<DomNodeSnapshot>,
    out_map: &mut HashMap<u64, DomNodeSnapshot>,
) {
    for (index, child) in parent.filtered_children(&web_filter).enumerate() {
        let (child_id, _) = child.locate();
        let snap = build_dom_snapshot(&child, Some(parent_id), index, dpr);
        out_order.push(snap.clone());
        out_map.insert(child_id.0, snap);
        collect_filtered_subtree(child, child_id.0, dpr, out_order, out_map);
    }
}

fn scale_rect_to_css(rect: accesskit::Rect, dpr: f64) -> [f64; 4] {
    let inv = 1.0 / dpr;
    let x = rect.x0 * inv;
    let y = rect.y0 * inv;
    let w = (rect.x1 - rect.x0).max(0.0) * inv;
    let h = (rect.y1 - rect.y0).max(0.0) * inv;
    [
        round_css(x),
        round_css(y),
        round_css(w),
        round_css(h),
    ]
}

#[inline]
fn round_css(v: f64) -> f64 {
    if !v.is_finite() {
        0.0
    } else {
        (v * 100.0).round() / 100.0
    }
}

fn map_role_to_html(role: Role) -> (DomTag, Option<&'static str>) {
    match role {
        Role::Button | Role::DefaultButton => (DomTag::Button, None),
        Role::Link => (DomTag::Anchor, None),
        Role::TextInput | Role::PasswordInput => (DomTag::InputText, None),
        Role::SearchInput => (DomTag::InputSearch, None),
        Role::MultilineTextInput => (DomTag::Textarea, None),
        Role::Slider => (DomTag::InputRange, None),
        Role::CheckBox => (DomTag::InputCheckbox, None),
        Role::Switch => (DomTag::Button, Some("switch")),
        Role::RadioButton => (DomTag::Button, Some("radio")),
        Role::RadioGroup => (DomTag::Div, Some("radiogroup")),
        Role::TabList => (DomTag::Div, Some("tablist")),
        Role::Tab => (DomTag::Button, Some("tab")),
        Role::TabPanel => (DomTag::Div, Some("tabpanel")),
        Role::Dialog => (DomTag::Div, Some("dialog")),
        Role::AlertDialog => (DomTag::Div, Some("alertdialog")),
        Role::Alert => (DomTag::Div, Some("alert")),
        Role::Status => (DomTag::Div, Some("status")),
        Role::Navigation => (DomTag::Div, Some("navigation")),
        Role::Main => (DomTag::Div, Some("main")),
        Role::Region | Role::ScrollView => (DomTag::Div, Some("region")),
        Role::Group => (DomTag::Div, Some("group")),
        Role::Toolbar => (DomTag::Div, Some("toolbar")),
        Role::Search => (DomTag::Div, Some("search")),
        Role::List => (DomTag::Div, Some("list")),
        Role::ListItem => (DomTag::Div, Some("listitem")),
        Role::Heading => (DomTag::Div, Some("heading")),
        Role::Image => (DomTag::Div, Some("img")),
        Role::ProgressIndicator => (DomTag::Div, Some("progressbar")),
        Role::SpinButton => (DomTag::Div, Some("spinbutton")),
        Role::Menu => (DomTag::Div, Some("menu")),
        Role::MenuItem => (DomTag::Button, Some("menuitem")),
        Role::Tooltip => (DomTag::Div, Some("tooltip")),
        Role::Article => (DomTag::Div, Some("article")),
        Role::Label | Role::Paragraph => (DomTag::Div, None),
        _ => (DomTag::Div, None),
    }
}

fn build_dom_snapshot(
    node: &NodeRef<'_>,
    parent_id: Option<u64>,
    index: usize,
    dpr: f64,
) -> DomNodeSnapshot {
    let (id, _) = node.locate();
    let (tag, aria_role) = map_role_to_html(node.role());
    let rect_css = node
        .bounding_box()
        .map(|r| scale_rect_to_css(r, dpr))
        .unwrap_or([0.0, 0.0, 0.0, 0.0]);

    let checked = node.toggled().map(|t| match t {
        Toggled::False => "false",
        Toggled::True => "true",
        Toggled::Mixed => "mixed",
    });

    let live = match node.live() {
        Live::Off => None,
        Live::Polite => Some("polite"),
        Live::Assertive => Some("assertive"),
    };

    let candidate_actions = [
        Action::Click,
        Action::Focus,
        Action::Blur,
        Action::Increment,
        Action::Decrement,
        Action::SetValue,
        Action::ScrollUp,
        Action::ScrollDown,
        Action::ScrollLeft,
        Action::ScrollRight,
        Action::ScrollIntoView,
    ];
    let mut actions = Vec::new();
    for action in candidate_actions {
        if node.supports_action(action, &web_filter) {
            actions.push(action_name(action));
        }
    }

    let focusable = !node.is_disabled()
        && (node.is_focusable(&web_filter)
            || actions.contains(&"click")
            || actions.contains(&"focus")
            || matches!(
                node.role(),
                Role::Button
                    | Role::DefaultButton
                    | Role::Tab
                    | Role::Slider
                    | Role::Switch
                    | Role::CheckBox
                    | Role::TextInput
                    | Role::SearchInput
                    | Role::MultilineTextInput
                    | Role::Link
            ));

    DomNodeSnapshot {
        id: id.0,
        parent_id,
        index,
        tag,
        aria_role,
        label: node.label(),
        value: node.value(),
        description: node.description(),
        placeholder: node.placeholder().map(ToOwned::to_owned),
        role_description: node.role_description().map(ToOwned::to_owned),
        rect_css,
        disabled: node.is_disabled(),
        read_only: node.is_read_only(),
        checked,
        selected: node.is_selected(),
        expanded: node.data().is_expanded(),
        modal: node.is_modal(),
        focusable,
        live,
        level: node.level(),
        numeric_value: node.numeric_value(),
        numeric_min: node.min_numeric_value(),
        numeric_max: node.max_numeric_value(),
        numeric_step: node.numeric_value_step(),
        actions,
    }
}

/// Serializes a batch of [`DomMutation`]s to compact UTF-8 JSON (zero external `serde`
/// dependency, strict JSON string escaping).
#[must_use]
pub fn mutations_to_json(mutations: &[DomMutation]) -> String {
    let mut out = String::with_capacity(mutations.len() * 192 + 2);
    out.push('[');
    for (i, m) in mutations.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        match m {
            DomMutation::SetRoot {
                id,
                label,
                width,
                height,
            } => {
                let _ = write!(out, r#"{{"op":"setRoot","id":{id},"label":"#);
                push_opt_json_str(&mut out, label.as_deref());
                let _ = write!(out, r#","width":{width},"height":{height}}}"#);
            }
            DomMutation::RemoveNode { id } => {
                let _ = write!(out, r#"{{"op":"remove","id":{id}}}"#);
            }
            DomMutation::SetFocus { id } => {
                out.push_str(r#"{"op":"focus","id":"#);
                match id {
                    Some(v) => {
                        let _ = write!(out, "{v}");
                    }
                    None => out.push_str("null"),
                }
                out.push('}');
            }
            DomMutation::UpsertNode(n) => {
                let _ = write!(
                    out,
                    r#"{{"op":"upsert","id":{},"parentId":"#,
                    n.id
                );
                match n.parent_id {
                    Some(p) => {
                        let _ = write!(out, "{p}");
                    }
                    None => out.push_str("null"),
                }
                let _ = write!(out, r#","index":{},"tag":"#, n.index);
                push_json_str(&mut out, n.tag.as_str());
                out.push_str(r#","inputType":"#);
                push_opt_json_str(&mut out, n.tag.input_type());
                out.push_str(r#","role":"#);
                push_opt_json_str(&mut out, n.aria_role);
                out.push_str(r#","label":"#);
                push_opt_json_str(&mut out, n.label.as_deref());
                out.push_str(r#","value":"#);
                push_opt_json_str(&mut out, n.value.as_deref());
                out.push_str(r#","description":"#);
                push_opt_json_str(&mut out, n.description.as_deref());
                out.push_str(r#","placeholder":"#);
                push_opt_json_str(&mut out, n.placeholder.as_deref());
                out.push_str(r#","roleDescription":"#);
                push_opt_json_str(&mut out, n.role_description.as_deref());
                let _ = write!(
                    out,
                    r#","rect":[{},{},{},{}],"disabled":{},"readOnly":{},"modal":{},"focusable":{}"#,
                    n.rect_css[0],
                    n.rect_css[1],
                    n.rect_css[2],
                    n.rect_css[3],
                    n.disabled,
                    n.read_only,
                    n.modal,
                    n.focusable,
                );
                out.push_str(r#","checked":"#);
                push_opt_json_str(&mut out, n.checked);
                out.push_str(r#","selected":"#);
                push_opt_bool(&mut out, n.selected);
                out.push_str(r#","expanded":"#);
                push_opt_bool(&mut out, n.expanded);
                out.push_str(r#","live":"#);
                push_opt_json_str(&mut out, n.live);
                out.push_str(r#","level":"#);
                match n.level {
                    Some(l) => {
                        let _ = write!(out, "{l}");
                    }
                    None => out.push_str("null"),
                }
                out.push_str(r#","numericValue":"#);
                push_opt_f64(&mut out, n.numeric_value);
                out.push_str(r#","numericMin":"#);
                push_opt_f64(&mut out, n.numeric_min);
                out.push_str(r#","numericMax":"#);
                push_opt_f64(&mut out, n.numeric_max);
                out.push_str(r#","numericStep":"#);
                push_opt_f64(&mut out, n.numeric_step);
                out.push_str(r#","actions":["#);
                for (ai, act) in n.actions.iter().enumerate() {
                    if ai > 0 {
                        out.push(',');
                    }
                    push_json_str(&mut out, act);
                }
                out.push_str("]}");
            }
        }
    }
    out.push(']');
    out
}

fn push_opt_json_str(out: &mut String, s: Option<&str>) {
    match s {
        Some(v) => push_json_str(out, v),
        None => out.push_str("null"),
    }
}

fn push_opt_bool(out: &mut String, v: Option<bool>) {
    match v {
        Some(true) => out.push_str("true"),
        Some(false) => out.push_str("false"),
        None => out.push_str("null"),
    }
}

fn push_opt_f64(out: &mut String, v: Option<f64>) {
    match v {
        Some(num) if num.is_finite() => {
            let _ = write!(out, "{num}");
        }
        _ => out.push_str("null"),
    }
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str(r#"\""#),
            '\\' => out.push_str(r#"\\"#),
            '\n' => out.push_str(r#"\n"#),
            '\r' => out.push_str(r#"\r"#),
            '\t' => out.push_str(r#"\t"#),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Ensures `FullNodeId` and `AkNodeId` remain aligned for consumer queries.
#[allow(dead_code)]
fn _assert_node_id_compat(_a: FullNodeId, _b: AkNodeId) {}
