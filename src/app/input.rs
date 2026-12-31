use super::*;
use lim_app_interaction::{
    DragAxis, DragPhase, InteractionIntent, NodeInteractionCapabilities, PointerDetail,
    PressEndReason,
};
use lim_host::EventResult;
use lim_input::{
    PointerEvent, PointerKind, PointerPhase, PointerSignal, ScrollUnit, pointer_buttons,
};
use lim_input_router::{HitTestEntry, PointerEvent as Contact};
use lim_scroll::ScrollAxes;
use lim_ui_core::UiEngine;
use skia_safe::Contains;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum Key {
    Back,
    Escape,
    Enter,
    Space,
    Tab,
    ShiftTab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Search,
    Refresh,
    Fullscreen,
    SelectAll,
}
#[derive(Default)]
pub(super) struct Editor {
    pub ime_policy: Option<(ime::Field, lim_input::ImeConfig)>,
    pub document: lim_text_input::TextEditingController,
    pub active: bool,
    pub composing: bool,
    pub all: bool,
    pub text: String,
    pub preedit: String,
    pub cursor: usize,
    pub anchor: Option<usize>,
}
impl Editor {
    pub fn input(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
            active: true,
            ..Self::default()
        }
    }
    pub fn from_route(route: &Route) -> Self {
        let mut e = Self::input(if route.name == "search" {
            s(&route.params["query"]).into()
        } else {
            String::new()
        });
        e.active = false;
        e
    }
    fn replace_selection(&mut self) -> bool {
        if self.all {
            self.text.clear();
            self.cursor = 0;
            self.all = false;
            self.anchor = None;
            return true;
        }
        if let Some(a) = self.anchor.take()
            && a != self.cursor
        {
            let start = a.min(self.cursor);
            self.text.replace_range(start..a.max(self.cursor), "");
            self.cursor = start;
            return true;
        }
        false
    }
    fn before(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |v| v.0)
    }
    fn after(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }
}
// A pull belongs to one contact. Both Home and Following require touch-down
// at rest at the top, before begin_drag cancels inertia or reaches the top.
enum Pull {
    Inactive,
    Active { armed: bool },
}
impl Pull {
    fn armed(&self) -> bool {
        match *self {
            Self::Active { armed } => armed,
            Self::Inactive => false,
        }
    }
}

const PULL_SLOP: f32 = 12.;
const PULL_TRIGGER: f32 = 120.;
const PULL_CANCEL: f32 = 90.;
const VIDEO_GESTURE_SLOP: f32 = 12.;

#[derive(Clone, Copy, Default)]
struct EdgeZone {
    top: bool,
    right: bool,
    bottom: bool,
    left: bool,
}

impl EdgeZone {
    fn any(self) -> bool {
        self.top || self.right || self.bottom || self.left
    }

    fn inward(self, axis: gesture::Axis, dx: f32, dy: f32) -> bool {
        match axis {
            gesture::Axis::Vertical => (self.top && dy > 0.) || (self.bottom && dy < 0.),
            gesture::Axis::Horizontal => (self.left && dx > 0.) || (self.right && dx < 0.),
            gesture::Axis::Any => {
                (self.top && dy > 0.)
                    || (self.bottom && dy < 0.)
                    || (self.left && dx > 0.)
                    || (self.right && dx < 0.)
            }
        }
    }
}

// A node id can expire between down and up during an ordinary frame.
// Only a currently mounted binding in the original input scope may dispatch.
#[derive(PartialEq, Eq)]
struct InputScope {
    page: u64,
    media: u64,
    menu: u64,
    modal: Option<std::mem::Discriminant<Modal>>,
    ts_overlay: Option<crate::script::TsOverlayKind>,
}
impl InputScope {
    fn current(app: &App) -> Self {
        Self {
            page: app.generation,
            media: app.media.controller_epoch,
            menu: app.menu_id,
            modal: app.modal.as_ref().map(std::mem::discriminant),
            ts_overlay: app.scene.script.ts_overlay_kind(),
        }
    }
}
pub(super) struct Pointer {
    scope: InputScope,
    scrub: bool,
    start: (f32, f32),
    last: (f32, f32),
    gesture: gesture::Gesture,
    at: Instant,
    target: Option<Target>,
    ts_target: Option<NodeId>,
    ts_drag_target: Option<NodeId>,
    ts_drag_pending: Option<(NodeId, DragAxis)>,
    ts_long_press_target: Option<NodeId>,
    ts_visual_path: Vec<NodeId>,
    ts_pressed: bool,
    ts_vertical: Option<u32>,
    ts_horizontal: Option<u32>,
    ts_scroll_id: Option<u32>,
    pointer_id: u64,
    pointer_kind: PointerKind,
    mapping: Option<(HitTestEntry, f32)>,
    defer_slider: bool,
    vertical: Option<&'static str>,
    horizontal: Option<&'static str>,
    lane: Option<&'static str>,
    pull: Pull,
    edge: EdgeZone,
    edge_blocked: bool,
    video: bool,
    context: Option<Action>,
    pub(super) down_ns: u64,
    pub(super) last_ts_ns: u64,
    video_active: bool,
    boost: Option<f64>,
    time: u64,
    volume: f32,
    start_brightness: f32,
    mutated_volume: bool,
    mutated_brightness: bool,
}
impl Pointer {
    // While pulling, a reversal retracts the indicator first. Only motion
    // past the original touch point goes back into the list's scroll physics.
    fn page_drag_y(&mut self, y: f32, at_top: bool) -> f32 {
        let dy = y - self.start.1;
        let delta = self.last.1 - y;
        match &mut self.pull {
            Pull::Active { armed } if at_top && dy > 0. => {
                *armed = dy >= PULL_TRIGGER || (*armed && dy > PULL_CANCEL);
                return 0.;
            }
            Pull::Active { .. } => {
                self.pull = Pull::Inactive;
                if at_top {
                    return delta.min(-dy);
                }
            }
            Pull::Inactive => {}
        }
        delta
    }

    pub(super) fn pull_indicator(&self) -> Option<(f32, bool)> {
        let offset = match self.pull {
            Pull::Active { .. }
                if self.lane == Some("page")
                    || (self.ts_scroll_id.is_some() && self.ts_scroll_id == self.ts_vertical) =>
            {
                let dy = self.last.1 - self.start.1;
                ((dy - PULL_SLOP) * 0.45).clamp(0., 84.)
            }
            _ => return None,
        };
        (offset > 0.).then_some((offset, self.pull.armed()))
    }
}
fn replace(v: &mut Value, text: &str) {
    match v {
        Value::String(t) if t == "$input" => *t = text.into(),
        Value::Array(a) => {
            for x in a {
                replace(x, text)
            }
        }
        Value::Object(o) => {
            for x in o.values_mut() {
                replace(x, text)
            }
        }
        _ => {}
    }
}
fn fill_input(a: &mut Action, text: &str) {
    match a {
        Action::Run(_, v) => replace(v, text),
        Action::Go(r) | Action::Replace(r) => replace(&mut r.params, text),
        Action::Confirm(_, a) => fill_input(a, text),
        _ => {}
    }
}
impl App {
    pub(super) fn reset_input(&mut self, engine: &mut UiEngine) {
        self.detach_ts_text_input();
        self.dismiss_ts_overlay(engine, true);
        self.close_input_session();
        self.forget_drawer();
        self.close_modal(false);
        self.pointer_cancel(engine);
        self.clear_ts_hover(engine);
        self.last_ts_click_node = None;
        self.focus = None;
        self.scene
            .script
            .a11y_store()
            .borrow_mut()
            .tree_mut()
            .set_focus(None);
        self.hover = None;
        self.editor = Editor::from_route(&self.screen.route);
        self.pip = false;
        self.media.fullscreen = false;
        self.media.locked = false;
        self.media.rect = None;
    }
    pub(super) fn focus_search(&mut self) {
        if !matches!(self.modal, Some(Modal::Input(..))) && self.screen.route.name != "search" {
            return;
        }
        if !self.editor.active {
            self.editor.active = true;
            self.editor.cursor = self.editor.text.len();
        }
        self.invalidate()
    }
    pub(super) fn cancel_suggestions(&mut self) {
        self.suggest_at = None;
        self.search_suggest_query.clear();
        self.search_suggest_composing = false;
        self.search_suggest_synced = false;
        self.search_suggest_direct = false;
        self.program_event(json!({"type":"blur"}));
    }
    pub(super) fn close_input_session(&mut self) {
        self.cancel_suggestions();
        self.release_ime();
    }
    pub(super) fn release_ime(&mut self) {
        let _ = self.host_io.close_ime(lim_input::ImeCloseReason::AppClosed);
        self.editor.composing = false;
    }
    pub(super) fn blur(&mut self) {
        self.detach_ts_text_input();
        self.close_input_session();
        self.editor.active = false;
        self.editor.preedit.clear();
        self.editor.all = false;
        self.invalidate()
    }
    pub fn wants_text(&self) -> bool {
        self.editor.active || self.active_ts_text_target().is_some()
    }
    pub fn input_text(&self) -> Option<&str> {
        if self.active_ts_text_target().is_some() {
            return Some(self.ts_input_text_cache.as_deref().unwrap_or(""));
        }
        self.editor.active.then_some(self.editor.text.as_str())
    }
    pub fn ime_position(&self) -> (f32, f32) {
        if self.modal.is_none()
            && self.screen.route.name == "search"
            && let Some(r) = self.scene.search_rect
        {
            return (r.left + 44., r.bottom.min(self.h - 10.));
        }
        let mut y = if self.modal.is_some() {
            self.h / 2.
        } else if self.screen.route.params["query"].is_null() {
            self.h * 0.22 + 120.
        } else {
            116.
        };
        y = y.min(self.h - 10.);
        ((self.w / 2. - 260.).max(26.), y)
    }
    pub fn pointer_active(&self) -> bool {
        let legacy = self.hover.as_ref().is_some_and(|h| {
            self.scene
                .bound(h)
                .is_some_and(|action| *action != Action::None || h.slider.is_some())
        });
        let ts = self.ts_hover.is_some_and(|node| {
            self.scene
                .script
                .interaction_registry()
                .borrow()
                .node_capabilities(node)
                .contains(NodeInteractionCapabilities::CLICK)
        });
        legacy || ts
    }

    pub(super) fn flush_ts_intents(&mut self, engine: &mut UiEngine) {
        use crate::bindings::ui_intents::UiIntent;
        let intents = self.scene.script.take_ui_intents();
        for intent in intents {
            let action = match intent {
                UiIntent::Retry { phase } => {
                    self.retry_current_load(phase);
                    continue;
                }
                UiIntent::Action(Action::Run("ui.menu.select", ref idx_val)) => {
                    let resolved = idx_val.as_u64().and_then(|idx| {
                        if let Some(Modal::Menu(items, _)) = &self.modal {
                            items.get(idx as usize).map(|b| b.action.clone())
                        } else {
                            None
                        }
                    });
                    if let Some(selected) = resolved {
                        self.dispatch(engine, selected);
                    }
                    continue;
                }
                UiIntent::Action(action) => action,
                UiIntent::SettingsAction(ref op) => {
                    crate::projections::settings::resolve_settings_action(op, &self.screen.page)
                }
                UiIntent::LoginAction(ref op) => {
                    crate::projections::account::resolve_login_action(op, &self.screen.page)
                }
                UiIntent::MessageAction(ref op) => {
                    crate::projections::messages::resolve_message_action(op, &self.screen.page)
                }
                UiIntent::DownloadAction(ref op) => {
                    crate::projections::downloads::resolve_download_action(op, &self.screen.page)
                }
                UiIntent::ExtensionAction(ref op) => self.extensions.resolve_intent(op),
                UiIntent::FeedAction(ref op) => {
                    if let crate::bindings::ui_intents::FeedActionOp::CardMenu(
                        crate::bindings::ui_intents::CardMenuOp::QueryFacts { video_id },
                    ) = op
                    {
                        self.query_card_menu_facts(video_id);
                        continue;
                    }
                    crate::projections::feed::resolve_feed_action(op, &self.screen.page)
                }
                UiIntent::SearchAction(ref op) => {
                    if let crate::bindings::ui_intents::SearchActionOp::CardMenu(
                        crate::bindings::ui_intents::CardMenuOp::QueryFacts { video_id },
                    ) = op
                    {
                        self.query_card_menu_facts(video_id);
                        continue;
                    }
                    use crate::projections::search::SearchResolution;
                    let program = self.scene.script.program();
                    let route = self.search_projection(self.screen.route.clone());
                    match crate::projections::search::resolve_search_action(
                        op,
                        &program,
                        &route,
                        &self.screen.page,
                    ) {
                        SearchResolution::Action(a) => {
                            if matches!(
                                op,
                                crate::bindings::ui_intents::SearchActionOp::Submit { .. }
                            ) && a != Action::None
                            {
                                self.suggestions = Value::Null;
                                self.search_suggest_synced = false;
                            }
                            a
                        }
                        SearchResolution::SyncSuggest(query) => {
                            self.emit_search_suggest_edit(&query, self.is_composing());
                            continue;
                        }
                    }
                }
                UiIntent::FavoritesAction(op) => {
                    let pending = self.mutation.is_some() && self.optimistic.is_none();
                    let queue = self.scene.preferences.queue;
                    let vm = self.scene.script.program();
                    crate::projections::favorites::resolve_favorites_action(
                        &op,
                        &vm,
                        &self.screen.route,
                        &self.screen.page,
                        pending,
                        queue,
                    )
                }
                UiIntent::HistoryAction(op) => {
                    let queue = self.scene.preferences.queue;
                    let vm = self.scene.script.program();
                    crate::projections::history::resolve_history_action(
                        &op,
                        &vm,
                        &self.screen.route,
                        &self.screen.page,
                        queue,
                    )
                }
                UiIntent::WatchLaterAction(op) => {
                    let queue = self.scene.preferences.queue;
                    let vm = self.scene.script.program();
                    crate::projections::watch_later::resolve_watch_later_action(
                        &op,
                        &vm,
                        &self.screen.route,
                        &self.screen.page,
                        queue,
                    )
                }
                UiIntent::FollowingAction(op) => {
                    if let crate::bindings::ui_intents::FollowingActionOp::CardMenu(
                        crate::bindings::ui_intents::CardMenuOp::QueryFacts { video_id },
                    ) = &op
                    {
                        self.query_card_menu_facts(video_id);
                        Action::None
                    } else {
                        crate::projections::following::resolve_following_action(
                            &op,
                            &self.screen.route,
                            &self.screen.page,
                            &self.auth,
                        )
                    }
                }
                UiIntent::SpaceAction(op) => {
                    if let crate::bindings::ui_intents::SpaceActionOp::CardMenu(
                        crate::bindings::ui_intents::CardMenuOp::QueryFacts { video_id },
                    ) = &op
                    {
                        self.query_card_menu_facts(video_id);
                        Action::None
                    } else {
                        crate::projections::space::resolve_space_action(
                            &op,
                            &self.screen.route,
                            &self.screen.page,
                            &self.auth,
                        )
                    }
                }
                UiIntent::CollectionAction(op) => {
                    if let crate::bindings::ui_intents::CollectionActionOp::CardMenu(
                        crate::bindings::ui_intents::CardMenuOp::QueryFacts { video_id },
                    ) = &op
                    {
                        self.query_card_menu_facts(video_id);
                        Action::None
                    } else {
                        crate::projections::collection::resolve_collection_action(
                            &op,
                            &self.screen.route,
                            &self.screen.page,
                        )
                    }
                }
                UiIntent::GroupsAction(op) => crate::projections::groups::resolve_groups_action(
                    &op,
                    &self.screen.route,
                    &self.screen.page,
                ),
                UiIntent::DiscussionAction(op) => {
                    use crate::projections::discussion::DiscussionHostCommand;
                    let thread_root = self
                        .discussion
                        .thread
                        .as_ref()
                        .map(discussion::Replies::root);
                    let thread_items = self
                        .discussion
                        .thread
                        .as_ref()
                        .and_then(|t| t.page["items"].as_array())
                        .map_or(&[][..], Vec::as_slice);
                    match crate::projections::discussion::resolve_discussion_action(
                        &op,
                        &self.screen.route,
                        &self.screen.page,
                        &self.auth,
                        thread_root,
                        thread_items,
                    ) {
                        DiscussionHostCommand::Action(act) => act,
                        DiscussionHostCommand::OpenThread {
                            root_rpid,
                            highlight_rpid,
                        } => {
                            self.ts_open_thread(root_rpid, highlight_rpid);
                            Action::None
                        }
                        DiscussionHostCommand::CloseThread => {
                            self.thread_back();
                            Action::None
                        }
                        DiscussionHostCommand::LoadThreadMore => {
                            self.ts_request_replies(true);
                            Action::None
                        }
                        DiscussionHostCommand::RetryThread => {
                            self.ts_request_replies(false);
                            Action::None
                        }
                        DiscussionHostCommand::LoadEmotes => {
                            self.ts_load_emotes();
                            Action::None
                        }
                        DiscussionHostCommand::PostComment {
                            target,
                            message,
                            root_rpid,
                            parent_rpid,
                        } => {
                            self.ts_post_comment(target, message, root_rpid, parent_rpid);
                            Action::None
                        }
                        DiscussionHostCommand::RecordRecentEmote { text } => {
                            self.ts_record_recent_emote(&text);
                            Action::None
                        }
                        DiscussionHostCommand::None => Action::None,
                    }
                }
                UiIntent::DynamicAction(op) => crate::projections::dynamic::resolve_dynamic_action(
                    &op,
                    &self.screen.route,
                    &self.screen.page,
                    &self.auth,
                ),
                UiIntent::ImageViewerAction(op) => {
                    crate::projections::image_viewer::resolve_image_viewer_action(
                        &op,
                        &self.screen.route,
                    )
                }
            };
            if action != Action::None {
                self.dispatch(engine, action);
            }
        }
    }

    pub(super) fn flush_ts_scroll_events(&mut self, engine: &mut UiEngine) {
        let events = self
            .scene
            .script
            .scroll_store()
            .borrow_mut()
            .drain_events();
        if events.is_empty() {
            return;
        }
        match self.scene.script.dispatch_scroll_events(engine, &events) {
            Ok(true) => self.dirty = true,
            Ok(false) => {}
            Err(e) => self.scene.error = Some(e),
        }
        self.flush_ts_intents(engine);
    }

    fn dispatch_ts_interaction(
        &mut self,
        engine: &mut UiEngine,
        intent: &InteractionIntent<'_>,
    ) -> bool {
        let handled = match self.scene.script.dispatch_interaction(engine, intent) {
            Ok(h) => h,
            Err(e) => {
                self.scene.error = Some(e);
                false
            }
        };
        if handled {
            self.dirty = true;
        }
        self.flush_ts_intents(engine);
        if self.has_active_modal()
            && self.active_ts_text_target().is_some()
            && !self.ts_text_target_in_active_modal(engine)
        {
            self.blur_ts_text_input(engine);
        }
        self.flush_pending_ts_text_events(engine);
        self.flush_ts_programmatic_sync(engine);
        handled
    }

    pub(super) fn ts_visual_path_at(&self, engine: &mut UiEngine, x: f32, y: f32) -> Vec<NodeId> {
        let Ok(snapshot) = engine.spatial_snapshot(self.scene.viewport) else {
            return Vec::new();
        };
        let Some(top) = snapshot.hit_test_top(sk::Point::new(x, y)) else {
            return Vec::new();
        };
        let Ok(path) = snapshot.visual_path(top.node) else {
            return Vec::new();
        };
        path.into_iter().rev().collect()
    }

    fn resolve_ts_target(
        &self,
        visual_path: &[NodeId],
        mask: NodeInteractionCapabilities,
    ) -> Option<(NodeId, NodeInteractionCapabilities, Vec<NodeId>)> {
        let ts_modal_open = self.scene.script.ts_overlay_open();
        let scoped_path = if ts_modal_open {
            let root = self.scene.script.ts_overlay_modal_root()?;
            let root_idx = visual_path.iter().position(|&nid| nid == root)?;
            &visual_path[..=root_idx]
        } else {
            visual_path
        };
        let legacy_idx = if ts_modal_open {
            None
        } else {
            scoped_path
                .iter()
                .position(|id| self.scene.actions.contains_key(id))
        };
        let reg = self.scene.script.interaction_registry().borrow();
        if !reg.has_any_node_capabilities() {
            return None;
        }
        let (ts_idx, node, caps) = scoped_path.iter().enumerate().find_map(|(idx, &nid)| {
            let caps = reg.node_capabilities(nid);
            caps.intersects(mask).then_some((idx, nid, caps))
        })?;
        if legacy_idx.is_some_and(|li| li <= ts_idx) {
            return None;
        }
        Some((node, caps, scoped_path[ts_idx..].to_vec()))
    }

    fn release_ts_press(
        &mut self,
        engine: &mut UiEngine,
        p: &mut Pointer,
        x: f32,
        y: f32,
        phase: PointerPhase,
        ts_ns: u64,
        reason: PressEndReason,
    ) {
        if !p.ts_pressed {
            return;
        }
        p.ts_pressed = false;
        let detail = PointerDetail {
            pointer_id: p.pointer_id,
            kind: p.pointer_kind,
            phase,
            viewport_pos: [x, y],
            down_pos: Some([p.start.0, p.start.1]),
            local_pos: if phase == PointerPhase::Cancel {
                None
            } else {
                p.ts_target
                    .and_then(|tid| self.ts_local_point(engine, tid, x, y))
            },
            timestamp_ns: ts_ns,
            shift: false,
            secondary: false,
        };
        self.dispatch_ts_interaction(
            engine,
            &InteractionIntent::Press {
                visual_path: &p.ts_visual_path,
                target: p.ts_target,
                pressed: false,
                pointer_id: p.pointer_id,
                pointer: Some(detail),
                reason,
            },
        );
    }

    fn ts_local_point(
        &self,
        engine: &mut UiEngine,
        node: NodeId,
        x: f32,
        y: f32,
    ) -> Option<[f32; 2]> {
        engine
            .spatial_snapshot(self.scene.viewport)
            .ok()?
            .map_point(None, Some(node), sk::Point::new(x, y))
            .ok()
            .map(|p| [p.x, p.y])
    }

    fn is_modal_backdrop(&self, engine: &UiEngine, node: NodeId) -> bool {
        let Ok(layout) = engine.layout(node) else {
            return false;
        };
        let full_vp = layout.location.x.abs() < 1.
            && layout.location.y.abs() < 1.
            && (layout.size.width - self.w).abs() < 2.
            && (layout.size.height - self.h).abs() < 2.;
        full_vp
            && self
                .scene
                .script
                .interaction_registry()
                .borrow()
                .node_capabilities(node)
                .contains(NodeInteractionCapabilities::CLICK)
    }

    fn ts_scroll_candidates(
        &self,
        engine: &UiEngine,
        hits: &[NodeId],
    ) -> (Option<u32>, Option<u32>) {
        let ts_modal_open = self.scene.script.ts_overlay_open();
        let scoped_hits = if ts_modal_open {
            let Some(root) = self.scene.script.ts_overlay_modal_root() else {
                return (None, None);
            };
            let Some(root_idx) = hits.iter().position(|&nid| nid == root) else {
                return (None, None);
            };
            &hits[..=root_idx]
        } else {
            hits
        };
        let allow_ts = if ts_modal_open {
            true
        } else {
            match self.modal {
                None => self.screen.route.name != "image",
                Some(Modal::Menu(..) | Modal::Update(_)) => true,
                Some(_) => false,
            }
        };
        if !allow_ts {
            return (None, None);
        }
        let modal_open = self.has_active_modal();
        let store = self.scene.script.scroll_store().borrow();
        if store.is_empty() {
            return (None, None);
        }
        let mut vert = None;
        let mut horiz = None;
        for &nid in scoped_hits {
            if modal_open && self.is_modal_backdrop(engine, nid) {
                break;
            }
            if let Some(sid) = store.find_by_node(nid)
                && let Some(binding) = store.get(sid)
            {
                let axes = binding.state.config().axes;
                if vert.is_none() && matches!(axes, ScrollAxes::Vertical | ScrollAxes::Both) {
                    vert = Some(sid);
                }
                if horiz.is_none() && matches!(axes, ScrollAxes::Horizontal | ScrollAxes::Both) {
                    horiz = Some(sid);
                }
                if vert.is_some() && horiz.is_some() {
                    break;
                }
            }
        }
        (vert, horiz)
    }

    fn clear_ts_hover(&mut self, engine: &mut UiEngine) -> bool {
        if self.ts_hover.take().is_some() {
            self.dispatch_ts_interaction(
                engine,
                &InteractionIntent::Hover {
                    visual_path: &[],
                    pointer: None,
                },
            );
            true
        } else {
            false
        }
    }
    pub fn preedit(&mut self, t: &str) {
        if self.editor.active {
            self.editor.preedit = t.into();
            self.invalidate()
        }
    }
    pub fn replace_text(&mut self, t: &str) {
        if let Some(target) = self.active_ts_text_target() {
            let normalized = {
                let mut bridge = self.scene.script.text_input_bridge().borrow_mut();
                let mut store = self.scene.script.text_input_store().borrow_mut();
                let _ = bridge.apply_host_edit_command(
                    &mut store,
                    lim_text_input::TextEditAction::SelectAll,
                );
                let res = bridge
                    .apply_host_edit_command(
                        &mut store,
                        lim_text_input::TextEditAction::InsertText(t.into()),
                    )
                    .ok()
                    .flatten();
                bridge.notify_programmatic_sync(target.controller_id);
                res.map(|(_, state)| state)
            };
            if let Some(state) = normalized {
                self.notify_ts_search_text_change(&target, &state);
                self.push_ts_text_state_to_host(&target, state);
                self.pending_ts_text_host_sync = Some(target.controller_id);
                self.dirty = true;
            }
            return;
        }
        if self.editor.active {
            self.editor.all = true;
            self.text(t)
        }
    }
    pub(super) fn text_with_engine(&mut self, engine: &mut UiEngine, t: &str) {
        if self.has_active_modal()
            && self.active_ts_text_target().is_some()
            && !self.ts_text_target_in_active_modal(engine)
        {
            self.blur_ts_text_input(engine);
            return;
        }
        if self.active_ts_text_target().is_some() {
            if let Err(e) =
                self.apply_ts_edit_action(engine, lim_text_input::TextEditAction::InsertText(t.into()))
            {
                self.scene.error = Some(e);
            }
            return;
        }
        if self.has_active_modal() && !(self.editor.active && self.modal.is_some()) {
            return;
        }
        self.text(t);
    }
    pub fn text(&mut self, t: &str) {
        let legacy_modal_editor = self.editor.active && self.modal.is_some();
        if self.has_active_modal()
            && !legacy_modal_editor
            && !self
                .scene
                .script
                .ts_overlay_kind()
                .is_some_and(crate::script::TsOverlayKind::is_text_input)
        {
            return;
        }
        if let Some(target) = self.active_ts_text_target() {
            let applied = {
                let mut bridge = self.scene.script.text_input_bridge().borrow_mut();
                let mut store = self.scene.script.text_input_store().borrow_mut();
                let res = bridge
                    .apply_host_edit_command(
                        &mut store,
                        lim_text_input::TextEditAction::InsertText(t.into()),
                    )
                    .ok()
                    .flatten();
                if res.is_some() {
                    bridge.notify_programmatic_sync(target.controller_id);
                }
                res
            };
            if let Some((effects, state)) = applied
                && effects.has_any()
            {
                self.notify_ts_search_text_change(&target, &state);
                self.push_ts_text_state_to_host(&target, state);
                self.pending_ts_text_host_sync = Some(target.controller_id);
                self.dirty = true;
            }
            return;
        }
        if !self.editor.active || self.discussion.sending {
            return;
        }
        let edit = &mut self.editor;
        edit.replace_selection();
        let input: String = t
            .chars()
            .filter(|c| !c.is_control() || (*c == '\n' && self.modal.is_some()))
            .take(65536)
            .collect();
        if self.discussion.composer.is_some()
            && input.encode_utf16().count() + edit.text.encode_utf16().count() > 65536
        {
            self.notify("评论内容过长，请缩短后再试");
            return;
        }
        edit.text.insert_str(edit.cursor, &input);
        edit.cursor += input.len();
        edit.preedit.clear();
        self.edited()
    }
    pub(super) fn edited(&mut self) {
        let text = self.editor.text.clone();
        self.emit_search_suggest_edit(&text, self.editor.composing);
        self.invalidate()
    }
    pub(super) fn submit(&mut self, engine: &mut UiEngine) {
        if self.discussion.composer.is_some() {
            self.send_comment();
            return;
        }
        // Peek/clone the action BEFORE calling dismiss() so Modal::Confirm and
        // Modal::Input animate out cleanly via popup.hide(old) on OK/Enter.
        let action = match self.modal.as_ref() {
            Some(Modal::Confirm(_, a)) => a.clone(),
            Some(Modal::Input(_, a)) => {
                let mut filled = a.clone();
                fill_input(&mut filled, &self.editor.text);
                filled
            }
            None if self.screen.route.name == "search" => {
                match crate::projections::search::submit(
                    &self.scene.script.program(),
                    &self.search_projection(self.screen.route.clone()),
                    &self.editor.text,
                ) {
                    Ok(action) => action,
                    Err(error) => {
                        self.notify(error.to_string());
                        return;
                    }
                }
            }
            _ => return,
        };
        self.dismiss();
        self.dispatch(engine, action)
    }
    fn is_subtree_visible_for_focus(
        &self,
        engine: &UiEngine,
        a11y: &lim_a11y_rquickjs::A11yAdapterStore,
        node: NodeId,
    ) -> bool {
        if !engine.contains_node(node) {
            return false;
        }
        if let Ok(style) = engine.style(node)
            && style.display == taffy::Display::None
        {
            return false;
        }
        if let Ok(visual) = engine.visual(node) {
            if visual.hit == lim_ui_core::HitMode::IgnoreSubtree {
                return false;
            }
            if let Some(layer) = &visual.layer {
                let opacity = match layer.opacity {
                    lim_ui_core::Prop::Static(v) => v,
                    lim_ui_core::Prop::Slot(slot) => engine.get_slot(slot).copied().unwrap_or(1.0),
                };
                if opacity <= 0.001 {
                    return false;
                }
            }
        }
        if a11y.tree().get_node(node).is_some_and(|spec| spec.hidden) {
            return false;
        }
        true
    }

    fn is_candidate_clipped_visible(
        snapshot: &lim_ui_core::SpatialSnapshot<'_>,
        clip_sizes: &std::collections::HashMap<NodeId, [f32; 2]>,
        viewport_rect: Rect,
        node: NodeId,
        size: [f32; 2],
    ) -> bool {
        if size[0] <= 0.5 || size[1] <= 0.5 {
            return false;
        }
        let Ok(mut visible) = snapshot.map_rect(Some(node), None, Rect::from_wh(size[0], size[1]))
        else {
            return false;
        };
        if !visible.intersect(viewport_rect) {
            return false;
        }
        if let Ok(path) = snapshot.visual_path(node) {
            for &ancestor in path.iter().take(path.len().saturating_sub(1)) {
                if let Some(&[aw, ah]) = clip_sizes.get(&ancestor)
                    && let Ok(anc_rect) =
                        snapshot.map_rect(Some(ancestor), None, Rect::from_wh(aw, ah))
                    && !visible.intersect(anc_rect)
                {
                    return false;
                }
            }
        }
        visible.width() > 0.5 && visible.height() > 0.5
    }

    fn subtree_contains_modal_backdrop(
        &self,
        engine: &UiEngine,
        a11y: &lim_a11y_rquickjs::A11yAdapterStore,
        root: NodeId,
    ) -> bool {
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !self.is_subtree_visible_for_focus(engine, a11y, node) {
                continue;
            }
            if self.is_modal_backdrop(engine, node) {
                return true;
            }
            if let Ok(children) = engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        false
    }

    fn active_modal_scope_root(
        &self,
        engine: &UiEngine,
        a11y: &lim_a11y_rquickjs::A11yAdapterStore,
    ) -> Option<NodeId> {
        // 0. Prefer the active pure-TS `TsOverlayHost` modal root when open.
        if self.scene.script.ts_overlay_open() {
            if let Some(root) = self
                .scene
                .script
                .ts_overlay_modal_root()
                .filter(|&r| engine.contains_node(r))
            {
                return Some(root);
            }
        }
        // 1. Prefer the topmost live, visible semantic modal declared in `lim-a11y`.
        let mut semantic_modal = None;
        let mut stack = vec![self.scene.root];
        while let Some(node) = stack.pop() {
            if !self.is_subtree_visible_for_focus(engine, a11y, node) {
                continue;
            }
            if a11y.tree().get_node(node).is_some_and(|spec| spec.modal) {
                semantic_modal = Some(node);
            }
            if let Ok(children) = engine.children(node) {
                stack.extend(children.iter().rev().copied());
            }
        }
        if semantic_modal.is_some() {
            return semantic_modal;
        }
        // 2. Fall back to the topmost active overlay wrapper containing a modal backdrop
        //    when a modal or TS overlay is open.
        if !(self.has_active_modal() || self.scene.script.overlay_active()) {
            return None;
        }
        let children = engine.children(self.scene.root).ok()?;
        for &child in children.iter().rev() {
            if self.subtree_contains_modal_backdrop(engine, a11y, child) {
                return Some(child);
            }
        }
        None
    }

    fn ts_visual_path_for_node(&self, engine: &mut UiEngine, node: NodeId) -> Vec<NodeId> {
        if let Ok(snapshot) = engine.spatial_snapshot(self.scene.viewport)
            && let Ok(path) = snapshot.visual_path(node)
            && !path.is_empty()
        {
            return path.into_iter().rev().collect();
        }
        vec![node]
    }

    fn reveal_node_into_view(&mut self, engine: &mut UiEngine, id: NodeId) {
        if let Some(rect) = self.scene.bounds(engine, id) {
            let y = rect.center_y();
            if y < 62. || y > self.h - 60. {
                self.wheel(engine, y - self.h / 2.);
            }
        }
    }

    pub(super) fn focusable_nodes(&self, engine: &mut UiEngine) -> Vec<NodeId> {
        if !self.scene.order.is_empty() && !self.scene.script.ts_overlay_open() {
            return self
                .scene
                .order
                .iter()
                .copied()
                .filter(|&node| engine.contains_node(node))
                .collect();
        }
        // Phase 0: ensure Taffy layout is synchronized before reading `engine.layout`.
        if engine.spatial_snapshot(self.scene.viewport).is_err() {
            return Vec::new();
        }
        let (candidates, clip_sizes, has_modal) = {
            let reg = self.scene.script.interaction_registry().borrow();
            let a11y = self.scene.script.a11y_store().borrow();
            let modal_root = self.active_modal_scope_root(engine, &a11y);
            let scope_root = modal_root.unwrap_or(self.scene.root);
            let mut candidates = Vec::new();
            let mut clip_sizes = std::collections::HashMap::new();
            let mut stack = vec![scope_root];
            while let Some(node) = stack.pop() {
                if !self.is_subtree_visible_for_focus(engine, &a11y, node) {
                    continue;
                }
                if let Ok(vis) = engine.visual(node)
                    && matches!(
                        vis.clip,
                        lim_ui_core::ClipScope::Children | lim_ui_core::ClipScope::ContentAndChildren
                    )
                    && let Ok(layout) = engine.layout(node)
                {
                    clip_sizes.insert(node, [layout.size.width, layout.size.height]);
                }
                let sem = a11y.tree().get_node(node);
                let disabled = sem.is_some_and(|spec| spec.disabled);
                let sem_focusable = sem.is_some_and(|spec| {
                    !spec.disabled
                        && !spec.hidden
                        && spec.actions.iter().any(|a| {
                            matches!(
                                a,
                                lim_a11y::accesskit::Action::Click
                                    | lim_a11y::accesskit::Action::Focus
                            )
                        })
                });
                let clickable = reg
                    .node_capabilities(node)
                    .contains(NodeInteractionCapabilities::CLICK);
                if !disabled
                    && (clickable || sem_focusable)
                    && let Ok(layout) = engine.layout(node)
                {
                    let is_backdrop = modal_root.is_some() && self.is_modal_backdrop(engine, node);
                    candidates.push((node, is_backdrop, [layout.size.width, layout.size.height]));
                }
                if let Ok(children) = engine.children(node) {
                    stack.extend(children.iter().rev().copied());
                }
            }
            (candidates, clip_sizes, modal_root.is_some())
        };
        // Phase 2: filter candidates by viewport & ancestor clip visibility via `SpatialSnapshot`.
        let Ok(snapshot) = engine.spatial_snapshot(self.scene.viewport) else {
            return Vec::new();
        };
        let viewport_rect = Rect::from_wh(self.w, self.h);
        let mut nodes = Vec::new();
        let mut backdrop_fallback = Vec::new();
        for (node, is_backdrop, size) in candidates {
            if Self::is_candidate_clipped_visible(&snapshot, &clip_sizes, viewport_rect, node, size)
            {
                if has_modal && is_backdrop {
                    backdrop_fallback.push(node);
                } else {
                    nodes.push(node);
                }
            }
        }
        if nodes.is_empty() && !backdrop_fallback.is_empty() {
            backdrop_fallback
        } else {
            nodes
        }
    }

    fn is_a11y_target_allowed(
        &self,
        engine: &mut UiEngine,
        node: NodeId,
        live_focusable: &[NodeId],
    ) -> bool {
        if !engine.contains_node(node) {
            return false;
        }
        let modal_root = {
            let a11y = self.scene.script.a11y_store().borrow();
            if a11y
                .tree()
                .get_node(node)
                .is_some_and(|spec| spec.disabled || spec.hidden)
            {
                return false;
            }
            self.active_modal_scope_root(engine, &a11y)
        };
        if !live_focusable.is_empty()
            && !live_focusable.contains(&node)
            && let Some(modal_root) = modal_root
        {
            let in_modal = engine
                .spatial_snapshot(self.scene.viewport)
                .ok()
                .and_then(|snap| snap.visual_path(node).ok())
                .is_some_and(|path| path.contains(&modal_root));
            if !in_modal {
                return false;
            }
        }
        true
    }

    pub(crate) fn handle_a11y_action(
        &mut self,
        engine: &mut UiEngine,
        request: lim_a11y::accesskit::ActionRequest,
    ) -> EventResult {
        use lim_a11y::accesskit::Action as A11yAction;

        let resolved_store = self
            .scene
            .script
            .a11y_store()
            .borrow()
            .resolve_action(&request);
        let live_focusable = self.focusable_nodes(engine);
        let target_node = match resolved_store.as_ref().and_then(|r| r.node) {
            Some(node) => Some(node),
            None if resolved_store.is_none() => live_focusable
                .iter()
                .copied()
                .find(|n| u64::from(n.to_taffy()) == request.target_node.0)
                .or_else(|| {
                    self.scene
                        .order
                        .iter()
                        .copied()
                        .find(|n| {
                            engine.contains_node(*n)
                                && u64::from(n.to_taffy()) == request.target_node.0
                        })
                }),
            None => None,
        };

        match request.action {
            A11yAction::Focus => {
                let Some(node) = target_node else {
                    return EventResult::IGNORED;
                };
                if !self.is_a11y_target_allowed(engine, node, &live_focusable) {
                    return EventResult::IGNORED;
                }
                self.focus = Some(node);
                self.scene
                    .script
                    .a11y_store()
                    .borrow_mut()
                    .tree_mut()
                    .set_focus(Some(node));
                if let Some(ref resolved) = resolved_store {
                    let _ = self.scene.script.dispatch_a11y_action(engine, resolved);
                    self.flush_ts_intents(engine);
                }
                self.reveal_node_into_view(engine, node);
                self.dirty = true;
                EventResult::HANDLED_REDRAW
            }
            A11yAction::Blur => {
                let matches_focus = target_node.is_none() || self.focus == target_node;
                if !matches_focus {
                    return EventResult::IGNORED;
                }
                self.focus = None;
                self.scene
                    .script
                    .a11y_store()
                    .borrow_mut()
                    .tree_mut()
                    .set_focus(None);
                if let Some(ref resolved) = resolved_store {
                    let _ = self.scene.script.dispatch_a11y_action(engine, resolved);
                    self.flush_ts_intents(engine);
                }
                self.dirty = true;
                EventResult::HANDLED_REDRAW
            }
            A11yAction::Click => {
                let Some(node) = target_node else {
                    return EventResult::IGNORED;
                };
                if !self.is_a11y_target_allowed(engine, node, &live_focusable) {
                    return EventResult::IGNORED;
                }
                self.focus = Some(node);
                self.scene
                    .script
                    .a11y_store()
                    .borrow_mut()
                    .tree_mut()
                    .set_focus(Some(node));
                if let Some(ref resolved) = resolved_store
                    && self
                        .scene
                        .script
                        .dispatch_a11y_action(engine, resolved)
                        .unwrap_or(false)
                {
                    self.flush_ts_intents(engine);
                    self.dirty = true;
                    return EventResult::HANDLED_REDRAW;
                }
                if let Some(action) = self.scene.actions.get(&node).cloned() {
                    if matches!(action, Action::Run("player.scrub", _)) {
                        self.dispatch(engine, run("player.toggle"));
                    } else {
                        self.dispatch(engine, action);
                    }
                    self.dirty = true;
                    return EventResult::HANDLED_REDRAW;
                }
                if self
                    .scene
                    .script
                    .interaction_registry()
                    .borrow()
                    .node_capabilities(node)
                    .contains(NodeInteractionCapabilities::CLICK)
                    && let Some(rect) = self.scene.bounds(engine, node)
                {
                    let center = [rect.center_x(), rect.center_y()];
                    let visual_path = self.ts_visual_path_for_node(engine, node);
                    let detail = PointerDetail {
                        pointer_id: 0,
                        kind: PointerKind::Mouse,
                        phase: PointerPhase::Up,
                        viewport_pos: center,
                        down_pos: Some(center),
                        local_pos: self.ts_local_point(engine, node, center[0], center[1]),
                        timestamp_ns: 0,
                        shift: false,
                        secondary: false,
                    };
                    self.last_ts_click_node = Some(node);
                    let handled = self.dispatch_ts_interaction(
                        engine,
                        &InteractionIntent::Click {
                            target: Some(node),
                            visual_path: &visual_path,
                            pointer: Some(detail),
                        },
                    );
                    if handled || self.dirty {
                        return EventResult::HANDLED_REDRAW;
                    }
                }
                EventResult::IGNORED
            }
            _ => {
                if let Some(ref resolved) = resolved_store {
                    if let Some(node) = resolved.node
                        && !self.is_a11y_target_allowed(engine, node, &live_focusable)
                    {
                        return EventResult::IGNORED;
                    }
                    if self
                        .scene
                        .script
                        .dispatch_a11y_action(engine, resolved)
                        .unwrap_or(false)
                    {
                        self.flush_ts_intents(engine);
                        self.dirty = true;
                        return EventResult::HANDLED_REDRAW;
                    }
                }
                EventResult::IGNORED
            }
        }
    }

    pub(super) fn reveal_focus(&mut self, engine: &mut UiEngine, lane: &str) {
        let Some(id) = self.focus.filter(|&id| engine.contains_node(id)) else {
            return;
        };
        let Some(view) = self.scene.lanes.get(lane).map(|l| l.node) else {
            return;
        };
        let (Some(rect), Some(view)) = (
            self.scene.bounds(engine, id),
            self.scene.bounds(engine, view),
        ) else {
            return;
        };
        let delta = (rect.top - view.top).min(0.) + (rect.bottom - view.bottom).max(0.);
        if delta != 0.
            && self.scene.scroll(engine, lane, |state| {
                state.jump_to([0., state.offset()[1] + delta])?;
                Ok(())
            })
        {
            self.moved()
        }
    }

    fn query_card_menu_facts(&mut self, video_id: &str) {
        let Some(mut item) =
            crate::projections::feed::card_menu_item_payload(&self.screen.page, video_id)
                .or_else(|| {
                    crate::projections::following::dynamic_video_card_payload(
                        &self.screen.page,
                        video_id,
                    )
                })
        else {
            return;
        };
        item["auth"] = self.auth.clone();
        let cached = crate::projections::card_facts::cached_facts(&self.host, &item);
        self.tile_menu_facts = Some((self.generation, cached));
        self.invalidate();
        let (tx, host, id, auth) = (
            self.tx.clone(),
            self.host.clone(),
            self.generation,
            self.auth.clone(),
        );
        self.runtime.spawn(async move {
            let state = crate::projections::card_facts::state(&host, &item).await;
            if !state.is_null() {
                let _ = tx.send(Event::TileFacts(id, auth, state));
            }
        });
    }

    fn menu_key(&mut self, engine: &mut UiEngine, key: Key) -> bool {
        let is_menu = (matches!(self.modal, Some(Modal::Menu(..))) && !self.editor.active)
            || self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Menu);
        if !is_menu {
            return false;
        }
        let Some(name) = (match key {
            Key::Up => Some("Up"),
            Key::Down => Some("Down"),
            Key::Tab => Some("Tab"),
            Key::ShiftTab => Some("ShiftTab"),
            Key::Home => Some("Home"),
            Key::End => Some("End"),
            Key::Enter => Some("Enter"),
            Key::Space => Some("Space"),
            _ => None,
        }) else {
            return false;
        };
        match self.scene.script.dispatch_menu_key(engine, name) {
            Ok(handled) => {
                if handled {
                    self.dirty = true;
                    self.flush_ts_intents(engine);
                }
            }
            Err(e) => self.scene.error = Some(e),
        }
        true
    }
    pub fn key(&mut self, engine: &mut UiEngine, key: Key) -> bool {
        if matches!(key, Key::Back | Key::Escape) {
            return self.back(engine);
        }
        if self.discussion.sending {
            return true;
        }
        if self.discussion.composer.is_some() && key == Key::Enter {
            self.text("\n");
            return true;
        }
        if self.has_active_modal() {
            if self.active_ts_text_target().is_some()
                && !self.ts_text_target_in_active_modal(engine)
            {
                self.blur_ts_text_input(engine);
            }
            if self.menu_key(engine, key) {
                return true;
            }
            if ((matches!(self.modal, Some(Modal::Menu(..))) && !self.editor.active)
                || self.scene.script.ts_overlay_kind()
                    == Some(crate::script::TsOverlayKind::Menu))
                && matches!(
                    key,
                    Key::Left
                        | Key::Right
                        | Key::Backspace
                        | Key::Delete
                        | Key::SelectAll
                )
            {
                return true;
            }
        }
        if self.active_ts_text_target().is_some()
            && (!self.has_active_modal() || self.ts_text_target_in_active_modal(engine))
        {
            return self.apply_ts_text_key(engine, key);
        }
        if self.editor.active && (!self.has_active_modal() || self.modal.is_some()) {
            let e = &mut self.editor;
            if !matches!(key, Key::Backspace | Key::Delete) {
                e.anchor = None;
            }
            match key {
                Key::SelectAll => e.all = true,
                Key::Enter => {
                    self.submit(engine);
                    return true;
                }
                Key::Backspace | Key::Delete => {
                    if e.replace_selection() {
                        self.edited();
                        return true;
                    }
                    if key == Key::Backspace {
                        let n = self
                            .discussion
                            .emotes
                            .before(&e.text, e.cursor)
                            .unwrap_or_else(|| e.before());
                        e.text.replace_range(n..e.cursor, "");
                        e.cursor = n;
                    } else {
                        e.text.replace_range(
                            e.cursor
                                ..self
                                    .discussion
                                    .emotes
                                    .after(&e.text, e.cursor)
                                    .unwrap_or_else(|| e.after()),
                            "",
                        )
                    }
                    self.edited();
                    return true;
                }
                Key::Left => {
                    e.cursor = if e.all {
                        0
                    } else {
                        self.discussion
                            .emotes
                            .before(&e.text, e.cursor)
                            .unwrap_or_else(|| e.before())
                    };
                    e.all = false
                }
                Key::Right => {
                    e.cursor = if e.all {
                        e.text.len()
                    } else {
                        self.discussion
                            .emotes
                            .after(&e.text, e.cursor)
                            .unwrap_or_else(|| e.after())
                    };
                    e.all = false
                }
                Key::Home => {
                    e.cursor = 0;
                    e.all = false
                }
                Key::End => {
                    e.cursor = e.text.len();
                    e.all = false
                }
                Key::Up | Key::Down => {
                    self.program_event(json!({"type":"moveSuggestion","page":self.generation,"down":key==Key::Down}));
                }
                Key::Tab | Key::ShiftTab => self.blur(),
                _ => return false,
            }
            self.invalidate();
            return true;
        }
        match key {
            Key::Tab | Key::ShiftTab => {
                let nodes = self.focusable_nodes(engine);
                let n = nodes.len();
                if n > 0 {
                    let next_idx = match self.focus.and_then(|cur| nodes.iter().position(|&id| id == cur)) {
                        Some(idx) => {
                            let delta = if key == Key::Tab { 1 } else { n - 1 };
                            (idx + delta) % n
                        }
                        None => {
                            if key == Key::Tab {
                                0
                            } else {
                                n - 1
                            }
                        }
                    };
                    let id = nodes[next_idx];
                    self.focus = Some(id);
                    self.scene
                        .script
                        .a11y_store()
                        .borrow_mut()
                        .tree_mut()
                        .set_focus(Some(id));
                    self.reveal_node_into_view(engine, id);
                    self.dirty = true;
                } else if self.focus.take().is_some() {
                    self.scene
                        .script
                        .a11y_store()
                        .borrow_mut()
                        .tree_mut()
                        .set_focus(None);
                    self.dirty = true;
                }
            }
            Key::Enter | Key::Space if self.focus.is_some() => {
                let nodes = self.focusable_nodes(engine);
                let focused = self.focus.filter(|id| nodes.contains(id));
                if let Some(id) = focused {
                    if !self.scene.order.is_empty() {
                        if let Some(a) = self.scene.actions.get(&id).cloned() {
                            // Scrubbing needs a pointer coordinate. With the timeline
                            // focused, arrows seek and the activation key toggles playback.
                            if matches!(a, Action::Run("player.scrub", _)) {
                                self.dispatch(engine, run("player.toggle"))
                            } else {
                                self.dispatch(engine, a)
                            }
                        }
                    } else if let Some(rect) = self.scene.bounds(engine, id) {
                        let center = [rect.center_x(), rect.center_y()];
                        let visual_path = self.ts_visual_path_for_node(engine, id);
                        let detail = PointerDetail {
                            pointer_id: 0,
                            kind: PointerKind::Mouse,
                            phase: PointerPhase::Up,
                            viewport_pos: center,
                            down_pos: Some(center),
                            local_pos: self.ts_local_point(engine, id, center[0], center[1]),
                            timestamp_ns: 0,
                            shift: false,
                            secondary: false,
                        };
                        self.last_ts_click_node = Some(id);
                        self.dispatch_ts_interaction(
                            engine,
                            &InteractionIntent::Click {
                                target: Some(id),
                                visual_path: &visual_path,
                                pointer: Some(detail),
                            },
                        );
                    }
                } else {
                    self.focus = None;
                    self.scene
                        .script
                        .a11y_store()
                        .borrow_mut()
                        .tree_mut()
                        .set_focus(None);
                }
            }
            Key::Enter if self.modal.is_some() => self.submit(engine),
            Key::Enter
                if self.scene.script.ts_overlay_kind()
                    == Some(crate::script::TsOverlayKind::Confirm) =>
            {
                match self.scene.script.submit_ts_overlay(engine) {
                    Ok(true) => {
                        self.dirty = true;
                        self.flush_ts_intents(engine);
                    }
                    Ok(false) => {}
                    Err(e) => self.scene.error = Some(e),
                }
            }
            Key::Search if !self.has_active_modal() => {
                if self.screen.route.name != "search" {
                    self.navigate(engine, Route::root("search"), false)
                }
                self.focus_search()
            }
            Key::Refresh if !self.has_active_modal() => self.dispatch(engine, Action::Refresh),
            Key::Fullscreen => self.set_fullscreen(!self.fullscreen()),
            Key::Space if self.media.playing() && !self.has_active_modal() => {
                self.dispatch(engine, run("player.toggle"))
            }
            Key::Left | Key::Right
                if self.screen.route.name == "image" && !self.has_active_modal() =>
            {
                let delta = if key == Key::Left { -1 } else { 1 };
                self.dispatch(
                    engine,
                    crate::projections::image_viewer::image_step(&self.screen.route, delta),
                )
            }
            Key::Left | Key::Right if self.in_stage() && !self.has_active_modal() => self.dispatch(
                engine,
                run(if key == Key::Left {
                    "player.rewind"
                } else {
                    "player.forward"
                }),
            ),
            Key::Up | Key::Down if self.in_stage() && !self.has_active_modal() => self.dispatch(
                engine,
                Action::Run(
                    "player.volume",
                    json!(
                        (self.player.status.volume + if key == Key::Up { 0.05 } else { -0.05 })
                            .clamp(0., 1.)
                    ),
                ),
            ),
            Key::Up => self.wheel(engine, -52.),
            Key::Down => self.wheel(engine, 52.),
            Key::Home => self.wheel(engine, -1e7),
            Key::End => self.wheel(engine, 1e7),
            Key::PageUp => self.wheel(engine, -self.h * 0.8),
            Key::PageDown | Key::Space => self.wheel(engine, self.h * 0.8),
            _ => return false,
        }
        true
    }
    fn allowed_lane(&self, id: &str) -> bool {
        if self.scene.script.ts_overlay_open() {
            return false;
        }
        match &self.modal {
            Some(Modal::Menu(..)) => id == "action.menu",
            Some(Modal::Drawer(_)) => id == "drawer" || id.starts_with("drawer-"),
            Some(Modal::Input(..)) if self.discussion.composer.is_some() => {
                matches!(id, "comment.packs" | "comment.emotes")
            }
            Some(Modal::Update(_)) => id == "update.notes",
            Some(_) => false,
            None => self.screen.route.name != "image",
        }
    }
    pub fn wheel(&mut self, engine: &mut UiEngine, dy: f32) {
        self.wheel_xy(engine, 0., dy);
    }

    fn wheel_xy(&mut self, engine: &mut UiEngine, dx: f32, dy: f32) {
        let (x, y) = if self.mouse.0 >= 0. && self.mouse.1 >= 0. {
            self.mouse
        } else {
            (self.w * 0.5, self.h * 0.5)
        };
        let hits = self.ts_visual_path_at(engine, x, y);
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum WheelTarget {
            Legacy(&'static str),
            Ts(u32),
        }
        let mut targets = Vec::new();
        {
            let store = self.scene.script.scroll_store().borrow();
            let ts_modal_open = self.scene.script.ts_overlay_open();
            let scoped_hits = if ts_modal_open {
                self.scene
                    .script
                    .ts_overlay_modal_root()
                    .and_then(|root| hits.iter().position(|&nid| nid == root))
                    .map(|idx| &hits[..=idx])
                    .unwrap_or(&[])
            } else {
                &hits[..]
            };
            let allow_ts = if ts_modal_open {
                true
            } else {
                match self.modal {
                    None => self.screen.route.name != "image",
                    Some(Modal::Menu(..) | Modal::Update(_)) => true,
                    Some(_) => false,
                }
            };
            let modal_open = self.has_active_modal();
            for &node in scoped_hits {
                if modal_open && self.is_modal_backdrop(engine, node) {
                    break;
                }
                if let Some((&id, _)) = self
                    .scene
                    .lanes
                    .iter()
                    .find(|&(&id, ref l)| l.node == node && self.allowed_lane(id))
                {
                    let candidate = WheelTarget::Legacy(id);
                    if !targets.contains(&candidate) {
                        targets.push(candidate);
                    }
                } else if allow_ts && let Some(sid) = store.find_by_node(node) {
                    let candidate = WheelTarget::Ts(sid);
                    if !targets.contains(&candidate) {
                        targets.push(candidate);
                    }
                }
            }
        }
        if targets.is_empty() && self.allowed_lane("page") && self.scene.lanes.contains_key("page")
        {
            targets.push(WheelTarget::Legacy("page"));
        }
        let mut rem_x = dx;
        let mut rem_y = dy;
        for target in targets {
            if rem_x.abs() < 0.001 && rem_y.abs() < 0.001 {
                break;
            }
            match target {
                WheelTarget::Legacy(id) => {
                    let Some(horizontal) = self.scene.lanes.get(id).map(|l| l.horizontal) else {
                        continue;
                    };
                    let axis = usize::from(!horizontal);
                    let input = if horizontal && rem_x.abs() >= 0.001 {
                        rem_x
                    } else {
                        rem_y
                    };
                    if input.abs() < 0.001 {
                        continue;
                    }
                    let mut delta = [0., 0.];
                    delta[axis] = input;
                    let mut out_rem = input;
                    if self.scene.scroll(engine, id, |state| {
                        let (_, rest) = state.apply_wheel_with_remainder(delta)?;
                        out_rem = rest[axis];
                        Ok(())
                    }) {
                        self.moved();
                    }
                    if horizontal && rem_x.abs() >= 0.001 {
                        rem_x = out_rem;
                    } else {
                        rem_y = out_rem;
                    }
                }
                WheelTarget::Ts(sid) => {
                    let Some(axes) = self
                        .scene
                        .script
                        .scroll_store()
                        .borrow()
                        .get(sid)
                        .map(|b| b.state.config().axes)
                    else {
                        continue;
                    };
                    let (delta, used_y_for_h) = match axes {
                        ScrollAxes::Horizontal => {
                            if rem_x.abs() >= 0.001 {
                                ([rem_x, 0.], false)
                            } else if rem_y.abs() >= 0.001 {
                                ([rem_y, 0.], true)
                            } else {
                                continue;
                            }
                        }
                        ScrollAxes::Vertical => {
                            if rem_y.abs() >= 0.001 {
                                ([0., rem_y], false)
                            } else {
                                continue;
                            }
                        }
                        ScrollAxes::Both => ([rem_x, rem_y], false),
                    };
                    let res = self
                        .scene
                        .script
                        .scroll_store()
                        .borrow_mut()
                        .apply_wheel(sid, engine, delta);
                    match res {
                        Ok(scroll_delta) => {
                            if scroll_delta.consumed[0].abs() > 0.001
                                || scroll_delta.consumed[1].abs() > 0.001
                            {
                                self.moved();
                            }
                            self.flush_ts_scroll_events(engine);
                            match axes {
                                ScrollAxes::Horizontal => {
                                    if used_y_for_h {
                                        rem_y = scroll_delta.remainder[0];
                                    } else {
                                        rem_x = scroll_delta.remainder[0];
                                    }
                                }
                                ScrollAxes::Vertical => {
                                    rem_y = scroll_delta.remainder[1];
                                }
                                ScrollAxes::Both => {
                                    rem_x = scroll_delta.remainder[0];
                                    rem_y = scroll_delta.remainder[1];
                                }
                            }
                        }
                        Err(e) => self.scene.error = Some(e.into()),
                    }
                }
            }
        }
    }
    fn slide(
        &mut self,
        engine: &mut UiEngine,
        contact: &Pointer,
        x: f32,
        y: f32,
        commit: bool,
    ) -> bool {
        let Some(t) = &contact.target else {
            return false;
        };
        // The timeline owns this sequence. Drawing its preview replaces the
        // LIM node itself. Keep the starting transform until release or cancel.
        let scrub = contact.scrub;
        let mapping = &contact.mapping;
        if t.slider.is_none() && !scrub {
            return false;
        }
        let v = if let Some((entry, width)) = mapping {
            let Ok(point) = entry.map_point(sk::Point::new(x, y)) else {
                return true;
            };
            point.x / width.max(1.)
        } else {
            (x - t.rect.left) / t.rect.width().max(1.)
        }
        .clamp(0., 1.);
        if let Some(make) = &t.slider {
            self.dispatch(engine, make(v));
            return true;
        }
        if scrub {
            let ms = (self.player.status.duration_ms as f64 * v as f64) as u64;
            self.media.scrub = (!commit).then_some(ms);
            if commit {
                self.player.seek(ms)
            }
            self.media.show();
            self.invalidate();
            return true;
        }
        false
    }
    fn gallery_pointer(&mut self, engine: &mut UiEngine, ev: &PointerEvent) -> bool {
        use crate::gallery::{Frame, Intent};
        use lim_gestures::{PointerEventKind as Kind, PointerId, PointerSample};
        if self.screen.route.name != "image"
            || self.has_active_modal()
            || self.active_contact.is_some()
        {
            return false;
        }
        let kind = match ev.phase {
            PointerPhase::Down
                if ev.kind != PointerKind::Mouse || ev.buttons & pointer_buttons::PRIMARY != 0 =>
            {
                Kind::Down
            }
            PointerPhase::Move => Kind::Move,
            PointerPhase::Up => Kind::Up,
            PointerPhase::Cancel => Kind::Cancel,
            _ => return false,
        };
        let [x, y] = ev.position.map(|v| v as f32);
        let stage = self.scene.viewer.stage;
        let ts_image = self
            .scene
            .script
            .gallery_surface()
            .borrow()
            .active_image(engine);
        let legacy_image = if ts_image.is_none() {
            self.scene
                .images
                .iter()
                .rev()
                .find(|i| i.role == crate::image_view::ImageRole::Viewer)
                .and_then(|i| engine.get_slot(i.slot).ok()?.clone())
        } else {
            None
        };
        let active_img = ts_image.or(legacy_image);
        let base = Frame {
            stage,
            intrinsic: [0., 0.],
        }
        .bounds(active_img.as_ref());
        let mut backdrop = false;
        if !self.scene.viewer.tracking() {
            if kind != Kind::Down {
                return false;
            }
            let visual_path = self.ts_visual_path_at(engine, x, y);
            if self
                .resolve_ts_target(&visual_path, NodeInteractionCapabilities::CLICK)
                .is_some()
            {
                return false;
            }
            let has_ts_stage = self
                .scene
                .script
                .gallery_surface()
                .borrow()
                .active_stage_node(engine)
                .is_some();
            if has_ts_stage {
                if y < stage.top {
                    return false;
                }
                use skia_safe::Contains;
                backdrop = !base.contains(sk::Point::new(x, y));
            } else {
                if y < stage.top {
                    return false;
                }
                match self
                    .scene
                    .hit(engine, x, y)
                    .and_then(|t| self.scene.bound(&t))
                {
                    Some(Action::Back) => backdrop = true,
                    Some(Action::None) => {}
                    _ => return false,
                }
            }
        }
        let edge =
            x < self.gesture_insets[3].max(28.) || x > self.w - self.gesture_insets[1].max(28.);
        let sample = PointerSample {
            pointer: PointerId(ev.pointer as u32),
            kind,
            position: [x, y],
            timestamp_ns: ev.timestamp_ns,
        };
        self.mouse = (x, y);
        match self
            .scene
            .viewer
            .input(sample, base, backdrop, edge, self.reduced)
        {
            Intent::Step(delta) => self.dispatch(
                engine,
                crate::projections::image_viewer::image_step(&self.screen.route, delta as i32),
            ),
            Intent::Dismiss => self.dispatch(engine, Action::Back),
            Intent::None => {}
        }
        self.dirty = true;
        true
    }

    pub(super) fn handle_pointer_event(
        &mut self,
        engine: &mut UiEngine,
        ev: PointerEvent,
    ) -> EventResult {
        let (x, y) = (ev.position[0] as f32, ev.position[1] as f32);
        if let PointerSignal::Scroll { delta, unit } = ev.signal {
            self.mouse = (x, y);
            let (dx, dy) = match unit {
                ScrollUnit::Line => (delta[0] as f32 * 48.0, delta[1] as f32 * 48.0),
                ScrollUnit::Page => (
                    delta[0] as f32 * self.w * 0.8,
                    delta[1] as f32 * self.h * 0.8,
                ),
                ScrollUnit::LogicalPixel | ScrollUnit::PhysicalPixel => {
                    (delta[0] as f32, delta[1] as f32)
                }
            };
            if dx != 0.0 || dy != 0.0 {
                self.wheel_xy(engine, dx, dy);
                return EventResult::HANDLED_REDRAW;
            }
            return EventResult::IGNORED;
        }
        if self.gallery_pointer(engine, &ev) {
            return EventResult::HANDLED_REDRAW;
        }
        let contact = (ev.device, ev.contact);
        match ev.phase {
            PointerPhase::Down => {
                if (ev.buttons & pointer_buttons::BACK) != 0 {
                    let handled = self.key(engine, Key::Back);
                    return EventResult {
                        handled,
                        needs_redraw: handled || self.dirty,
                    };
                }
                if ev.kind == PointerKind::Mouse && ev.buttons & pointer_buttons::SECONDARY != 0 {
                    if !self.has_active_modal() && self.active_contact.is_none() {
                        self.mouse = (x, y);
                        let visual_path = self.ts_visual_path_at(engine, x, y);
                        let ts_secondary_mask = NodeInteractionCapabilities::CLICK
                            .union(NodeInteractionCapabilities::CONTEXT_MENU);
                        if let Some((ts_node, ts_caps, ts_path)) =
                            self.resolve_ts_target(&visual_path, ts_secondary_mask)
                        {
                            if ts_caps.contains(NodeInteractionCapabilities::CONTEXT_MENU) {
                                let detail = PointerDetail {
                                    pointer_id: ev.pointer,
                                    kind: ev.kind,
                                    phase: PointerPhase::Down,
                                    viewport_pos: [x, y],
                                    down_pos: Some([x, y]),
                                    local_pos: self.ts_local_point(engine, ts_node, x, y),
                                    timestamp_ns: ev.timestamp_ns,
                                    shift: false,
                                    secondary: true,
                                };
                                self.dispatch_ts_interaction(
                                    engine,
                                    &InteractionIntent::Click {
                                        visual_path: &ts_path,
                                        target: Some(ts_node),
                                        pointer: Some(detail),
                                    },
                                );
                                return EventResult::HANDLED_REDRAW;
                            }
                            return EventResult::IGNORED;
                        }
                        if let Some(target) = self.scene.hit(engine, x, y)
                            && let Some(action) =
                                self.scene.context_actions.get(&target.binding_id).cloned()
                        {
                            self.dispatch(engine, action);
                            return EventResult::HANDLED_REDRAW;
                        }
                    }
                    return EventResult::IGNORED;
                }
                if ev.kind == PointerKind::Mouse && (ev.buttons & pointer_buttons::PRIMARY) == 0 {
                    return EventResult::IGNORED;
                }
                if self.active_contact.is_some() {
                    return EventResult::IGNORED;
                }
                self.active_contact = Some(contact);
                self.pointer_down_at(engine, x, y, ev.timestamp_ns, ev.pointer, ev.kind);
                EventResult::HANDLED_REDRAW
            }
            PointerPhase::Move => {
                if self.active_contact == Some(contact) {
                    self.pointer_move_at(engine, x, y, ev.timestamp_ns);
                    self.poll_context_sample(engine, &ev);
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Hover => {
                if self.active_contact.is_none() && ev.kind.supports_hover() {
                    let was_dirty = self.dirty;
                    self.pointer_move_at(engine, x, y, ev.timestamp_ns);
                    EventResult {
                        handled: true,
                        needs_redraw: self.dirty || was_dirty,
                    }
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Up => {
                if self.active_contact == Some(contact) {
                    self.active_contact = None;
                    self.poll_context_sample(engine, &ev);
                    self.pointer_up_at(engine, x, y, ev.timestamp_ns);
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Cancel => {
                if self.active_contact == Some(contact) {
                    self.active_contact = None;
                    self.pointer_cancel_at(engine, ev.timestamp_ns);
                    EventResult::HANDLED_REDRAW
                } else {
                    EventResult::IGNORED
                }
            }
            PointerPhase::Remove => {
                if self.active_contact == Some(contact) {
                    self.active_contact = None;
                    self.pointer_cancel_at(engine, ev.timestamp_ns);
                    EventResult::HANDLED_REDRAW
                } else if ev.kind == PointerKind::Mouse && self.active_contact.is_none() {
                    let had_hover = self.hover.take().is_some();
                    let had_ts_hover = self.clear_ts_hover(engine);
                    self.mouse = (-1., -1.);
                    if had_hover || had_ts_hover {
                        self.dirty = true;
                        EventResult::REDRAW
                    } else {
                        EventResult::IGNORED
                    }
                } else {
                    EventResult::IGNORED
                }
            }
            _ => EventResult::IGNORED,
        }
    }
    #[cfg(test)]
    pub fn pointer_down(&mut self, engine: &mut UiEngine, x: f32, y: f32) {
        let kind = if self.coarse {
            PointerKind::Touch
        } else {
            PointerKind::Mouse
        };
        self.pointer_down_at(engine, x, y, 0, 1, kind);
    }
    fn pointer_down_at(
        &mut self,
        engine: &mut UiEngine,
        x: f32,
        y: f32,
        down_ns: u64,
        pointer_id: u64,
        pointer_kind: PointerKind,
    ) {
        self.pointer_cancel(engine);
        self.mouse = (x, y);
        self.focus = None;
        let Some(hit) = self
            .scene
            .route(engine, Contact::touch_down(0, sk::Point::new(x, y)))
        else {
            return;
        };
        let visual_path: Vec<NodeId> = if !hit.hit_path.is_empty() {
            hit.hit_path.iter().rev().copied().collect()
        } else {
            self.ts_visual_path_at(engine, x, y)
        };
        let ts_mask = NodeInteractionCapabilities::CLICK
            .union(NodeInteractionCapabilities::PRESS)
            .union(NodeInteractionCapabilities::PRESS_MOVE)
            .union(NodeInteractionCapabilities::DRAG)
            .union(NodeInteractionCapabilities::LONG_PRESS);
        let ts_match = self.resolve_ts_target(&visual_path, ts_mask);
        let (ts_target, ts_caps, ts_visual_path) = match ts_match {
            Some((node, caps, path)) => (Some(node), caps, path),
            None => (None, NodeInteractionCapabilities::NONE, Vec::new()),
        };
        let raw_ts_drag_target = self
            .resolve_ts_target(&visual_path, NodeInteractionCapabilities::DRAG)
            .map(|(node, _, _)| node);
        let ts_modal_open = self.scene.script.ts_overlay_open();
        let ts_long_press_target = if !self.has_active_modal() {
            self.resolve_ts_target(&visual_path, NodeInteractionCapabilities::LONG_PRESS)
                .map(|(node, _, _)| node)
        } else {
            None
        };
        let target = if ts_modal_open || ts_target.is_some() || raw_ts_drag_target.is_some() {
            None
        } else {
            hit.hit_path
                .iter()
                .rev()
                .find(|id| self.scene.actions.contains_key(id))
                .copied()
                .and_then(|node| self.scene.target(engine, node))
                .or_else(|| self.scene.hit(engine, x, y))
        };
        // Keep the sequence-start transform even if a scrub redraws the
        // controls. Re-reading moving screen bounds would move the thumb.
        let mapping = target.as_ref().and_then(|target| {
            let entry = hit
                .initial_hit
                .as_ref()?
                .entries
                .iter()
                .find(|e| e.target == target.binding_id)?;
            Some((
                entry.clone(),
                engine.layout(target.binding_id).ok()?.size.width,
            ))
        });
        let lane = |horizontal| {
            hit.hit_path.iter().rev().find_map(|node| {
                self.scene.lanes.iter().find_map(|(&id, l)| {
                    (l.node == *node && l.horizontal == horizontal && self.allowed_lane(id))
                        .then_some(id)
                })
            })
        };
        let vertical = lane(false);
        let horizontal = lane(true);
        let (ts_vertical, ts_horizontal) = self.ts_scroll_candidates(engine, &visual_path);
        let [g_top, g_right, g_bottom, g_left] = self.gesture_insets;
        let edge = if self.coarse {
            EdgeZone {
                top: g_top > 0. && y < g_top,
                right: g_right > 0. && x > self.w - g_right,
                bottom: g_bottom > 0. && y > self.h - g_bottom,
                left: g_left > 0. && x < g_left,
            }
        } else {
            EdgeZone::default()
        };
        let pull = match (vertical, ts_vertical, self.screen.route.name) {
            (Some("page"), _, "home" | "following")
                if !edge.top
                    && !self.fetching
                    && self
                        .scene
                        .lanes
                        .get("page")
                        .is_some_and(|l| l.state.is_idle() && l.state.offset()[1] <= 0.) =>
            {
                Pull::Active { armed: false }
            }
            (None, Some(sid), "home")
                if !edge.top
                    && !self.fetching
                    && self
                        .scene
                        .script
                        .scroll_store()
                        .borrow()
                        .get(sid)
                        .is_some_and(|b| b.state.is_idle() && b.state.offset()[1] <= 0.) =>
            {
                Pull::Active { armed: false }
            }
            _ => Pull::Inactive,
        };
        let video = !self.media.locked
            && matches!(
                target.as_ref().and_then(|t| self.scene.bound(t)),
                Some(Action::Run("player.controls", _))
            )
            && self.settings["enablePlayerGestures"] != false;
        let is_scrub = target
            .as_ref()
            .is_some_and(|t| matches!(self.scene.bound(t), Some(Action::Run("player.scrub", _))));
        let is_slider = target.as_ref().is_some_and(|t| t.slider.is_some());
        // Let LIM pick the axis before writing a value. A vertical gesture
        // starting on a parameter should scroll its containing pane, and a
        // touch inside a system gesture strip must prove it is not an edge swipe.
        let defer_slider = (self.coarse && vertical.is_some() && is_slider)
            || (edge.any() && (is_slider || is_scrub));
        let now = crate::motion::now();
        let context = target
            .as_ref()
            .filter(|_| !edge.any() && !self.has_active_modal())
            .and_then(|t| self.scene.context_actions.get(&t.binding_id))
            .cloned();
        let (ts_drag_target, ts_drag_pending) = if let Some(drag_tid) = raw_ts_drag_target {
            let drag_axis = self
                .scene
                .script
                .interaction_registry()
                .borrow()
                .node_drag_axis(drag_tid);
            let competes_with_scroll = match drag_axis {
                DragAxis::Horizontal => ts_vertical.is_some() || vertical.is_some(),
                DragAxis::Vertical => ts_horizontal.is_some() || horizontal.is_some(),
                DragAxis::Any => false,
            };
            if competes_with_scroll || edge.any() {
                (None, Some((drag_tid, drag_axis)))
            } else {
                let detail = PointerDetail {
                    pointer_id,
                    kind: pointer_kind,
                    phase: PointerPhase::Down,
                    viewport_pos: [x, y],
                    down_pos: Some([x, y]),
                    local_pos: self.ts_local_point(engine, drag_tid, x, y),
                    timestamp_ns: down_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Down,
                        pointer: detail,
                    },
                );
                (Some(drag_tid), None)
            }
        } else {
            (None, None)
        };
        let in_scroll = ts_vertical.is_some() || ts_horizontal.is_some();
        let mut ts_pressed = false;
        if let Some(tid) = ts_target
            && ts_caps.contains(NodeInteractionCapabilities::PRESS)
            && (!self.coarse
                || !in_scroll
                || ts_caps.contains(NodeInteractionCapabilities::PRESS_IN_SCROLL))
        {
            let detail = PointerDetail {
                pointer_id,
                kind: pointer_kind,
                phase: PointerPhase::Down,
                viewport_pos: [x, y],
                down_pos: Some([x, y]),
                local_pos: self.ts_local_point(engine, tid, x, y),
                timestamp_ns: down_ns,
                shift: false,
                secondary: false,
            };
            self.dispatch_ts_interaction(
                engine,
                &InteractionIntent::Press {
                    visual_path: &ts_visual_path,
                    target: Some(tid),
                    pressed: true,
                    pointer_id,
                    pointer: Some(detail),
                    reason: PressEndReason::Down,
                },
            );
            ts_pressed = true;
        }
        let ts_long_press_target = ts_long_press_target.filter(|_| !edge.any());
        let pointer = Pointer {
            scope: InputScope::current(self),
            scrub: is_scrub,
            start: (x, y),
            last: (x, y),
            at: now,
            gesture: gesture::Gesture::down(
                x,
                y,
                now,
                (video || context.is_some() || ts_long_press_target.is_some()) && !edge.any(),
            ),
            context,
            down_ns,
            last_ts_ns: down_ns,
            target: target.clone(),
            ts_target,
            ts_drag_target,
            ts_drag_pending,
            ts_long_press_target,
            ts_visual_path,
            ts_pressed,
            ts_vertical,
            ts_horizontal,
            ts_scroll_id: None,
            pointer_id,
            pointer_kind,
            mapping,
            defer_slider,
            vertical,
            horizontal,
            lane: None,
            pull,
            edge,
            edge_blocked: false,
            video,
            video_active: false,
            boost: None,
            time: self.player.status.position_ms,
            volume: self.player.status.volume,
            start_brightness: self.media.brightness,
            mutated_volume: false,
            mutated_brightness: false,
        };
        if !defer_slider {
            self.slide(engine, &pointer, x, y, false);
        }
        self.pointer = Some(pointer);
        self.hover = target;
        self.dirty = true;
    }
    pub fn pointer_move(&mut self, engine: &mut UiEngine, x: f32, y: f32) {
        let ts_ns = self.pointer.as_ref().map_or(0, |p| p.last_ts_ns);
        self.pointer_move_at(engine, x, y, ts_ns);
    }
    fn pointer_move_at(&mut self, engine: &mut UiEngine, x: f32, y: f32, ts_ns: u64) {
        if self
            .pointer
            .as_ref()
            .is_some_and(|p| p.scope != InputScope::current(self))
        {
            self.pointer_cancel_at(engine, ts_ns);
            return;
        }
        self.mouse = (x, y);
        let Some(mut p) = self.pointer.take() else {
            let hits = self.ts_visual_path_at(engine, x, y);
            let hover_mask =
                NodeInteractionCapabilities::HOVER.union(NodeInteractionCapabilities::CLICK);
            if !self.coarse
                && let Some((ts_node, _caps, ts_path)) = self.resolve_ts_target(&hits, hover_mask)
            {
                if self.hover.take().is_some() {
                    self.dirty = true;
                }
                if self.ts_hover != Some(ts_node) {
                    self.ts_hover = Some(ts_node);
                    let detail = PointerDetail {
                        pointer_id: 0,
                        kind: PointerKind::Mouse,
                        phase: PointerPhase::Hover,
                        viewport_pos: [x, y],
                        down_pos: None,
                        local_pos: self.ts_local_point(engine, ts_node, x, y),
                        timestamp_ns: ts_ns,
                        shift: false,
                        secondary: false,
                    };
                    self.dispatch_ts_interaction(
                        engine,
                        &InteractionIntent::Hover {
                            visual_path: &ts_path,
                            pointer: Some(detail),
                        },
                    );
                }
                return;
            }
            self.clear_ts_hover(engine);
            if self.scene.script.ts_overlay_open() {
                if self.hover.take().is_some() {
                    self.dirty = true;
                }
                return;
            }
            let target = self.scene.hit(engine, x, y);
            if self.hover.as_ref().map(|t| t.binding_id) != target.as_ref().map(|t| t.binding_id) {
                let picker = self.screen.route.name == "favorites"
                    && (!s(&self.screen.route.params["pick"]).is_empty()
                        || self.screen.route.params["srcFolderId"]
                            .as_u64()
                            .unwrap_or(0)
                            > 0);
                let tile = |t: &Target| match self.scene.bound(t).unwrap_or(&Action::None) {
                    Action::Run("ui.tile" | "history.articleNotice", _) => true,
                    Action::Run("ui.favorite", _) if picker => true,
                    Action::Menu(_) => {
                        matches!(
                            self.screen.route.name,
                            "history"
                                | "favorites"
                                | "downloads"
                                | "later"
                                | "messages"
                                | "home"
                                | "ranking"
                                | "search"
                        ) || t.rect.width() > 44.
                            || t.rect.height() > 44.
                    }
                    Action::Go(Route {
                        name: "space" | "live" | "dynamic" | "article",
                        ..
                    }) => true,
                    Action::Go(Route { name: "detail", .. }) => {
                        matches!(
                            self.screen.route.name,
                            "search" | "favorites" | "history" | "later" | "collection"
                        )
                    }
                    _ => false,
                };
                if !self.coarse
                    && !self.has_active_modal()
                    && (target.as_ref().is_some_and(tile) || self.hover.as_ref().is_some_and(tile))
                {
                    self.invalidate()
                }
                self.hover = target;
                self.dirty = true
            }
            if self.in_stage()
                && self.media.rect.is_some_and(|[a, b, w, h]| {
                    Rect::from_xywh(a, b, w, h).contains(sk::Point::new(x, y))
                })
                && !self.coarse
            {
                if !self.media.visible {
                    self.invalidate()
                }
                self.media.show();
            }
            return;
        };
        let now = crate::motion::now();
        p.last_ts_ns = p.last_ts_ns.max(ts_ns);
        let event_ts_ns = p.last_ts_ns;
        self.scene
            .route(engine, Contact::touch_move(0, sk::Point::new(x, y)));
        if p.edge_blocked {
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        let (dx, dy) = (x - p.start.0, y - p.start.1);
        if let Some(drag_tid) = p.ts_drag_target {
            let axis = p.gesture.moved(x, y, now);
            if axis.is_some_and(|a| p.edge.inward(a, dx, dy)) {
                p.edge_blocked = true;
                p.ts_drag_target = None;
                self.release_ts_press(
                    engine,
                    &mut p,
                    x,
                    y,
                    PointerPhase::Cancel,
                    event_ts_ns,
                    PressEndReason::Cancel,
                );
                let detail = PointerDetail {
                    pointer_id: p.pointer_id,
                    kind: p.pointer_kind,
                    phase: PointerPhase::Cancel,
                    viewport_pos: [x, y],
                    down_pos: Some([p.start.0, p.start.1]),
                    local_pos: None,
                    timestamp_ns: event_ts_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Cancel,
                        pointer: detail,
                    },
                );
            } else if engine.contains_node(drag_tid) {
                let detail = PointerDetail {
                    pointer_id: p.pointer_id,
                    kind: p.pointer_kind,
                    phase: PointerPhase::Move,
                    viewport_pos: [x, y],
                    down_pos: Some([p.start.0, p.start.1]),
                    local_pos: self.ts_local_point(engine, drag_tid, x, y),
                    timestamp_ns: event_ts_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Move,
                        pointer: detail,
                    },
                );
            }
            self.dirty = true;
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        if !p.defer_slider && self.slide(engine, &p, x, y, false) {
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        let first = p.gesture.axis().is_none();
        let axis = p.gesture.moved(x, y, now);
        if first && axis.is_some_and(|a| p.edge.inward(a, dx, dy)) {
            p.edge_blocked = true;
            p.ts_drag_pending = None;
            p.pull = Pull::Inactive;
            self.release_ts_press(
                engine,
                &mut p,
                x,
                y,
                PointerPhase::Cancel,
                event_ts_ns,
                PressEndReason::Cancel,
            );
            p.last = (x, y);
            p.at = now;
            self.dirty = true;
            self.pointer = Some(p);
            return;
        }
        if let Some((drag_tid, drag_axis)) = p.ts_drag_pending {
            if let Some(axis) = axis {
                let matches_drag = match (drag_axis, axis) {
                    (DragAxis::Horizontal, gesture::Axis::Horizontal)
                    | (DragAxis::Vertical, gesture::Axis::Vertical)
                    | (DragAxis::Any, _) => true,
                    _ => false,
                };
                p.ts_drag_pending = None;
                if matches_drag && engine.contains_node(drag_tid) {
                    p.ts_drag_target = Some(drag_tid);
                    self.release_ts_press(
                        engine,
                        &mut p,
                        x,
                        y,
                        PointerPhase::Cancel,
                        event_ts_ns,
                        PressEndReason::Cancel,
                    );
                    let down_detail = PointerDetail {
                        pointer_id: p.pointer_id,
                        kind: p.pointer_kind,
                        phase: PointerPhase::Down,
                        viewport_pos: [p.start.0, p.start.1],
                        down_pos: Some([p.start.0, p.start.1]),
                        local_pos: self.ts_local_point(engine, drag_tid, p.start.0, p.start.1),
                        timestamp_ns: p.down_ns,
                        shift: false,
                        secondary: false,
                    };
                    self.dispatch_ts_interaction(
                        engine,
                        &InteractionIntent::Drag {
                            target: drag_tid,
                            phase: DragPhase::Down,
                            pointer: down_detail,
                        },
                    );
                    let move_detail = PointerDetail {
                        pointer_id: p.pointer_id,
                        kind: p.pointer_kind,
                        phase: PointerPhase::Move,
                        viewport_pos: [x, y],
                        down_pos: Some([p.start.0, p.start.1]),
                        local_pos: self.ts_local_point(engine, drag_tid, x, y),
                        timestamp_ns: event_ts_ns,
                        shift: false,
                        secondary: false,
                    };
                    self.dispatch_ts_interaction(
                        engine,
                        &InteractionIntent::Drag {
                            target: drag_tid,
                            phase: DragPhase::Move,
                            pointer: move_detail,
                        },
                    );
                    self.dirty = true;
                    p.last = (x, y);
                    p.at = now;
                    self.pointer = Some(p);
                    return;
                }
            } else {
                p.last = (x, y);
                p.at = now;
                self.pointer = Some(p);
                return;
            }
        }
        if p.defer_slider && axis == Some(gesture::Axis::Horizontal) && p.target.is_some() {
            self.slide(engine, &p, x, y, false);
            p.last = (x, y);
            p.at = now;
            self.pointer = Some(p);
            return;
        }
        if first
            && let Some(axis) = axis
            && !p.video
        {
            p.lane = if axis == gesture::Axis::Horizontal {
                p.horizontal
            } else {
                p.vertical
            };
            if let Some(id) = p.lane {
                self.scene.scroll(engine, id, |s| {
                    s.begin_drag();
                    Ok(())
                });
                self.release_ts_press(
                    engine,
                    &mut p,
                    x,
                    y,
                    PointerPhase::Move,
                    event_ts_ns,
                    PressEndReason::Scroll,
                );
                if id == "page" && self.wants_text() && !self.has_active_modal() {
                    self.blur()
                }
            } else {
                p.ts_scroll_id = if axis == gesture::Axis::Horizontal {
                    p.ts_horizontal
                } else {
                    p.ts_vertical
                };
                if let Some(sid) = p.ts_scroll_id {
                    if let Err(e) = self
                        .scene
                        .script
                        .scroll_store()
                        .borrow_mut()
                        .begin_drag(sid)
                    {
                        self.scene.error = Some(e.into());
                    }
                    self.release_ts_press(
                        engine,
                        &mut p,
                        x,
                        y,
                        PointerPhase::Move,
                        event_ts_ns,
                        PressEndReason::Scroll,
                    );
                }
            }
        }
        if p.ts_pressed && p.ts_scroll_id.is_none() && dx.hypot(dy) > 10.0 {
            self.release_ts_press(
                engine,
                &mut p,
                x,
                y,
                PointerPhase::Move,
                event_ts_ns,
                PressEndReason::Slop,
            );
        }
        if let Some(axis) = axis
            && p.video
            && !self.media.locked
        {
            let threshold = if self.coarse { VIDEO_GESTURE_SLOP } else { 0. };
            if !p.video_active && dx.hypot(dy) >= threshold {
                p.video_active = true;
            }
            if p.video_active {
                let [left, _, width, height] = self.media.rect.unwrap_or([0., 0., self.w, self.h]);
                if axis == gesture::Axis::Horizontal {
                    if !self.player.status.live {
                        let ms = (p.time as f64 + dx as f64 / width as f64 * 120000.)
                            .clamp(0., self.player.status.duration_ms as f64)
                            as u64;
                        self.media.scrub = Some(ms);
                        self.media.gesture = json!({
                            "mode": "seek",
                            "targetMs": ms,
                            "deltaMs": ms as i64 - p.time as i64
                        });
                        self.invalidate();
                    }
                } else if self.fullscreen() {
                    if p.start.0 > left + width * 0.5 {
                        let v = (p.volume - dy / height).clamp(0., 1.);
                        self.player.set_volume(v);
                        p.mutated_volume = true;
                        self.media.gesture = json!({"mode":"volume","value":v});
                    } else {
                        self.media.brightness = (p.start_brightness - dy / height).clamp(0.1, 1.);
                        p.mutated_brightness = true;
                        self.media.gesture =
                            json!({"mode":"brightness","value":self.media.brightness});
                    }
                    self.invalidate();
                }
            }
        } else if let Some(id) = p.lane {
            let dt = now
                .saturating_duration_since(p.at)
                .as_secs_f32()
                .clamp(0.005, 0.1);
            self.scene.scroll(engine, id, |s| {
                if s.is_dragging() {
                    let scroll_y = if id == "page" {
                        p.page_drag_y(y, s.offset()[1] <= 0.)
                    } else {
                        p.last.1 - y
                    };
                    s.drag_by([p.last.0 - x, scroll_y], dt)?;
                }
                Ok(())
            });
            self.moved()
        } else if let Some(sid) = p.ts_scroll_id {
            let dt = now
                .saturating_duration_since(p.at)
                .as_secs_f32()
                .clamp(0.005, 0.1);
            let scroll_y = if p.ts_vertical == Some(sid) {
                let at_top = self
                    .scene
                    .script
                    .scroll_store()
                    .borrow()
                    .offset(sid)
                    .is_ok_and(|o| o[1] <= 0.);
                p.page_drag_y(y, at_top)
            } else {
                p.last.1 - y
            };
            if let Err(e) = self.scene.script.scroll_store().borrow_mut().drag_by(
                sid,
                engine,
                [p.last.0 - x, scroll_y],
                dt,
            ) {
                self.scene.error = Some(e.into());
            }
            self.moved();
            self.flush_ts_scroll_events(engine);
        }
        p.last = (x, y);
        p.at = now;
        self.pointer = Some(p)
    }
    pub fn pointer_up(&mut self, engine: &mut UiEngine, x: f32, y: f32) {
        let ts_ns = self.pointer.as_ref().map_or(0, |p| p.last_ts_ns);
        self.pointer_up_at(engine, x, y, ts_ns);
    }
    fn pointer_up_at(&mut self, engine: &mut UiEngine, x: f32, y: f32, ts_ns: u64) {
        if self
            .pointer
            .as_ref()
            .is_some_and(|p| p.scope != InputScope::current(self))
        {
            self.pointer_cancel_at(engine, ts_ns);
            return;
        }
        let Some(mut p) = self.pointer.take() else {
            return;
        };
        p.last_ts_ns = p.last_ts_ns.max(ts_ns);
        let event_ts_ns = p.last_ts_ns;
        let end = p.gesture.up(x, y, crate::motion::now());
        self.scene
            .route(engine, Contact::touch_up(0, sk::Point::new(x, y)));
        self.mouse = (x, y);
        self.dirty = true;
        if p.edge_blocked {
            p.ts_drag_pending = None;
            self.release_ts_press(
                engine,
                &mut p,
                x,
                y,
                PointerPhase::Cancel,
                event_ts_ns,
                PressEndReason::Cancel,
            );
            return;
        }
        if let Some(drag_tid) = p.ts_drag_target.take() {
            self.hover = None;
            self.release_ts_press(
                engine,
                &mut p,
                x,
                y,
                PointerPhase::Up,
                event_ts_ns,
                PressEndReason::Up,
            );
            if engine.contains_node(drag_tid) {
                let detail = PointerDetail {
                    pointer_id: p.pointer_id,
                    kind: p.pointer_kind,
                    phase: PointerPhase::Up,
                    viewport_pos: [x, y],
                    down_pos: Some([p.start.0, p.start.1]),
                    local_pos: self.ts_local_point(engine, drag_tid, x, y),
                    timestamp_ns: event_ts_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Up,
                        pointer: detail,
                    },
                );
            }
            return;
        }
        if let Some((drag_tid, _)) = p.ts_drag_pending.take() {
            self.release_ts_press(
                engine,
                &mut p,
                x,
                y,
                PointerPhase::Up,
                event_ts_ns,
                if end == gesture::End::Tap {
                    PressEndReason::Up
                } else {
                    PressEndReason::Cancel
                },
            );
            if end == gesture::End::Tap && engine.contains_node(drag_tid) {
                let down_detail = PointerDetail {
                    pointer_id: p.pointer_id,
                    kind: p.pointer_kind,
                    phase: PointerPhase::Down,
                    viewport_pos: [p.start.0, p.start.1],
                    down_pos: Some([p.start.0, p.start.1]),
                    local_pos: self.ts_local_point(engine, drag_tid, p.start.0, p.start.1),
                    timestamp_ns: p.down_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Down,
                        pointer: down_detail,
                    },
                );
                let up_detail = PointerDetail {
                    pointer_id: p.pointer_id,
                    kind: p.pointer_kind,
                    phase: PointerPhase::Up,
                    viewport_pos: [x, y],
                    down_pos: Some([p.start.0, p.start.1]),
                    local_pos: self.ts_local_point(engine, drag_tid, x, y),
                    timestamp_ns: event_ts_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Up,
                        pointer: up_detail,
                    },
                );
            }
            return;
        }
        if let Some(speed) = p.boost {
            self.release_ts_press(
                engine,
                &mut p,
                x,
                y,
                PointerPhase::Cancel,
                event_ts_ns,
                PressEndReason::Cancel,
            );
            self.player.set_speed(speed);
            self.media.boost = false;
            self.invalidate();
            return;
        }
        let mut refresh = false;
        if let Some(lane) = p.lane {
            self.scene.scroll(engine, lane, |s| {
                if s.is_dragging() {
                    // Up may carry a final reversal that had no Move sample.
                    refresh = p.pull.armed()
                        && match p.pull {
                            Pull::Active { .. } => {
                                s.offset()[1] <= 0. && y - p.start.1 > PULL_CANCEL
                            }
                            Pull::Inactive => false,
                        };
                    s.end_drag()?;
                }
                Ok(())
            });
            self.moved();
        }
        if let Some(sid) = p.ts_scroll_id {
            let mut store = self.scene.script.scroll_store().borrow_mut();
            if p.ts_vertical == Some(sid) {
                let at_top = store.offset(sid).is_ok_and(|o| o[1] <= 0.);
                refresh |= p.pull.armed()
                    && matches!(p.pull, Pull::Active { .. })
                    && at_top
                    && y - p.start.1 > PULL_CANCEL;
            }
            if let Err(e) = store.end_drag(sid) {
                self.scene.error = Some(e.into());
            } else if store.get(sid).is_some_and(|b| b.state.is_animating()) {
                self.ts_scroll_animating = true;
            }
            drop(store);
            self.moved();
            self.flush_ts_scroll_events(engine);
        }
        self.release_ts_press(
            engine,
            &mut p,
            x,
            y,
            PointerPhase::Up,
            event_ts_ns,
            if end == gesture::End::Tap {
                PressEndReason::Up
            } else {
                PressEndReason::Cancel
            },
        );
        if refresh
            && end == gesture::End::Drag(gesture::Axis::Vertical)
            && !self.fetching
            && !self.has_active_modal()
        {
            self.refresh_page()
        }
        if p.defer_slider {
            if matches!(
                end,
                gesture::End::Tap | gesture::End::Drag(gesture::Axis::Horizontal)
            ) {
                self.slide(engine, &p, x, y, true);
            }
            return;
        }
        if let gesture::End::Drag(_) = end {
            if let Some(ms) = self.media.scrub.take() {
                self.player.seek(ms)
            }
            if p.video {
                self.media.gesture = Value::Null;
                self.invalidate()
            }
            return;
        }
        if self.slide(engine, &p, x, y, true) {
            return;
        }
        if end != gesture::End::Tap {
            return;
        }
        if let Some(down_tid) = p.ts_target {
            if engine.contains_node(down_tid) {
                let up_path = self.ts_visual_path_at(engine, x, y);
                if let Some((up_node, _caps, resolved_up_path)) =
                    self.resolve_ts_target(&up_path, NodeInteractionCapabilities::CLICK)
                    && (up_node == down_tid || resolved_up_path.contains(&down_tid))
                {
                    let detail = PointerDetail {
                        pointer_id: p.pointer_id,
                        kind: p.pointer_kind,
                        phase: PointerPhase::Up,
                        viewport_pos: [x, y],
                        down_pos: Some([p.start.0, p.start.1]),
                        local_pos: self.ts_local_point(engine, down_tid, x, y),
                        timestamp_ns: event_ts_ns,
                        shift: false,
                        secondary: false,
                    };
                    self.last_ts_click_node = Some(down_tid);
                    self.dispatch_ts_interaction(
                        engine,
                        &InteractionIntent::Click {
                            visual_path: &resolved_up_path,
                            target: Some(down_tid),
                            pointer: Some(detail),
                        },
                    );
                }
            }
            return;
        }
        if let Some(t) = p.target {
            if !t.rect.contains(sk::Point::new(x, y)) {
                return;
            }
            if let Some(current) = self.scene.hit(engine, x, y)
                && current.same_item(&t)
                && let Some(action) = self.scene.bound(&current).cloned()
            {
                self.dispatch(engine, action)
            }
        } else if !self.has_active_modal() {
            if !self.blur_ts_text_input(engine) && self.editor.active {
                self.blur()
            }
        }
    }
    pub fn pointer_cancel(&mut self, engine: &mut UiEngine) {
        let ts_ns = self.pointer.as_ref().map_or(0, |p| p.last_ts_ns);
        self.pointer_cancel_at(engine, ts_ns);
    }
    fn pointer_cancel_at(&mut self, engine: &mut UiEngine, ts_ns: u64) {
        if self.scene.viewer.tracking() {
            self.scene.viewer.cancel(self.reduced);
        }
        if let Some(mut p) = self.pointer.take() {
            p.last_ts_ns = p.last_ts_ns.max(ts_ns);
            let event_ts_ns = p.last_ts_ns;
            self.scene.route(engine, Contact::Cancel { pointer_id: 0 });
            p.gesture.cancel();
            p.ts_drag_pending = None;
            if let Some(drag_tid) = p.ts_drag_target.take()
                && engine.contains_node(drag_tid)
            {
                let detail = PointerDetail {
                    pointer_id: p.pointer_id,
                    kind: p.pointer_kind,
                    phase: PointerPhase::Cancel,
                    viewport_pos: [p.last.0, p.last.1],
                    down_pos: Some([p.start.0, p.start.1]),
                    local_pos: None,
                    timestamp_ns: event_ts_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::Drag {
                        target: drag_tid,
                        phase: DragPhase::Cancel,
                        pointer: detail,
                    },
                );
            }
            if let Some(lane) = p.lane {
                self.scene.scroll(engine, lane, |s| {
                    s.cancel();
                    Ok(())
                });
            }
            if let Some(sid) = p.ts_scroll_id {
                if let Err(e) = self
                    .scene
                    .script
                    .scroll_store()
                    .borrow_mut()
                    .cancel(sid, engine)
                {
                    self.scene.error = Some(e.into());
                }
                self.flush_ts_scroll_events(engine);
            }
            let (lx, ly) = p.last;
            self.release_ts_press(
                engine,
                &mut p,
                lx,
                ly,
                PointerPhase::Cancel,
                event_ts_ns,
                PressEndReason::Cancel,
            );
            if let Some(v) = p.boost {
                self.player.set_speed(v)
            }
            let rollback = p.mutated_volume
                || p.mutated_brightness
                || self.media.boost
                || self.media.scrub.is_some()
                || !self.media.gesture.is_null();
            if p.mutated_volume {
                self.player.set_volume(p.volume);
            }
            if p.mutated_brightness {
                self.media.brightness = p.start_brightness;
            }
            self.media.boost = false;
            self.media.gesture = Value::Null;
            self.media.scrub = None;
            if rollback {
                self.invalidate();
            } else {
                self.dirty = true;
            }
        }
    }
    pub(super) fn pointer_hold_deadline(&self) -> Option<Instant> {
        let p = self.pointer.as_ref()?;
        if p.context.is_some() || p.ts_long_press_target.is_some() {
            return p.gesture.hold_deadline();
        }
        if p.video
            && !self.media.locked
            && !p.edge.any()
            && !p.edge_blocked
            && p.boost.is_none()
            && !self.player.status.live
            && !self.player.status.paused
            && p.gesture.axis().is_none()
        {
            p.gesture.hold_deadline()
        } else {
            None
        }
    }
    // Input can arrive in a batch before a scheduled wakeup. Advance the same
    // arena with contact-relative time, independent of the render clock's epoch.
    fn poll_context_sample(&mut self, engine: &mut UiEngine, ev: &PointerEvent) {
        let Some(p) = self
            .pointer
            .as_mut()
            .filter(|p| p.context.is_some() || p.ts_long_press_target.is_some())
        else {
            return;
        };
        if ev.phase == PointerPhase::Up && p.gesture.hold_deadline().is_some() {
            // A coalesced release may be the first sample outside the tap slop.
            let [x, y] = ev.position.map(|v| v as f32);
            if (x, y) != p.last {
                p.gesture.moved(x, y, crate::motion::now());
            }
        }
        if p.gesture
            .tick_elapsed(ev.timestamp_ns.saturating_sub(p.down_ns))
        {
            self.open_context_at(engine, ev.timestamp_ns);
        }
    }

    fn open_context_at(&mut self, engine: &mut UiEngine, ts_ns: u64) {
        if self
            .pointer
            .as_ref()
            .is_some_and(|p| p.scope != InputScope::current(self))
        {
            self.pointer_cancel_at(engine, ts_ns);
            return;
        }
        let Some(p) = &mut self.pointer else { return };
        if let Some(lp_node) = p.ts_long_press_target.take() {
            p.last_ts_ns = p.last_ts_ns.max(ts_ns);
            let event_ts_ns = p.last_ts_ns;
            let (x, y) = p.start;
            let pointer_id = p.pointer_id;
            let pointer_kind = p.pointer_kind;
            let still_here = !self.has_active_modal()
                && engine.contains_node(lp_node)
                && self.ts_visual_path_at(engine, x, y).contains(&lp_node);
            // Fire LongPress BEFORE pointer_cancel releases the press state;
            // otherwise VideoCard's onPressChange('cancel') marks the gesture
            // cancelled and silently drops the immediately following LongPress.
            if still_here {
                let detail = PointerDetail {
                    pointer_id,
                    kind: pointer_kind,
                    phase: PointerPhase::Move,
                    viewport_pos: [x, y],
                    down_pos: Some([x, y]),
                    local_pos: self.ts_local_point(engine, lp_node, x, y),
                    timestamp_ns: event_ts_ns,
                    shift: false,
                    secondary: false,
                };
                self.dispatch_ts_interaction(
                    engine,
                    &InteractionIntent::LongPress {
                        target: lp_node,
                        pointer: detail,
                    },
                );
            }
            self.pointer_cancel_at(engine, event_ts_ns);
            return;
        }
        let Some(action) = p.context.take() else {
            return;
        };
        let (x, y) = p.start;
        let still_here = self.modal.is_none()
            && !self.scene.script.ts_overlay_open()
            && self.scene.hit(engine, x, y).is_some_and(|t| {
                p.target.as_ref().is_some_and(|down| down.same_item(&t))
                    && self.scene.context_actions.get(&t.binding_id) == Some(&action)
            });
        self.pointer_cancel_at(engine, ts_ns);
        if still_here {
            self.dispatch(engine, action);
        }
    }

    pub(super) fn poll_input(&mut self, engine: &mut UiEngine, now: Instant) {
        if let Some(p) = &mut self.pointer
            && (p.context.is_some() || p.ts_long_press_target.is_some())
            && p.gesture.tick(now)
        {
            let ts_ns = p.down_ns.saturating_add(
                now.saturating_duration_since(p.at)
                    .as_nanos()
                    .min(u64::MAX as u128) as u64,
            );
            self.open_context_at(engine, ts_ns);
        }
        if let Some(p) = &mut self.pointer
            && p.video
            && !self.media.locked
            && !p.edge.any()
            && !p.edge_blocked
            && p.boost.is_none()
            && !self.player.status.live
            && !self.player.status.paused
            && p.gesture.tick(now)
        {
            p.boost = Some(self.player.status.speed);
            self.player.set_speed(2.);
            self.media.boost = true;
            self.invalidate()
        }
        if self.suggest_at.is_some_and(|at| at <= now) {
            self.suggest_at = None;
            let text = self
                .active_input_text()
                .unwrap_or_else(|| self.search_suggest_query.clone());
            self.program_event(
                json!({"type":"due","page":self.generation,"text":text,
                "focused":self.wants_text() && !self.has_active_modal() && !self.is_composing()}),
            );
        }
    }
}
