use super::*;
use lim_app_interaction::{
    DragAxis, DragPhase, InteractionIntent, NodeInteractionCapabilities, PointerDetail,
    PressEndReason,
};
use lim_host::EventResult;
use lim_input::{
    PointerEvent, PointerKind, PointerPhase, PointerSignal, ScrollUnit, pointer_buttons,
};
use lim_input_router::PointerEvent as Contact;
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
pub(super) struct Contacts {
    points: std::collections::BTreeMap<u64, [f32; 2]>,
    origin: [f32; 2],
    dragged: bool,
    edge: bool,
}
impl Contacts {
    #[cfg(test)]
    pub(super) fn tracking(&self) -> bool {
        !self.points.is_empty()
    }
    fn sample(&self, fallback: [f32; 2]) -> [f32; 4] {
        if self.points.is_empty() {
            return [fallback[0], fallback[1], 0., 0.];
        }
        let n = self.points.len() as f32;
        let x = self.points.values().map(|v| v[0]).sum::<f32>() / n;
        let y = self.points.values().map(|v| v[1]).sum::<f32>() / n;
        let span = self
            .points
            .values()
            .map(|p| (x - p[0]).hypot(y - p[1]))
            .sum::<f32>()
            * 2.
            / n;
        [x, y, span, 0.]
    }
}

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
    updater: bool,
    drawer: Option<String>,
    ts_overlay: Option<crate::script::TsOverlayKind>,
}
impl InputScope {
    fn current(app: &App) -> Self {
        Self {
            page: app.generation,
            media: app.media.controller_epoch,
            updater: app.updater_modal.is_some(),
            drawer: app.active_drawer.clone(),
            ts_overlay: app.scene.script.ts_overlay_kind(),
        }
    }
}

pub(super) struct Pointer {
    scope: InputScope,
    start: (f32, f32),
    last: (f32, f32),
    gesture: gesture::Gesture,
    at: Instant,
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
    scroll_pull_blocked: bool,
    edge: EdgeZone,
    edge_blocked: bool,
    video: bool,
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

fn focus_scroll_delta(rect: Rect, viewport: Rect, [top, bottom]: [f32; 2]) -> f32 {
    let top = top.max(viewport.top);
    let bottom = bottom.min(viewport.bottom);
    if bottom <= top || (rect.top <= top && rect.bottom >= bottom) {
        return 0.;
    }
    if rect.height() > bottom - top {
        return if rect.top > top {
            rect.top - top
        } else {
            rect.bottom - bottom
        };
    }
    if rect.top < top {
        rect.top - top
    } else if rect.bottom > bottom {
        rect.bottom - bottom
    } else {
        0.
    }
}

impl App {
    pub(super) fn reset_input(&mut self, engine: &mut UiEngine) {
        self.search_focus_pending = false;
        self.detach_ts_text_input();
        self.dismiss_ts_overlay(engine, true);
        self.close_input_session();
        self.close_drawer();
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
        self.pip = false;
        self.media.fullscreen = false;
        self.media.locked = false;
        self.media.rect = None;
    }

    pub(super) fn focus_search(&mut self) {
        if self.screen.route.name == "search" {
            self.search_focus_pending = true;
            self.invalidate();
        }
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
    }

    pub(super) fn blur(&mut self) {
        self.search_focus_pending = false;
        self.detach_ts_text_input();
        self.close_input_session();
        self.invalidate()
    }

    pub fn wants_text(&self) -> bool {
        self.active_ts_text_target().is_some()
    }

    pub fn input_text(&self) -> Option<&str> {
        self.active_ts_text_target()
            .map(|_| self.ts_input_text_cache.as_deref().unwrap_or(""))
    }

    pub fn pointer_active(&self) -> bool {
        self.ts_hover.is_some_and(|node| {
            self.scene
                .script
                .interaction_registry()
                .borrow()
                .node_capabilities(node)
                .contains(NodeInteractionCapabilities::CLICK)
        })
    }

    fn set_tray_param(&mut self, key: &str, value: Value) {
        if !self.tray_view.is_object() {
            self.tray_view = json!({});
        }
        self.tray_view[key] = value;
    }

    fn trigger_ai_summary_fetch(&mut self) {
        let extra = &mut self.screen.edit().extra;
        if extra["detail"].is_null() || extra["_summaryRequested"] == true {
            return;
        }
        extra["_summaryRequested"] = json!(true);
        extra["summaryError"] = Value::Null;
        let Some(request) = catalog::DetailEvent::panel_request(&self.screen.page) else {
            return;
        };
        self.invalidate();
        let (host, tx, id) = (self.host.clone(), self.tx.clone(), self.generation);
        self.runtime.spawn(async move {
            let panel = catalog::detail_panel(&host, request).await;
            let event = catalog::DetailEvent::Panel(panel);
            let _ = tx.send(Event::Detail(id, Box::new(event)));
        });
    }

    fn start_inline_download(&mut self, quality: u32, audio_only: bool) {
        let extra = &self.screen.page.extra;
        let detail = &extra["detail"];
        let vid = detail["bvid"]
            .as_str()
            .filter(|v| !v.is_empty())
            .or_else(|| extra["videoId"].as_str())
            .unwrap_or_default();
        let pid = writes::decimal(&extra["partId"]);
        if vid.is_empty() || pid.is_empty() {
            return;
        }
        let mut item = json!({
            "videoId": vid,
            "partId": pid,
            "title": s(&detail["title"]),
            "mode": if audio_only { "audio" } else { "video" },
        });
        if !audio_only {
            item["quality"] = json!(quality);
        }
        self.mutate("downloads.start", item);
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
                        self.discussion.focused.as_ref(),
                        thread_root,
                        thread_items,
                    ) {
                        DiscussionHostCommand::Action(act) => act,
                        DiscussionHostCommand::SetSort { order } => {
                            self.ts_set_comment_sort(order);
                            Action::None
                        }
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
                UiIntent::WatchAction(op) => {
                    use crate::projections::watch::WatchHostCommand;
                    match crate::projections::watch::resolve_watch_action(
                        &op,
                        &self.screen.projection(),
                        &self.screen.page,
                        &self.auth,
                        &self.queue,
                        self.player.status.position_ms,
                        self.media.playing(),
                    ) {
                        WatchHostCommand::Action(act) => act,
                        WatchHostCommand::OpenDrawer(section) => {
                            self.media_action(engine, "player.more", json!(section));
                            Action::None
                        }
                        WatchHostCommand::CopyText(text) => {
                            match self.copy_text(&text) {
                                Ok(()) => self.notify("已复制"),
                                Err(e) => self.notify(e),
                            }
                            Action::None
                        }
                        WatchHostCommand::QueryCardFacts(vid) => {
                            self.query_card_menu_facts(&vid);
                            Action::None
                        }
                        WatchHostCommand::SelectWatchTab(tab) => {
                            self.patch_route(json!({"watchSide": tab, "watchMobile": tab}));
                            self.watch_action(engine, "watch.tab", json!({"tab": tab}));
                            Action::None
                        }
                        WatchHostCommand::SelectEpisodeListTab(tab) => {
                            self.patch_route(json!({"watchQueue": tab}));
                            self.activate_control(json!({"kind": "episodeTab", "tab": tab}));
                            self.invalidate();
                            Action::None
                        }
                        WatchHostCommand::SelectSectionIndex(idx) => {
                            self.patch_route(json!({
                                "watchSectionIndex": idx,
                                "drawerSeason": idx,
                            }));
                            self.invalidate();
                            Action::None
                        }
                        WatchHostCommand::DismissResume => {
                            self.patch_route(json!({"resumeDismissed": true}));
                            self.invalidate();
                            Action::None
                        }
                        WatchHostCommand::DismissFocus => {
                            self.watch_action(engine, "watch.dismissFocus", Value::Null);
                            Action::None
                        }
                        WatchHostCommand::RetryFocus => {
                            self.watch_action(engine, "watch.retryFocus", Value::Null);
                            Action::None
                        }
                        WatchHostCommand::RetryRelated => {
                            self.supplement();
                            Action::None
                        }
                        WatchHostCommand::FetchAiSummary => {
                            self.trigger_ai_summary_fetch();
                            Action::None
                        }
                        WatchHostCommand::StartInlineDownload {
                            quality,
                            audio_only,
                        } => {
                            self.start_inline_download(quality, audio_only);
                            Action::None
                        }
                        WatchHostCommand::None => Action::None,
                    }
                }
                UiIntent::PlayerAction(op) => {
                    use crate::projections::player::PlayerHostCommand;
                    match crate::projections::player::resolve_player_action(
                        &op,
                        &self.player.status,
                        self.in_stage(),
                        self.fullscreen(),
                        self.pip,
                        self.media.locked,
                    ) {
                        PlayerHostCommand::Action(act) => act,
                        PlayerHostCommand::ScrubPreview(ms) => {
                            self.media.scrub = ms;
                            self.scene
                                .script
                                .stage_surface()
                                .borrow_mut()
                                .set_scrub_override(ms);
                            if ms.is_some() {
                                self.media.show();
                            }
                            self.dirty = true;
                            Action::None
                        }
                        PlayerHostCommand::SetControlsVisible(visible) => {
                            if visible {
                                self.media.show();
                            } else if !self.keep_video_controls() {
                                self.media.visible = false;
                            }
                            self.invalidate();
                            Action::None
                        }
                        PlayerHostCommand::OpenDrawer(section) => {
                            self.media_action(engine, "player.more", json!(section));
                            Action::None
                        }
                        PlayerHostCommand::SeekRelative(delta_ms) => {
                            let cur = self.player.status.position_ms as i64;
                            let dur = self.player.status.duration_ms as i64;
                            let target = (cur + delta_ms).clamp(0, dur.max(0)) as u64;
                            self.media_action(engine, "player.seek", json!({"ms": target}));
                            Action::None
                        }
                        PlayerHostCommand::None => Action::None,
                    }
                }
                UiIntent::DrawerAction(op) => {
                    use crate::projections::drawer::DrawerHostCommand;
                    match crate::projections::drawer::resolve_drawer_action(
                        &op,
                        &self.screen.projection(),
                        &self.screen.page,
                        &self.player.status,
                        &self.tracks,
                        &self.queue,
                        &self.media.downloads,
                        self.extensions.active_nodes(),
                        &self.media.scenes,
                    ) {
                        DrawerHostCommand::Action(act) => act,
                        DrawerHostCommand::CloseDrawer => {
                            self.close_drawer();
                            Action::None
                        }
                        DrawerHostCommand::SelectSection(sec) => {
                            let from_hub =
                                self.active_drawer.as_deref() == Some("hub") && sec != "hub";
                            if sec != "extension" {
                                self.extensions.drawer_id.clear();
                            }
                            if sec == "download" {
                                self.download_options();
                            }
                            if matches!(sec.as_str(), "subtitles" | "tracks" | "lyrics" | "chapters")
                            {
                                let _ = self.tracks.handle("tracks.lines", json!({"page": 0}));
                            }
                            if sec == "danmaku" {
                                let _ = self
                                    .tracks
                                    .handle("tracks.showStyle", json!({"enabled": true}));
                            }
                            if matches!(sec.as_str(), "plugins" | "extension") {
                                self.audio_scene("audioScenes.list", json!({}));
                                self.extensions_changed();
                            }
                            self.open_drawer(&sec, from_hub, None);
                            Action::None
                        }
                        DrawerHostCommand::SetAspect(ratio) => {
                            self.set_tray_param("aspectRatio", json!(ratio));
                            self.invalidate();
                            Action::None
                        }
                        DrawerHostCommand::SetMirror(enabled) => {
                            self.set_tray_param("mirrorHorizontal", json!(enabled));
                            self.invalidate();
                            Action::None
                        }
                        DrawerHostCommand::OpenExtension(id) => {
                            self.extensions.drawer_id = id.clone();
                            self.set_tray_param("extensionId", json!(id));
                            self.open_drawer("extension", true, None);
                            self.extensions_changed();
                            Action::None
                        }
                        DrawerHostCommand::SelectPart(part_id) => {
                            if let crate::projections::watch::WatchHostCommand::Action(a) =
                                crate::projections::watch::resolve_watch_action(
                                    &crate::bindings::ui_intents::WatchActionOp::SelectPart {
                                        part_id,
                                    },
                                    &self.screen.projection(),
                                    &self.screen.page,
                                    &self.auth,
                                    &self.queue,
                                    self.player.status.position_ms,
                                    self.media.playing(),
                                )
                            {
                                a
                            } else {
                                Action::None
                            }
                        }
                        DrawerHostCommand::SelectEpisode(episode_id) => {
                            if let crate::projections::watch::WatchHostCommand::Action(a) =
                                crate::projections::watch::resolve_watch_action(
                                    &crate::bindings::ui_intents::WatchActionOp::SelectEpisode {
                                        episode_id,
                                    },
                                    &self.screen.projection(),
                                    &self.screen.page,
                                    &self.auth,
                                    &self.queue,
                                    self.player.status.position_ms,
                                    self.media.playing(),
                                )
                            {
                                a
                            } else {
                                Action::None
                            }
                        }
                        DrawerHostCommand::SelectSeason(season_id) => {
                            let clean = season_id.trim().trim_start_matches("ss");
                            if !clean.is_empty() {
                                Action::Go(Route::new(
                                    "detail",
                                    json!({"videoId": format!("ss{clean}")}),
                                ))
                            } else {
                                Action::None
                            }
                        }
                        DrawerHostCommand::SelectSectionIndex(idx) => {
                            self.patch_route(json!({
                                "watchSectionIndex": idx,
                                "drawerSeason": idx,
                            }));
                            self.invalidate();
                            Action::None
                        }
                        DrawerHostCommand::SelectQueueRow(idx) => {
                            self.selected_queue_row = Some(idx);
                            Action::None
                        }
                        DrawerHostCommand::None => Action::None,
                    }
                }
                UiIntent::LiveAction(op) => {
                    use crate::projections::live::LiveHostCommand;
                    match crate::projections::live::resolve_live_action(
                        &op,
                        &self.screen.projection(),
                        &self.screen.page,
                        &self.auth,
                        &self.player.status,
                        self.media.locked,
                    ) {
                        LiveHostCommand::Action(act) => act,
                        LiveHostCommand::SelectQuality(q) => Action::Run("player.quality", json!(q)),
                        LiveHostCommand::SelectLine(idx) => Action::Run("player.line", json!(idx)),
                        LiveHostCommand::ToggleDanmaku => {
                            Action::Run("player.danmaku", Value::Null)
                        }
                        LiveHostCommand::SendDanmaku { room_id, msg } => {
                            Action::Run("live.sendDanmaku", json!({"roomId": room_id, "msg": msg}))
                        }
                        LiveHostCommand::None => Action::None,
                    }
                }
                UiIntent::PaletteAction(op) => {
                    use crate::bindings::ui_intents::PaletteActionOp;
                    self.dismiss_ts_overlay(engine, true);
                    match op {
                        PaletteActionOp::ExecuteRoute { route, params } => {
                            Action::Go(Route::new(route, params))
                        }
                        PaletteActionOp::ExecuteCommand { command, param } => {
                            Action::Run(command, param)
                        }
                        PaletteActionOp::DirectJump { query } => {
                            match crate::projections::search::palette_jump(
                                &self.scene.script.program(),
                                &query,
                            ) {
                                Ok(Some(act)) => act,
                                Ok(None) => Action::Go(Route::new(
                                    "search",
                                    json!({"query": query, "literal": true}),
                                )),
                                Err(e) => {
                                    self.notify(e.to_string());
                                    Action::None
                                }
                            }
                        }
                        PaletteActionOp::LiteralSearch { query, tab } => Action::Go(Route::new(
                            "search",
                            json!({"query": query, "tab": tab, "literal": true}),
                        )),
                        PaletteActionOp::OpenHelp => {
                            self.open_shortcut_help(engine);
                            Action::None
                        }
                    }
                }
                UiIntent::RetryMutation { seq, cancel } => {
                    if self.retry_confirm.as_ref().is_some_and(|(s, ..)| *s == seq)
                        && let Some((_, act, ..)) = self.retry_confirm.take()
                    {
                        self.invalidate();
                        if !cancel {
                            self.dispatch(engine, act);
                        }
                    }
                    continue;
                }
                UiIntent::SubmitHostInput { seq, value, cancel } => {
                    if self.pending_input.as_ref().is_some_and(|(s, ..)| *s == seq)
                        && let Some((_, _, _, mut act)) = self.pending_input.take()
                    {
                        self.invalidate();
                        if !cancel && let Some(input_text) = value {
                            fn substitute_input(val: &mut Value, text: &str) {
                                match val {
                                    Value::String(s) if s == "$input" => *s = text.to_owned(),
                                    Value::Array(items) => {
                                        for item in items {
                                            substitute_input(item, text);
                                        }
                                    }
                                    Value::Object(map) => {
                                        for v in map.values_mut() {
                                            substitute_input(v, text);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            if let Action::Run(_, ref mut payload) = act {
                                substitute_input(payload, &input_text);
                            }
                            self.dispatch(engine, act);
                        }
                    }
                    continue;
                }
                UiIntent::ActionBannerTrigger { ticket } => {
                    if let Some(act) = self.consume_notice_ticket(ticket) {
                        act
                    } else {
                        continue;
                    }
                }
                UiIntent::ActionBannerDismiss => {
                    self.dismiss_notice();
                    continue;
                }
            };
            if action != Action::None {
                self.dispatch(engine, action);
            }
        }
    }

    pub(super) fn flush_ts_scroll_events(&mut self, engine: &mut UiEngine) {
        let events = self.scene.script.scroll_store().borrow_mut().drain_events();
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
        let reg = self.scene.script.interaction_registry().borrow();
        if !reg.has_any_node_capabilities() {
            return None;
        }
        let (ts_idx, node, caps) = scoped_path.iter().enumerate().find_map(|(idx, &nid)| {
            let caps = reg.node_capabilities(nid);
            caps.intersects(mask).then_some((idx, nid, caps))
        })?;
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

    fn is_modal_backdrop(spec: Option<&lim_a11y::SemanticNode>) -> bool {
        spec.is_some_and(|spec| {
            spec.role == lim_a11y::accesskit::Role::Button
                && spec.role_description.as_deref() == Some("模态遮罩")
        })
    }

    fn ts_scroll_candidates(&self, hits: &[NodeId]) -> (Option<u32>, Option<u32>) {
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
        let allow_ts = ts_modal_open || self.updater_modal.is_some() || self.screen.route.name != "image";
        if !allow_ts {
            return (None, None);
        }
        let a11y = self
            .has_active_modal()
            .then(|| self.scene.script.a11y_store().borrow());
        let store = self.scene.script.scroll_store().borrow();
        if store.is_empty() {
            return (None, None);
        }
        let mut vert = None;
        let mut horiz = None;
        for &nid in scoped_hits {
            if Self::is_modal_backdrop(a11y.as_ref().and_then(|a| a.tree().get_node(nid))) {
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

    pub fn preedit(&mut self, _t: &str) {}

    pub fn replace_text(&mut self, t: &str) {
        if let Some(target) = self.active_ts_text_target() {
            let normalized = {
                let mut bridge = self.scene.script.text_input_bridge().borrow_mut();
                let mut store = self.scene.script.text_input_store().borrow_mut();
                let _ = bridge
                    .apply_host_edit_command(&mut store, lim_text_input::TextEditAction::SelectAll);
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
        if self.active_ts_text_target().is_some()
            && let Err(e) =
                self.apply_ts_edit_action(engine, lim_text_input::TextEditAction::InsertText(t.into()))
        {
            self.scene.error = Some(e);
        }
    }

    pub fn text(&mut self, t: &str) {
        if self.has_active_modal()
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
        }
    }

    pub(super) fn submit(&mut self, engine: &mut UiEngine) {
        if self.scene.script.ts_overlay_open() {
            match self.scene.script.submit_ts_overlay(engine) {
                Ok(true) => {
                    self.dirty = true;
                    self.flush_ts_intents(engine);
                }
                Ok(false) => {}
                Err(e) => self.scene.error = Some(e),
            }
        }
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
            if Self::is_modal_backdrop(a11y.tree().get_node(node)) {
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
        if self.scene.script.ts_overlay_open()
            && let Some(root) = self
                .scene
                .script
                .ts_overlay_modal_root()
                .filter(|&r| engine.contains_node(r))
        {
            return Some(root);
        }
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
        let path = self.ts_visual_path_for_node(engine, id);
        let (Some(sid), _) = self.ts_scroll_candidates(&path) else {
            return;
        };
        let Some(rect) = self.scene.bounds(engine, id) else {
            return;
        };
        // A nested list or dialog owns its viewport independently of the page behind it.
        let viewport = if self.primary_ts_scroll_id(engine) == Some(sid) {
            self.page_viewport()
        } else {
            let store = self.scene.script.scroll_store().borrow();
            let Some(bounds) = store
                .get(sid)
                .and_then(|binding| binding.node)
                .and_then(|node| self.scene.bounds(engine, node))
            else {
                return;
            };
            bounds
        };
        let dy = focus_scroll_delta(rect, viewport, self.scene.script.focus_bounds);
        if dy != 0. {
            self.apply_scroll_deltas(engine, [sid], 0., dy);
        }
    }

    pub(super) fn focusable_nodes(&self, engine: &mut UiEngine) -> Vec<NodeId> {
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
                        lim_ui_core::ClipScope::Children
                            | lim_ui_core::ClipScope::ContentAndChildren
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
                    let is_backdrop = modal_root.is_some() && Self::is_modal_backdrop(sem);
                    candidates.push((node, is_backdrop, [layout.size.width, layout.size.height]));
                }
                if let Ok(children) = engine.children(node) {
                    stack.extend(children.iter().rev().copied());
                }
            }
            (candidates, clip_sizes, modal_root.is_some())
        };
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
                .find(|n| u64::from(n.to_taffy()) == request.target_node.0),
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

    fn query_card_menu_facts(&mut self, video_id: &str) {
        let Some(mut item) = crate::projections::feed::card_menu_item_payload(
            &self.screen.page,
            video_id,
        )
        .or_else(|| {
            crate::projections::following::dynamic_video_card_payload(&self.screen.page, video_id)
        })
        .or_else(|| {
            self.screen.page.extra["related"]
                .as_array()?
                .iter()
                .find(|r| {
                    r["bvid"].as_str() == Some(video_id)
                        || r["videoId"].as_str() == Some(video_id)
                        || r["id"].as_str() == Some(video_id)
                })
                .map(|r| {
                    json!({
                        "videoId": video_id,
                        "aid": r["aid"],
                        "authorId": r["authorId"],
                        "authorName": r["authorName"],
                    })
                })
        }) else {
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
        let kind = self.scene.script.ts_overlay_kind();
        let name = match kind {
            Some(crate::script::TsOverlayKind::Menu) => match key {
                Key::Up => Some("Up"),
                Key::Down => Some("Down"),
                Key::Tab => Some("Tab"),
                Key::ShiftTab => Some("ShiftTab"),
                Key::Home => Some("Home"),
                Key::End => Some("End"),
                Key::Enter => Some("Enter"),
                Key::Space => Some("Space"),
                _ => None,
            },
            Some(crate::script::TsOverlayKind::Palette) => match key {
                Key::Up => Some("Up"),
                Key::Down => Some("Down"),
                Key::Tab => Some("Tab"),
                Key::ShiftTab => Some("ShiftTab"),
                Key::Enter => Some("Enter"),
                _ => None,
            },
            _ => None,
        };
        let Some(name) = name else {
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
        if self.has_active_modal() {
            if self.active_ts_text_target().is_some()
                && !self.ts_text_target_in_active_modal(engine)
            {
                self.blur_ts_text_input(engine);
            }
            if self.menu_key(engine, key) {
                return true;
            }
            if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Menu)
                && matches!(
                    key,
                    Key::Left | Key::Right | Key::Backspace | Key::Delete | Key::SelectAll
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
        match key {
            Key::Tab | Key::ShiftTab => {
                let nodes = self.focusable_nodes(engine);
                let n = nodes.len();
                if n > 0 {
                    let next_idx = match self
                        .focus
                        .and_then(|cur| nodes.iter().position(|&id| id == cur))
                    {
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
                    if let Some(rect) = self.scene.bounds(engine, id) {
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
            Key::Enter
                if self.scene.script.ts_overlay_kind()
                    == Some(crate::script::TsOverlayKind::Confirm) =>
            {
                self.submit(engine);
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
            let allow_ts =
                ts_modal_open || self.updater_modal.is_some() || self.screen.route.name != "image";
            let a11y = self
                .has_active_modal()
                .then(|| self.scene.script.a11y_store().borrow());
            if allow_ts {
                for &node in scoped_hits {
                    if Self::is_modal_backdrop(a11y.as_ref().and_then(|a| a.tree().get_node(node)))
                    {
                        break;
                    }
                    if let Some(sid) = store.find_by_node(node)
                        && !targets.contains(&sid)
                    {
                        targets.push(sid);
                    }
                }
            }
        }
        self.apply_scroll_deltas(engine, targets, dx, dy);
    }

    fn apply_scroll_deltas(
        &mut self,
        engine: &mut UiEngine,
        targets: impl IntoIterator<Item = u32>,
        dx: f32,
        dy: f32,
    ) {
        let mut rem_x = dx;
        let mut rem_y = dy;
        for sid in targets {
            if rem_x.abs() < 0.001 && rem_y.abs() < 0.001 {
                break;
            }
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

    fn gallery_pointer(&mut self, engine: &mut UiEngine, ev: &PointerEvent) -> bool {
        if self.screen.route.name != "image"
            || self.has_active_modal()
            || self.active_contact.is_some()
        {
            return false;
        }
        let [x, y] = ev.position.map(|v| v as f32);
        let id = ev.pointer as u64;
        let store = self.scene.script.gallery_surface().clone();
        if self.viewer_contacts.points.is_empty() {
            if ev.phase != PointerPhase::Down
                || ev.kind == PointerKind::Mouse && ev.buttons & pointer_buttons::PRIMARY == 0
            {
                return false;
            }
            let path = self.ts_visual_path_at(engine, x, y);
            if self
                .resolve_ts_target(&path, NodeInteractionCapabilities::CLICK)
                .is_some()
                || store.borrow().active_stage_node(engine).is_none()
                || store.borrow().stage(engine).is_none_or(|s| y < s.top)
            {
                return false;
            }
            self.viewer_contacts.edge =
                x < self.gesture_insets[3] || x > self.w - self.gesture_insets[1];
        } else if ev.phase != PointerPhase::Down && !self.viewer_contacts.points.contains_key(&id) {
            return false;
        }
        self.mouse = (x, y);
        let contacts = &mut self.viewer_contacts;
        let kind = match ev.phase {
            PointerPhase::Down => {
                contacts.points.insert(id, [x, y]);
                contacts.origin = [x, y];
                contacts.dragged = false;
                Some("down")
            }
            PointerPhase::Move => {
                contacts.points.insert(id, [x, y]);
                if !contacts.dragged && (x - contacts.origin[0]).hypot(y - contacts.origin[1]) >= 6.
                {
                    contacts.dragged = true;
                    Some("drag")
                } else {
                    None
                }
            }
            PointerPhase::Up => {
                contacts.points.remove(&id);
                Some("up")
            }
            PointerPhase::Cancel => {
                contacts.points.clear();
                Some("cancel")
            }
            _ => return false,
        };
        let input = contacts.sample([x, y]);
        let count = contacts.points.len();
        let edge = contacts.edge;
        if let Some(kind) = kind
            && let Err(e) = self.scene.script.viewer_gesture(
                engine,
                kind,
                input,
                count,
                ev.timestamp_ns as f64 / 1e6,
                edge,
            )
        {
            self.scene.error = Some(e);
        }
        if count > 0
            && let Err(e) = store.borrow().set_input(engine, input).and_then(|_| {
                self.scene
                    .script
                    .motion_store()
                    .borrow_mut()
                    .sync_mappings(engine)?;
                Ok(())
            })
        {
            self.scene.error = Some(e);
        }
        if kind.is_some() {
            self.flush_ts_intents(engine);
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
                            && ts_caps.contains(NodeInteractionCapabilities::CONTEXT_MENU)
                        {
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
                    let had_ts_hover = self.clear_ts_hover(engine);
                    self.mouse = (-1., -1.);
                    if had_ts_hover {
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
        let stage_gesture_node = self
            .scene
            .script
            .stage_surface()
            .borrow()
            .active_gesture_node(engine);
        let hit_stage_gesture = stage_gesture_node.is_some_and(|gn| ts_target == Some(gn));
        let video = hit_stage_gesture
            && !self.media.locked
            && !self.has_active_modal()
            && self.settings["enablePlayerGestures"] != false;
        let ts_long_press_target = if !self.has_active_modal() && !video {
            self.resolve_ts_target(&visual_path, NodeInteractionCapabilities::LONG_PRESS)
                .map(|(node, _, _)| node)
        } else {
            None
        };
        let (ts_vertical, ts_horizontal) = self.ts_scroll_candidates(&visual_path);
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
        // Domain-agnostic top-overscroll guard sampled at pointer-down before
        // gesture slop or inertia braking can alter the scroll container's rest state.
        let scroll_pull_blocked = edge.top
            || self.fetching
            || ts_vertical.is_none_or(|sid| {
                self.scene
                    .script
                    .scroll_store()
                    .borrow()
                    .get(sid)
                    .is_none_or(|b| !b.state.is_idle() || b.state.offset()[1] > 0.)
            });
        let now = crate::motion::now();
        let (ts_drag_target, ts_drag_pending) = if let Some(drag_tid) = raw_ts_drag_target {
            let drag_axis = self
                .scene
                .script
                .interaction_registry()
                .borrow()
                .node_drag_axis(drag_tid);
            let competes_with_scroll = match drag_axis {
                DragAxis::Horizontal => ts_vertical.is_some(),
                DragAxis::Vertical => ts_horizontal.is_some(),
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
            start: (x, y),
            last: (x, y),
            at: now,
            gesture: gesture::Gesture::down(
                x,
                y,
                now,
                (video || ts_long_press_target.is_some()) && !edge.any(),
            ),
            down_ns,
            last_ts_ns: down_ns,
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
            scroll_pull_blocked,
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
        self.pointer = Some(pointer);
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
            } else {
                self.clear_ts_hover(engine);
            }
            if !self.coarse
                && self.in_stage()
                && !self.has_active_modal()
                && self.media.rect.is_some_and(|[a, b, w, h]| {
                    Rect::from_xywh(a, b, w, h).contains(sk::Point::new(x, y))
                })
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
                if !detail.local_pos.is_some_and(|local| {
                    self.scene
                        .script
                        .stage_surface()
                        .borrow()
                        .write_drag(engine, drag_tid, local[0])
                }) {
                    self.dispatch_ts_interaction(
                        engine,
                        &InteractionIntent::Drag {
                            target: drag_tid,
                            phase: DragPhase::Move,
                            pointer: detail,
                        },
                    );
                }
            }
            self.dirty = true;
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
            p.scroll_pull_blocked = true;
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
                    if !move_detail.local_pos.is_some_and(|local| {
                        self.scene
                            .script
                            .stage_surface()
                            .borrow()
                            .write_drag(engine, drag_tid, local[0])
                    }) {
                        self.dispatch_ts_interaction(
                            engine,
                            &InteractionIntent::Drag {
                                target: drag_tid,
                                phase: DragPhase::Move,
                                pointer: move_detail,
                            },
                        );
                    }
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
        if first
            && let Some(axis) = axis
            && !p.video
        {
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
                    .begin_drag_with_edge(sid, p.scroll_pull_blocked)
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
            let store = self.scene.script.stage_surface().clone();
            let policy = store.borrow().gesture_policy();
            if let Some(policy) = policy
                && (p.video_active || dx.hypot(dy) >= policy.slop)
            {
                let [left, _, width, height] = self.media.rect.unwrap_or([0., 0., self.w, self.h]);
                let contact = [
                    (p.start.0 - left) / width.max(1.),
                    dx / width.max(1.),
                    dy / height.max(1.),
                    if axis == gesture::Axis::Horizontal {
                        1.
                    } else {
                        0.
                    },
                ];
                let initial = [
                    p.time as f32,
                    self.player.status.duration_ms as f32,
                    p.volume,
                    p.start_brightness,
                ];
                let request = store.borrow().write_contact(engine, contact, initial);
                if let Some(request) = request
                    && self
                        .scene
                        .script
                        .motion_store()
                        .borrow_mut()
                        .sync_mappings(engine)
                        .is_ok()
                    && let Ok(&v) = engine.get_slot(request)
                    && v.iter().all(|value| value.is_finite())
                    && matches!(v[0], 1. | 2. | 3.)
                {
                    match v[0] {
                        1. => {
                            let ms = (v[1] as u64).min(self.player.status.duration_ms);
                            self.media.scrub = Some(ms);
                            store.borrow_mut().set_scrub_override(Some(ms));
                        }
                        2. => {
                            self.player.set_volume(v[1].clamp(0., 1.));
                            p.mutated_volume = true;
                        }
                        3. => {
                            self.media.brightness = v[1].clamp(0., 1.);
                            p.mutated_brightness = true;
                        }
                        _ => unreachable!(),
                    }
                    store.borrow_mut().set_gesture(Some(v));
                    if !p.video_active {
                        p.video_active = true;
                        self.invalidate();
                    } else {
                        self.dirty = true;
                    }
                }
            }
        } else if let Some(sid) = p.ts_scroll_id {
            let dt = now
                .saturating_duration_since(p.at)
                .as_secs_f32()
                .clamp(0.005, 0.1);
            let drag_delta = if first && p.ts_vertical == Some(sid) {
                [p.start.0 - x, p.start.1 - y]
            } else {
                [p.last.0 - x, p.last.1 - y]
            };
            if let Err(e) = self.scene.script.scroll_store().borrow_mut().drag_by(
                sid,
                engine,
                drag_delta,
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
        if let Some(sid) = p.ts_scroll_id {
            let mut store = self.scene.script.scroll_store().borrow_mut();
            if p.ts_vertical == Some(sid)
                && (p.last.1 - y).abs() > 1e-4
                && store.state_snapshot(sid).is_ok_and(|s| s.pull_active)
                && let Err(e) = store.drag_by(sid, engine, [0.0, p.last.1 - y], 0.016)
            {
                self.scene.error = Some(e.into());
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
        if let gesture::End::Drag(_) = end {
            if let Some(ms) = self.media.scrub.take() {
                self.scene
                    .script
                    .stage_surface()
                    .borrow_mut()
                    .set_scrub_override(None);
                self.player.seek(ms);
            }
            if p.video {
                self.scene
                    .script
                    .stage_surface()
                    .borrow_mut()
                    .set_gesture(None);
                self.invalidate()
            }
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
        } else if !self.has_active_modal() {
            let _ = self.blur_ts_text_input(engine);
        }
    }

    pub fn pointer_cancel(&mut self, engine: &mut UiEngine) {
        let ts_ns = self.pointer.as_ref().map_or(0, |p| p.last_ts_ns);
        self.pointer_cancel_at(engine, ts_ns);
    }

    fn pointer_cancel_at(&mut self, engine: &mut UiEngine, ts_ns: u64) {
        if !self.viewer_contacts.points.is_empty() {
            self.viewer_contacts = Default::default();
            if let Err(err) = self.scene.script.viewer_gesture(
                engine,
                "cancel",
                [0.; 4],
                0,
                ts_ns as f64 / 1e6,
                false,
            ) {
                self.scene.error = Some(err);
            }
            self.flush_ts_intents(engine);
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
                || self.scene.script.stage_surface().borrow().gesture_kind() != 0;
            let restore = self
                .scene
                .script
                .stage_surface()
                .borrow()
                .gesture_policy()
                .is_none_or(|v| v.rollback);
            if p.mutated_volume && restore {
                self.player.set_volume(p.volume);
            }
            if p.mutated_brightness && restore {
                self.media.brightness = p.start_brightness;
            }
            self.media.boost = false;
            self.scene
                .script
                .stage_surface()
                .borrow_mut()
                .set_gesture(None);
            self.media.scrub = None;
            self.scene
                .script
                .stage_surface()
                .borrow_mut()
                .set_scrub_override(None);
            if rollback {
                self.invalidate();
            } else {
                self.dirty = true;
            }
        }
    }

    pub(super) fn pointer_hold_deadline(&self) -> Option<Instant> {
        let p = self.pointer.as_ref()?;
        if p.ts_long_press_target.is_some() {
            return p.gesture.hold_deadline();
        }
        if p.video
            && !self.media.locked
            && !p.edge.any()
            && !p.edge_blocked
            && p.boost.is_none()
            && self
                .scene
                .script
                .stage_surface()
                .borrow()
                .gesture_policy()
                .is_some_and(|v| v.boost_speed > 0.)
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
            .filter(|p| p.ts_long_press_target.is_some())
        else {
            return;
        };
        if ev.phase == PointerPhase::Up && p.gesture.hold_deadline().is_some() {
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
        }
    }

    pub(super) fn poll_input(&mut self, engine: &mut UiEngine, now: Instant) {
        if let Some(p) = &mut self.pointer
            && p.ts_long_press_target.is_some()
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
            && let Some(policy) = { self.scene.script.stage_surface().borrow().gesture_policy() }
            && policy.boost_speed > 0.
            && p.gesture.tick(now)
        {
            p.boost = Some(self.player.status.speed);
            self.player.set_speed(policy.boost_speed);
            self.media.boost = true;
            self.invalidate()
        }
        if self.suggest_at.is_some_and(|at| at <= now) {
            self.suggest_at = None;
            let text = self
                .active_input_text()
                .unwrap_or_else(|| self.search_suggest_query.clone());
            self.program_event(json!({"type":"due","page":self.generation,"text":text,
                "focused":self.wants_text() && !self.has_active_modal() && !self.is_composing()}));
        }
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;

    #[test]
    fn backdrop_requires_explicit_semantics_even_when_dismissal_is_blocked() {
        use lim_a11y::{SemanticNode, accesskit::Role};

        let mut button = SemanticNode::new(Role::Button);
        assert!(!App::is_modal_backdrop(None));
        assert!(!App::is_modal_backdrop(Some(&button)));
        button.role_description = Some("模态遮罩".into());
        button.disabled = true;
        assert!(App::is_modal_backdrop(Some(&button)));
        button.role = Role::Dialog;
        assert!(!App::is_modal_backdrop(Some(&button)));
    }

    #[test]
    fn focus_reveals_partial_edges_inside_both_scroll_and_content_bounds() {
        let viewport = Rect::new(0., 80., 360., 640.);
        let delta = |top, bottom, bounds| {
            focus_scroll_delta(Rect::new(0., top, 100., bottom), viewport, bounds)
        };
        assert_eq!(delta(90., 130., [100., 600.]), -10.);
        assert_eq!(delta(570., 610., [100., 600.]), 10.);
        assert_eq!(delta(70., 110., [0., 800.]), -10.);
        assert_eq!(delta(610., 650., [0., 800.]), 10.);
        assert_eq!(delta(80., 640., [0., 800.]), 0.);
        assert_eq!(delta(50., 720., [0., 800.]), 0.);
        assert_eq!(delta(90., 720., [0., 800.]), 10.);
        assert_eq!(delta(10., 630., [0., 800.]), -10.);
        assert_eq!(delta(90., 130., [650., 800.]), 0.);
    }
}
