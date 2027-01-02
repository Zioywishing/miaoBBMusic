//! Closed-enum UI intent queue bridging TS Signals event handlers back to
//! `crate::model::Action` (and host-resolved M2-M4 page operations) without
//! exposing any generic host dispatch method, raw paths, URLs, or credentials.
//!
//! Architecture invariants:
//! - Zero pure frontend UI state round-trips (no select menus, filter toggles,
//!   suggestion dismissal, local sort/filter, input prompts, or draft clobbering).
//! - All mutating/destructive item operations require a non-empty stable business `id`.
//! - Zero Han/Chinese UI copy anywhere in this file.

#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc};

use lim_rquickjs::rquickjs::{self, Ctx, Exception, Function, Object, Value as JsValue};
use serde_json::{Map, Number, Value as JsonValue, json};

use crate::model::{Action, Route};

const MAX_PENDING_INTENTS: usize = 64;
const MAX_PARAMS_FIELDS: usize = 16;
const MAX_PARAM_KEY_LEN: usize = 32;
const MAX_PARAM_STRING_CHARS: usize = 512;
const MAX_PARAM_STRING_BYTES: usize = MAX_PARAM_STRING_CHARS * 4;
const MAX_SHORT_ID_LEN: usize = 128;
const MAX_BATCH_IDS: usize = 128;
const MAX_QUEUE_IDS: usize = 1024;
const MAX_JS_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

// User-editable text field limits measured in Unicode scalar values (`chars().count()`),
// paired with a UTF-8 byte ceiling (`max_chars * 4`) to guard against pathological payloads.
const MAX_EDIT_DRAFT_CHARS: usize = 1024;
const MAX_QUERY_TEXT_CHARS: usize = 512;
const MAX_BLOCK_KEYWORD_CHARS: usize = 256;
const MAX_FOLDER_NAME_CHARS: usize = 128;
const MAX_FOLDER_INTRO_CHARS: usize = 512;
const MAX_COMMENT_CHARS: usize = 1000;
const MAX_TAG_NAME_CHARS: usize = 64;
const MAX_TAG_ASSIGN_IDS: usize = 64;
const MAX_EMOTE_TOKEN_CHARS: usize = 64;
const MAX_DIAGNOSTICS_TEXT_CHARS: usize = 1024;
const MAX_GRAPH_JSON_CHARS: usize = 32_768;
const MAX_DANMAKU_CHARS: usize = 100;
const MAX_LIVE_DANMAKU_CHARS: usize = 40;
const MAX_SCENE_NAME_CHARS: usize = 64;
const MAX_BOOKMARK_LABEL_CHARS: usize = 128;
const MAX_LYRIC_INPUT_CHARS: usize = 65_536;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SettingsActionOp {
    Logout,
    ClearCache,
    ImportBackup,
    ExportBackup,
    CopyDiagnostics { text: String },
    AddBlockUp { mid: String },
    AddBlockKeyword { pattern: String, is_regex: bool },
    RemoveBlockKeyword { id: String },
    RemoveBlockUp { mid: String },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LoginActionOp {
    StartQr,
    PollQr,
    Logout,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MessageActionOp {
    Body {
        index: usize,
    },
    Actor {
        index: usize,
    },
    Cover {
        index: usize,
    },
    Control {
        item_id: String,
        control_index: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DownloadActionOp {
    Play { id: String, title: String },
    Detail { id: String },
    Pause { id: String },
    Resume { id: String },
    Cancel { id: String },
    Remove { id: String },
    RemoveBatch { ids: Vec<String> },
    ClearAll,
    PlayAll { titles: Vec<(String, String)> },
    SetQuota { quota_gb: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExtensionGraphOpKind {
    Import,
    Save,
    Restore,
    Remove,
}

impl ExtensionGraphOpKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Save => "save",
            Self::Restore => "restore",
            Self::Remove => "remove",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExtensionActionOp {
    Import,
    Refresh,
    Install,
    Defer,
    Discard,
    Enable {
        id: String,
    },
    Disable {
        id: String,
    },
    ModelCancel {
        id: String,
    },
    Remove {
        id: String,
    },
    Rollback {
        id: String,
    },
    Reload {
        id: String,
    },
    Cancel {
        id: String,
    },
    ModelSelect {
        id: String,
        model: String,
    },
    ModelRemove {
        id: String,
        model: String,
    },
    ModelImport {
        id: String,
        model: String,
    },
    Move {
        id: String,
        delta: i32,
    },
    SetParam {
        id: String,
        param_id: String,
        value: f32,
    },
    SetPreset {
        id: String,
        preset_label: String,
    },
    RunTask {
        id: String,
        task_id: String,
    },
    ControllerAction {
        id: String,
        action_key: String,
    },
    ControllerJob {
        id: String,
        cancel: bool,
    },
    GraphPreset {
        id: String,
        preset: String,
    },
    GraphOp {
        id: String,
        graph_op: ExtensionGraphOpKind,
        value: String,
    },
    PanelHit {
        id: String,
        hit_index: usize,
        mount: String,
        revision: u64,
    },
    PanelSlider {
        id: String,
        hit_index: usize,
        value: f32,
        mount: Option<String>,
        param_index: Option<usize>,
        revision: Option<u64>,
        drag_continue: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CardMenuOp {
    QueryFacts { video_id: String },
    QueueNext { video_id: String },
    Enqueue { video_id: String },
    AddWatchLater { video_id: String, aid: Option<u64> },
    RemoveWatchLater { video_id: String, aid: Option<u64> },
    BlockAuthor { video_id: String },
    UnblockAuthor { video_id: String },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FeedActionOp {
    OpenVideo {
        index: usize,
    },
    OpenAuthor {
        mid: String,
    },
    CardMenu(CardMenuOp),
    SelectCategory {
        category: String,
    },
    SelectBoard {
        board: String,
    },
    SelectWeeklyIssue {
        weekly_number: u32,
        weekly_name: String,
    },
    PlayChart,
    LoadMore,
    Refresh,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SearchActionOp {
    Cancel,
    SyncQueryForSuggest {
        query: String,
    },
    Submit {
        query: String,
        accept_suggestion: bool,
    },
    SelectTab {
        tab: &'static str,
    },
    ApplyFilter {
        key: &'static str,
        value: JsonValue,
    },
    ResetFilters,
    SelectKeyword {
        keyword: String,
    },
    RemoveHistory {
        keyword: String,
    },
    ClearHistory,
    OpenDirectJump {
        query: String,
    },
    SearchAsKeyword,
    OpenResult {
        index: usize,
    },
    OpenResultAuthor {
        mid: String,
    },
    CardMenu(CardMenuOp),
    ToggleFollowUser {
        index: usize,
        mid: String,
        follow: bool,
    },
    LoadMore,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FavoritesActionOp {
    SwitchTopTab {
        tab: &'static str,
    },
    SelectFolder {
        scope: &'static str,
        folder_id: String,
        replace: bool,
    },
    SetCloudOrder {
        order: &'static str,
    },
    SetCloudKeyword {
        keyword: String,
    },
    CreateLocalFolder {
        parent_id: Option<String>,
        name: String,
    },
    RenameLocalFolder {
        folder_id: String,
        name: String,
    },
    DeleteLocalFolder {
        folder_id: String,
    },
    CreateCloudFolder {
        title: String,
        is_private: bool,
    },
    EditCloudFolder {
        folder_id: String,
        title: Option<String>,
        intro: Option<String>,
        is_private: Option<bool>,
    },
    DeleteCloudFolder {
        folder_id: String,
    },
    UnsubscribeCloudFolder {
        folder_id: String,
    },
    ImportCloudFolder {
        folder_id: String,
        target_folder_id: Option<String>,
        name: Option<String>,
    },
    ExportFolderM3u8 {
        scope: &'static str,
        folder_id: String,
    },
    OrganizeTransfer {
        target_folder_id: String,
        mode: &'static str,
    },
    PlayAll {
        ids: Option<Vec<String>>,
    },
    EnqueueAll {
        ids: Option<Vec<String>>,
    },
    OpenVideo {
        id: String,
    },
    RemoveVideo {
        id: String,
    },
    OpenVideoAuthor {
        mid: String,
    },
    QueueNext {
        id: String,
    },
    Enqueue {
        id: String,
    },
    AddWatchLater {
        id: String,
    },
    BlockAuthor {
        id: String,
    },
    OrganizeVideo {
        id: String,
        mode: &'static str,
    },
    PickerToggle {
        id: String,
    },
    PickerSubmit,
    PickerCancel,
    PickerRetry,
    SelectPgcTarget {
        tab: &'static str,
        follow_type: Option<u8>,
        follow_status: Option<u8>,
        timeline_type: Option<u8>,
        date: Option<String>,
    },
    OpenSeason {
        index: usize,
    },
    SetPgcFollowStatus {
        season_id: u64,
        status: u8,
    },
    UnfollowSeason {
        season_id: u64,
    },
    OpenEpisode {
        index: usize,
    },
    LoadMore,
    Refresh,
    Back,
    GoLogin,
    GoSearch,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum HistoryActionOp {
    SwitchTab { tab: &'static str },
    SelectBusiness { business: &'static str },
    SetQuery { query: String },
    SetCloudPaused { paused: bool },
    ClearSearch,
    ClearLocalHistory,
    ClearCloudHistory,
    ResumeCloudHistory,
    RetryCloudShadow,
    OpenItem { id: String },
    OpenAuthor { mid: String },
    RemoveItem { id: String },
    QueueNext { id: String },
    Enqueue { id: String },
    AddWatchLater { id: String },
    BlockAuthor { id: String },
    LoadMore,
    GoLogin,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WatchLaterActionOp {
    SwitchTopTab { tab: &'static str },
    SetFilter { pending: bool },
    PlayAll,
    EnqueueAll,
    ClearViewed,
    ClearAll,
    OpenItem { id: String },
    OpenAuthor { mid: String },
    RemoveItem { id: String },
    QueueNext { id: String },
    Enqueue { id: String },
    BlockAuthor { id: String },
    GoLogin,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DynamicCardOp {
    OpenDynamic {
        dynamic_id: String,
    },
    OpenDynamicVideo {
        dynamic_id: String,
        orig: bool,
    },
    OpenDynamicImage {
        dynamic_id: String,
        index: usize,
        orig: bool,
    },
    OpenDynamicRichLink {
        dynamic_id: String,
        url_index: usize,
        orig: bool,
    },
    OpenDynamicAttachment {
        dynamic_id: String,
        attachment_index: usize,
        orig: bool,
    },
    OpenDynamicComments {
        dynamic_id: String,
    },
    ToggleDynamicLike {
        dynamic_id: String,
        liked: bool,
    },
    CopyDynamicLink {
        dynamic_id: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FollowingActionOp {
    SelectCreator { host_mid: String },
    OpenRelations,
    SelectFeedType { feed_type: &'static str },
    OpenVideo { index: usize },
    OpenAuthor { mid: String },
    CardMenu(CardMenuOp),
    DynamicCard(DynamicCardOp),
    LoadMore,
    Refresh,
    GoLogin,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SpaceActionOp {
    SelectTab { tab: &'static str },
    SetOrder { order: &'static str },
    SetKeyword { keyword: String },
    ToggleFollow { mid: String, follow: bool },
    ToggleBlock { mid: String, block: bool },
    OpenGroups { mid: String },
    OpenRelations { tab: &'static str, standalone: bool },
    OpenVideo { index: usize },
    OpenAuthor { mid: String },
    OpenFolder { index: usize },
    CardMenu(CardMenuOp),
    DynamicCard(DynamicCardOp),
    LoadMore,
    Refresh,
    RetryProfile,
    RetryFeed,
    GoLogin,
    Back,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CollectionActionOp {
    OpenVideo { index: usize },
    OpenAuthor { mid: String },
    CardMenu(CardMenuOp),
    PlayAll,
    EnqueueAll,
    LoadMore,
    Refresh,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum GroupsActionOp {
    OpenGroup { tag_id: i64 },
    OpenUser { mid: String },
    OpenAssign { mid: String },
    CreateGroup { name: String },
    RenameGroup { tag_id: i64, name: String },
    DeleteGroup { tag_id: i64 },
    SetUserTags { fid: String, tag_ids: Vec<i64> },
    LoadMore,
    Refresh,
    GoLogin,
    Back,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DiscussionActionOp {
    SetSort {
        sort: &'static str,
    },
    OpenAuthor {
        mid: String,
    },
    OpenThread {
        root_rpid: u64,
        highlight_rpid: Option<u64>,
    },
    CloseThread,
    ToggleLike {
        rpid: u64,
        liked: bool,
    },
    DeleteComment {
        rpid: u64,
    },
    CopyComment {
        rpid: u64,
    },
    OpenPicture {
        rpid: u64,
        index: usize,
    },
    OpenRichLink {
        rpid: u64,
        url_index: usize,
    },
    LoadEmotes,
    PostComment {
        message: String,
        root_rpid: Option<u64>,
        parent_rpid: Option<u64>,
    },
    RecordRecentEmote {
        text: String,
    },
    LoadMore,
    LoadThreadMore,
    RetryComments,
    RetryThread,
    RetryFocused,
    Refresh,
    GoLogin,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DynamicActionOp {
    OpenAuthor {
        mid: String,
    },
    ToggleFollowAuthor {
        follow: bool,
    },
    ToggleLike {
        liked: bool,
    },
    CopyLink,
    OpenImage {
        index: usize,
        orig: bool,
    },
    OpenAttachment {
        attachment_index: usize,
        orig: bool,
    },
    OpenOrig,
    OpenRichLink {
        block_index: usize,
        url_index: usize,
        orig: bool,
    },
    Refresh,
    GoLogin,
    Back,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ImageViewerActionOp {
    Step { delta: i32 },
    CopyLink,
    CopyPostLink,
    RetryOriginal,
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WatchActionOp {
    PlayCurrent,
    SelectPart {
        part_id: String,
    },
    SelectEpisode {
        episode_id: String,
    },
    SelectSeason {
        season_id: String,
    },
    SelectSection {
        section_index: usize,
    },
    SeekChapter {
        ms: u64,
    },
    Interact {
        action: &'static str,
        multiply: u8,
        select_like: bool,
    },
    OpenFavoritesPicker,
    FollowAuthor {
        follow: bool,
    },
    SetPgcFollowStatus {
        status: u8,
    },
    FollowSeries {
        follow: bool,
    },
    ToggleWatchLater,
    EnqueueCurrent,
    RestartFromZero,
    CopyVideoLink,
    CopyProgressLink,
    StartInlineDownload {
        quality: u32,
        audio_only: bool,
    },
    FetchAiSummary,
    ToggleAutoNext {
        enabled: bool,
    },
    QueuePlay {
        index: usize,
        video_id: String,
        part_id: String,
    },
    QueueMove {
        index: usize,
        to: usize,
        video_id: String,
        part_id: String,
    },
    QueueRemove {
        index: usize,
        video_id: String,
        part_id: String,
    },
    QueueClear,
    QueueCycleMode,
    EnqueueAllEpisodes,
    OpenRelated {
        index: usize,
    },
    OpenRelatedAuthor {
        mid: String,
    },
    CardMenu(CardMenuOp),
    OpenAuthor {
        mid: String,
    },
    ResumePlay {
        part_index: usize,
        position_ms: u64,
    },
    DismissResume,
    DismissFocus,
    RetryFocus,
    RetryRelated,
    RetryDetail,
    OpenDrawer {
        section: String,
    },
    SelectTab {
        tab: &'static str,
    },
    SelectEpisodeListTab {
        tab: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PlayerActionOp {
    Toggle,
    Seek { ms: u64 },
    SeekRelative { delta_ms: i64 },
    ScrubPreview { ms: Option<u64> },
    SetVolume { volume: f32 },
    ToggleMute,
    SetSpeed { speed: f64 },
    SetQuality { quality: u32 },
    SetAudioQuality { quality: u32 },
    SetLine { index: usize },
    ToggleFullscreen,
    TogglePip,
    ToggleLock,
    SetControlsVisible { visible: bool },
    ToggleDanmaku,
    ToggleSubtitles,
    Screenshot,
    SetAudioFocus { enabled: bool },
    Retry,
    Prev,
    Next,
    OpenDrawer { section: String },
    ConfirmAutoNext,
    CancelAutoNext,
    ClearLoop,
    ClosePlayer,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DrawerActionOp {
    Close,
    SelectSection { section: String },
    SetAspect { ratio: &'static str },
    SetMirror { enabled: bool },
    SetSleepMinutes { minutes: u32 },
    SetSleepStopAt { mode: &'static str },
    SetLoopA,
    SetLoopB,
    ClearLoop,
    AddBookmark { label: String },
    RemoveBookmark { id: String },
    SeekBookmark { ms: u64 },
    TracksDanmaku { enabled: bool },
    TracksSubtitles { enabled: bool },
    TracksChapters { enabled: bool },
    TracksStyleToggle { key: &'static str, value: bool },
    TracksStyleNumber { key: &'static str, value: f32 },
    TracksPrimary { track: Option<String> },
    TracksSecondary { track: Option<String> },
    TracksOffset { ms: i64 },
    TracksRetry { target: &'static str },
    TracksManual,
    TracksLyricOp {
        op: &'static str,
        line: Option<usize>,
        input: Option<String>,
        version: Option<u64>,
    },
    SendDanmaku {
        text: String,
        mode: u8,
        color: String,
    },
    DownloadStartBatch {
        quality: u32,
        audio_only: bool,
        part_ids: Vec<String>,
    },
    SceneSave { name: String },
    SceneRestore { id: String },
    SceneRename { id: String, name: String },
    SceneCopy { id: String, name: String },
    SceneOverwrite { id: String },
    SceneDelete { id: String },
    PluginBypass { enabled: bool },
    PluginMove { id: String, delta: i32 },
    OpenExtension { id: String },
    QueuePlay {
        index: usize,
        video_id: String,
        part_id: String,
    },
    QueueMove {
        index: usize,
        to: usize,
        video_id: String,
        part_id: String,
    },
    QueueRemove {
        index: usize,
        video_id: String,
        part_id: String,
    },
    QueueClear,
    QueueCycleMode,
    QueueToggleAutoNext { enabled: bool },
    EnqueueAllEpisodes,
    SelectPart { part_id: String },
    SelectEpisode { episode_id: String },
    SelectSeason { season_id: String },
    SelectSectionIndex { section_index: usize },
    SeekChapter { ms: u64 },
    SelectQueueRow { index: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LiveActionOp {
    SelectTab { tab: &'static str },
    SelectArea {
        parent_area_id: String,
        area_id: String,
    },
    OpenRoom { room_id: u64 },
    OpenAuthor { mid: String },
    FollowAnchor { mid: String, follow: bool },
    SendDanmaku { msg: String },
    SelectQuality { quality: u32 },
    SelectLine { index: usize },
    ToggleDanmaku,
    Refresh,
    LoadMore,
    GoLogin,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PaletteActionOp {
    ExecuteRoute {
        route: &'static str,
        params: JsonValue,
    },
    ExecuteCommand {
        command: &'static str,
        param: JsonValue,
    },
    DirectJump {
        query: String,
    },
    LiteralSearch {
        query: String,
        tab: &'static str,
    },
    OpenHelp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum LoadFailurePhase {
    Initial,
    Refresh,
    Append,
}

/// Strictly validated closed-enum UI intent emitted from TS Signals widgets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UiIntent {
    Action(Action),
    Retry { phase: Option<LoadFailurePhase> },
    SettingsAction(SettingsActionOp),
    LoginAction(LoginActionOp),
    MessageAction(MessageActionOp),
    DownloadAction(DownloadActionOp),
    ExtensionAction(ExtensionActionOp),
    FeedAction(FeedActionOp),
    SearchAction(SearchActionOp),
    FavoritesAction(FavoritesActionOp),
    HistoryAction(HistoryActionOp),
    WatchLaterAction(WatchLaterActionOp),
    FollowingAction(FollowingActionOp),
    SpaceAction(SpaceActionOp),
    CollectionAction(CollectionActionOp),
    GroupsAction(GroupsActionOp),
    DiscussionAction(DiscussionActionOp),
    DynamicAction(DynamicActionOp),
    ImageViewerAction(ImageViewerActionOp),
    WatchAction(WatchActionOp),
    PlayerAction(PlayerActionOp),
    DrawerAction(DrawerActionOp),
    LiveAction(LiveActionOp),
    PaletteAction(PaletteActionOp),
    RetryMutation { seq: u64, cancel: bool },
    SubmitHostInput {
        seq: u64,
        value: Option<String>,
        cancel: bool,
    },
    ActionBannerTrigger { ticket: u64 },
    ActionBannerDismiss,
}

/// Bounded owner-thread queue of validated UI navigation and whitelisted
/// command intents emitted by TS Signals widgets.
#[derive(Default)]
pub(crate) struct UiIntentStore {
    pending: Vec<UiIntent>,
    pending_drawer_anchors: std::collections::HashMap<String, Option<[f32; 4]>>,
}

impl UiIntentStore {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Drains all queued validated intents in FIFO order.
    pub(crate) fn take_all(&mut self) -> Vec<UiIntent> {
        std::mem::take(&mut self.pending)
    }

    /// Stores the latest validated anchor rect for a drawer section open intent.
    pub(crate) fn set_drawer_anchor(&mut self, section: String, anchor: Option<[f32; 4]>) {
        self.pending_drawer_anchors.insert(section, anchor);
    }

    /// Consumes any validated anchor rect queued for `section`.
    pub(crate) fn take_drawer_anchor(&mut self, section: &str) -> Option<[f32; 4]> {
        self.pending_drawer_anchors.remove(section).flatten()
    }

    /// Drops all pending intents (e.g. during teardown or unmount).
    pub(crate) fn clear(&mut self) {
        self.pending.clear();
        self.pending_drawer_anchors.clear();
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.pending.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn push_for_test(&mut self, intent: UiIntent) {
        self.pending.push(intent);
    }

    fn push(&mut self, intent: UiIntent) -> Result<(), String> {
        if self.pending.len() >= MAX_PENDING_INTENTS {
            return Err(format!(
                "QueueFull: pending UI intents exceeded limit ({MAX_PENDING_INTENTS})"
            ));
        }
        self.pending.push(intent);
        Ok(())
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn allowed_command(command: &str) -> Option<&'static str> {
    match command {
        "history.articleNotice" => Some("history.articleNotice"),
        "ui.dismiss" => Some("ui.dismiss"),
        "ui.dismissSessionExpired" => Some("ui.dismissSessionExpired"),
        "ui.loginHint" => Some("ui.loginHint"),
        "ui.update.check" => Some("ui.update.check"),
        "ui.update.start" => Some("ui.update.start"),
        "ui.update.cancel" => Some("ui.update.cancel"),
        "ui.update.browser" => Some("ui.update.browser"),
        "ui.append" => Some("ui.append"),
        "player.toggle" => Some("player.toggle"),
        "player.next" => Some("player.next"),
        "player.prev" => Some("player.prev"),
        "player.sleep" => Some("player.sleep"),
        "player.queue" => Some("player.queue"),
        "player.close" => Some("player.close"),
        _ => None,
    }
}

fn validate_setting_update(
    key: &str,
    val: &JsValue<'_>,
) -> Result<(&'static str, JsonValue), String> {
    match key {
        "themeMode" => {
            let text = req_str_val(val, "value", 32)?;
            if !matches!(text.as_str(), "system" | "light" | "dark") {
                return Err(format!("InvalidParams: invalid themeMode '{text}'"));
            }
            Ok(("themeMode", JsonValue::String(text)))
        }
        "glassMode" => {
            let text = req_str_val(val, "value", 32)?;
            if !matches!(
                text.as_str(),
                "auto" | "liquid" | "liquidPerformance" | "blur" | "tint"
            ) {
                return Err(format!("InvalidParams: invalid glassMode '{text}'"));
            }
            Ok(("glassMode", JsonValue::String(text)))
        }
        "preferredVideoQualityWifi" | "preferredVideoQualityCellular" => {
            let canonical = if key == "preferredVideoQualityWifi" {
                "preferredVideoQualityWifi"
            } else {
                "preferredVideoQualityCellular"
            };
            let text = req_str_val(val, "value", 32)?;
            if !matches!(
                text.as_str(),
                "highest" | "1080p60" | "1080p+" | "1080p" | "720p" | "480p"
            ) {
                return Err(format!("InvalidParams: invalid video quality '{text}'"));
            }
            Ok((canonical, JsonValue::String(text)))
        }
        "preferredAudioQuality" => {
            let text = req_str_val(val, "value", 32)?;
            if !matches!(text.as_str(), "auto" | "flac" | "high" | "standard") {
                return Err(format!("InvalidParams: invalid audio quality '{text}'"));
            }
            Ok(("preferredAudioQuality", JsonValue::String(text)))
        }
        "preferredLiveQuality" => {
            let qn = parse_nonneg_u64(val, "value", 100_000)?;
            if !matches!(qn, 0 | 80 | 150 | 250 | 400 | 10000 | 20000) {
                return Err(format!("InvalidParams: invalid live quality '{qn}'"));
            }
            Ok(("preferredLiveQuality", JsonValue::Number(Number::from(qn))))
        }
        "showHomeCategories"
        | "showSearchHistory"
        | "showSearchDiscovery"
        | "showComments"
        | "showCommentBadges"
        | "showRelated"
        | "showVideoChapters"
        | "enablePlayQueue"
        | "restoreQueueOnLaunch"
        | "showDanmaku"
        | "showSubtitles"
        | "autoPlayNext"
        | "enableMiniPlayer"
        | "enablePlayerGestures"
        | "autoRotateFullscreen"
        | "resumePlayback"
        | "showResumePrompt"
        | "syncCloudHistory" => {
            let canonical = match key {
                "showHomeCategories" => "showHomeCategories",
                "showSearchHistory" => "showSearchHistory",
                "showSearchDiscovery" => "showSearchDiscovery",
                "showComments" => "showComments",
                "showCommentBadges" => "showCommentBadges",
                "showRelated" => "showRelated",
                "showVideoChapters" => "showVideoChapters",
                "enablePlayQueue" => "enablePlayQueue",
                "restoreQueueOnLaunch" => "restoreQueueOnLaunch",
                "showDanmaku" => "showDanmaku",
                "showSubtitles" => "showSubtitles",
                "autoPlayNext" => "autoPlayNext",
                "enableMiniPlayer" => "enableMiniPlayer",
                "enablePlayerGestures" => "enablePlayerGestures",
                "autoRotateFullscreen" => "autoRotateFullscreen",
                "resumePlayback" => "resumePlayback",
                "showResumePrompt" => "showResumePrompt",
                "syncCloudHistory" => "syncCloudHistory",
                _ => unreachable!(),
            };
            let Some(b) = val.as_bool() else {
                return Err(format!(
                    "TypeMismatch: setting '{canonical}' must be a boolean, got {:?}",
                    val.type_of()
                ));
            };
            Ok((canonical, JsonValue::Bool(b)))
        }
        other => Err(format!(
            "InvalidParams: setting key '{other}' is not whitelisted"
        )),
    }
}

fn validate_param_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > MAX_PARAM_KEY_LEN {
        return Err(format!(
            "InvalidParams: param key length must be 1..={MAX_PARAM_KEY_LEN}"
        ));
    }
    let bytes = key.as_bytes();
    if !bytes[0].is_ascii_alphabetic()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(format!("InvalidParams: invalid param key '{key}'"));
    }
    let lower = key.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "path"
            | "url"
            | "uri"
            | "token"
            | "cookie"
            | "cookies"
            | "header"
            | "headers"
            | "authorization"
            | "secret"
            | "password"
            | "method"
            | "prototype"
            | "constructor"
    ) || lower.contains("path")
        || lower.contains("url")
        || lower.contains("token")
        || lower.contains("cookie")
        || lower.contains("header")
    {
        return Err(format!("InvalidParams: forbidden param key '{key}'"));
    }
    Ok(())
}

enum ParseError {
    /// Security or protocol violation: throws a JS exception to preserve hard guardrails.
    Fatal(String),
    /// User-entered text exceeded its Unicode character ceiling: returns structured
    /// `{ ok: false, code: 'TOO_LONG', field, maxChars }` without throwing or enqueuing.
    TooLong {
        field: &'static str,
        max_chars: usize,
    },
}

impl From<String> for ParseError {
    fn from(msg: String) -> Self {
        Self::Fatal(msg)
    }
}

fn req_str_val(val: &JsValue<'_>, field: &str, max_bytes: usize) -> Result<String, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: '{field}' must be a string, got {:?}",
            val.type_of()
        ));
    };
    let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    if text.len() > max_bytes {
        return Err(format!(
            "InvalidParams: '{field}' exceeds {max_bytes} bytes"
        ));
    }
    Ok(text)
}

fn req_nonempty_str(obj: &Object<'_>, field: &str, max_bytes: usize) -> Result<String, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let text = req_str_val(&val, field, max_bytes)?;
    if text.trim().is_empty() {
        return Err(format!("InvalidParams: '{field}' must not be empty"));
    }
    Ok(text)
}

fn req_nonempty_unicode_id(
    obj: &Object<'_>,
    field: &str,
    max_chars: usize,
) -> Result<String, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: '{field}' must be a string, got {:?}",
            val.type_of()
        ));
    };
    let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    if text.trim().is_empty() {
        return Err(format!("InvalidParams: '{field}' must not be empty"));
    }
    let max_bytes = max_chars.saturating_mul(4);
    if text.len() > max_bytes || text.chars().count() > max_chars {
        return Err(format!(
            "InvalidParams: '{field}' exceeds {max_chars} characters"
        ));
    }
    Ok(text)
}

fn req_user_text_val(
    val: &JsValue<'_>,
    field: &'static str,
    max_chars: usize,
) -> Result<String, ParseError> {
    let Some(s) = val.as_string() else {
        return Err(ParseError::Fatal(format!(
            "TypeMismatch: '{field}' must be a string, got {:?}",
            val.type_of()
        )));
    };
    let text = s
        .to_string()
        .map_err(|e| ParseError::Fatal(format!("JsError: {e}")))?;
    let max_bytes = max_chars.saturating_mul(4);
    if text.len() > max_bytes || text.chars().count() > max_chars {
        return Err(ParseError::TooLong { field, max_chars });
    }
    Ok(text)
}

fn req_nonempty_user_text(
    obj: &Object<'_>,
    field: &'static str,
    max_chars: usize,
) -> Result<String, ParseError> {
    let val: JsValue<'_> = obj
        .get(field)
        .map_err(|e| ParseError::Fatal(format!("JsError: {e}")))?;
    let text = req_user_text_val(&val, field, max_chars)?;
    if text.trim().is_empty() {
        return Err(ParseError::Fatal(format!(
            "InvalidParams: '{field}' must not be empty"
        )));
    }
    Ok(text)
}

fn opt_user_text(
    obj: &Object<'_>,
    field: &'static str,
    max_chars: usize,
) -> Result<Option<String>, ParseError> {
    let val: JsValue<'_> = obj
        .get(field)
        .map_err(|e| ParseError::Fatal(format!("JsError: {e}")))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    req_user_text_val(&val, field, max_chars).map(Some)
}

fn opt_nonempty_unicode_str(
    obj: &Object<'_>,
    field: &str,
    max_chars: usize,
) -> Result<Option<String>, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: '{field}' must be a string, got {:?}",
            val.type_of()
        ));
    };
    let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
    if text.trim().is_empty() {
        return Err(format!("InvalidParams: '{field}' must not be empty"));
    }
    let max_bytes = max_chars.saturating_mul(4);
    if text.len() > max_bytes || text.chars().count() > max_chars {
        return Err(format!(
            "InvalidParams: '{field}' exceeds {max_chars} characters"
        ));
    }
    Ok(Some(text))
}

fn opt_bool(obj: &Object<'_>, field: &str) -> Result<Option<bool>, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    val.as_bool()
        .map(Some)
        .ok_or_else(|| format!("TypeMismatch: '{field}' must be a boolean"))
}

fn opt_u64(obj: &Object<'_>, field: &str, max_val: u64) -> Result<Option<u64>, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    parse_nonneg_u64(&val, field, max_val).map(Some)
}

fn opt_usize(obj: &Object<'_>, field: &str, max_val: usize) -> Result<Option<usize>, String> {
    opt_u64(obj, field, max_val as u64).map(|opt| opt.map(|n| n as usize))
}

fn parse_nonneg_u64(val: &JsValue<'_>, field: &str, max_val: u64) -> Result<u64, String> {
    if let Some(i) = val.as_int() {
        if i < 0 || (i as u64) > max_val {
            return Err(format!("InvalidParams: '{field}' out of range"));
        }
        return Ok(i as u64);
    }
    if let Some(f) = val.as_float() {
        if !f.is_finite() || f.fract() != 0.0 || f < 0.0 || f > max_val as f64 {
            return Err(format!("InvalidParams: '{field}' must be a valid integer"));
        }
        return Ok(f as u64);
    }
    Err(format!(
        "TypeMismatch: '{field}' must be a non-negative integer, got {:?}",
        val.type_of()
    ))
}

fn req_usize(obj: &Object<'_>, field: &str, max_val: usize) -> Result<usize, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let n = parse_nonneg_u64(&val, field, max_val as u64)?;
    Ok(n as usize)
}

fn req_bool(obj: &Object<'_>, field: &str) -> Result<bool, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    val.as_bool().ok_or_else(|| {
        format!(
            "TypeMismatch: '{field}' must be a boolean, got {:?}",
            val.type_of()
        )
    })
}

fn req_unit_f32(obj: &Object<'_>, field: &str) -> Result<f32, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let num = val
        .as_float()
        .or_else(|| val.as_int().map(f64::from))
        .ok_or_else(|| {
            format!(
                "TypeMismatch: '{field}' must be a number, got {:?}",
                val.type_of()
            )
        })?;
    if !num.is_finite() || !(0.0..=1.0).contains(&num) {
        return Err(format!("InvalidParams: '{field}' must be in [0, 1]"));
    }
    Ok(num as f32)
}

fn req_token_str(obj: &Object<'_>, field: &str, max_bytes: usize) -> Result<String, String> {
    let text = req_nonempty_str(obj, field, max_bytes)?;
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!(
            "InvalidParams: '{field}' contains invalid characters"
        ));
    }
    Ok(text)
}

fn parse_opt_id_list(
    obj: &Object<'_>,
    field: &str,
    max_len: usize,
) -> Result<Option<Vec<String>>, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(arr) = val.as_array() else {
        return Err(format!(
            "TypeMismatch: '{field}' must be an array, got {:?}",
            val.type_of()
        ));
    };
    if arr.len() > max_len {
        return Err(format!("InvalidParams: '{field}' length exceeds {max_len}"));
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr.iter::<JsValue<'_>>() {
        let v = item.map_err(|e| format!("JsError: {e}"))?;
        let id = req_str_val(&v, field, MAX_SHORT_ID_LEN)?;
        if id.trim().is_empty() {
            return Err(format!("InvalidParams: empty id in '{field}'"));
        }
        out.push(id);
    }
    Ok(Some(out))
}

fn check_allowed_keys(obj: &Object<'_>, kind: &str, allowed: &[&str]) -> Result<(), String> {
    for entry in obj.props::<String, JsValue<'_>>() {
        let (key, prop_val) = entry.map_err(|e| format!("JsError: {e}"))?;
        if prop_val.is_undefined() {
            continue;
        }
        if !allowed.contains(&key.as_str()) {
            return Err(format!(
                "InvalidIntent: unexpected property '{key}' for intent '{kind}'"
            ));
        }
    }
    Ok(())
}

fn parse_param_scalar(val: &JsValue<'_>, key: &str) -> Result<JsonValue, String> {
    if val.is_null() {
        return Ok(JsonValue::Null);
    }
    if let Some(b) = val.as_bool() {
        return Ok(JsonValue::Bool(b));
    }
    if let Some(i) = val.as_int() {
        return Ok(JsonValue::Number(Number::from(i)));
    }
    if let Some(f) = val.as_float() {
        if !f.is_finite() {
            return Err(format!("InvalidParams: non-finite number for '{key}'"));
        }
        const MAX_SAFE_INT: f64 = 9_007_199_254_740_991.0;
        if f.fract() == 0.0 && (-MAX_SAFE_INT..=MAX_SAFE_INT).contains(&f) {
            if f >= 0.0 {
                return Ok(JsonValue::Number(Number::from(f as u64)));
            }
            return Ok(JsonValue::Number(Number::from(f as i64)));
        }
        let num = Number::from_f64(f)
            .ok_or_else(|| format!("InvalidParams: invalid number for '{key}'"))?;
        return Ok(JsonValue::Number(num));
    }
    if let Some(s) = val.as_string() {
        let text = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        if text.len() > MAX_PARAM_STRING_BYTES || text.chars().count() > MAX_PARAM_STRING_CHARS {
            return Err(format!(
                "InvalidParams: string param '{key}' exceeds {MAX_PARAM_STRING_CHARS} characters"
            ));
        }
        return Ok(JsonValue::String(text));
    }
    Err(format!(
        "TypeMismatch: route param '{key}' must be a scalar (string | number | boolean | null), got {:?}",
        val.type_of()
    ))
}

fn parse_route_params(val: &JsValue<'_>) -> Result<JsonValue, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(JsonValue::Null);
    }
    if val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: intent.params must be a plain object, got {:?}",
            val.type_of()
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: intent.params must be a plain object, got {:?}",
            val.type_of()
        ));
    };

    let mut map = Map::new();
    for entry in obj.props::<String, JsValue<'_>>() {
        let (key, prop_val) = entry.map_err(|e| format!("JsError: {e}"))?;
        if prop_val.is_undefined() {
            continue;
        }
        validate_param_key(&key)?;
        if map.len() >= MAX_PARAMS_FIELDS {
            return Err(format!(
                "InvalidParams: too many route params (max {MAX_PARAMS_FIELDS})"
            ));
        }
        let scalar = parse_param_scalar(&prop_val, &key)?;
        map.insert(key, scalar);
    }
    Ok(JsonValue::Object(map))
}

fn parse_card_menu_op(
    obj: &Object<'_>,
    scope_name: &str,
    op: &str,
) -> Option<Result<CardMenuOp, ParseError>> {
    let parse_aid = |obj: &Object<'_>| -> Result<Option<u64>, ParseError> {
        let val: JsValue<'_> = obj.get("aid").map_err(|e| format!("JsError: {e}"))?;
        if val.is_undefined() || val.is_null() {
            return Ok(None);
        }
        parse_nonneg_u64(&val, "aid", u64::MAX)
            .map(|n| (n > 0).then_some(n))
            .map_err(Into::into)
    };
    let res = match op {
        "queryCardFacts" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId"])?;
            Ok(CardMenuOp::QueryFacts {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
            })
        })(),
        "queueNext" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId"])?;
            Ok(CardMenuOp::QueueNext {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
            })
        })(),
        "enqueue" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId"])?;
            Ok(CardMenuOp::Enqueue {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
            })
        })(),
        "addWatchLater" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId", "aid"])?;
            Ok(CardMenuOp::AddWatchLater {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
                aid: parse_aid(obj)?,
            })
        })(),
        "removeWatchLater" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId", "aid"])?;
            Ok(CardMenuOp::RemoveWatchLater {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
                aid: parse_aid(obj)?,
            })
        })(),
        "blockAuthor" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId"])?;
            Ok(CardMenuOp::BlockAuthor {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
            })
        })(),
        "unblockAuthor" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "videoId"])?;
            Ok(CardMenuOp::UnblockAuthor {
                video_id: req_nonempty_str(obj, "videoId", 128)?,
            })
        })(),
        _ => return None,
    };
    Some(res)
}

fn parse_feed_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    if let Some(card_op) = parse_card_menu_op(obj, "feedAction.cardMenu", op.as_str()) {
        return card_op.map(|c| UiIntent::FeedAction(FeedActionOp::CardMenu(c)));
    }
    match op.as_str() {
        "openVideo" => {
            check_allowed_keys(obj, "feedAction.openVideo", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::FeedAction(FeedActionOp::OpenVideo { index }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "feedAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::FeedAction(FeedActionOp::OpenAuthor { mid }))
        }
        "selectCategory" => {
            check_allowed_keys(
                obj,
                "feedAction.selectCategory",
                &["kind", "op", "category"],
            )?;
            let category = req_token_str(obj, "category", 64)?;
            Ok(UiIntent::FeedAction(FeedActionOp::SelectCategory {
                category,
            }))
        }
        "selectBoard" => {
            check_allowed_keys(obj, "feedAction.selectBoard", &["kind", "op", "board"])?;
            let board = req_token_str(obj, "board", 64)?;
            Ok(UiIntent::FeedAction(FeedActionOp::SelectBoard { board }))
        }
        "selectWeeklyIssue" => {
            check_allowed_keys(
                obj,
                "feedAction.selectWeeklyIssue",
                &["kind", "op", "weeklyNumber", "weeklyName"],
            )?;
            let num_val: JsValue<'_> = obj
                .get("weeklyNumber")
                .map_err(|e| format!("JsError: {e}"))?;
            let weekly_number =
                parse_nonneg_u64(&num_val, "weeklyNumber", u64::from(u32::MAX))? as u32;
            let name_val: JsValue<'_> =
                obj.get("weeklyName").map_err(|e| format!("JsError: {e}"))?;
            let weekly_name = req_user_text_val(&name_val, "weeklyName", MAX_QUERY_TEXT_CHARS)?;
            Ok(UiIntent::FeedAction(FeedActionOp::SelectWeeklyIssue {
                weekly_number,
                weekly_name,
            }))
        }
        "playChart" => {
            check_allowed_keys(obj, "feedAction.playChart", &["kind", "op"])?;
            Ok(UiIntent::FeedAction(FeedActionOp::PlayChart))
        }
        "loadMore" => {
            check_allowed_keys(obj, "feedAction.loadMore", &["kind", "op"])?;
            Ok(UiIntent::FeedAction(FeedActionOp::LoadMore))
        }
        "refresh" => {
            check_allowed_keys(obj, "feedAction.refresh", &["kind", "op"])?;
            Ok(UiIntent::FeedAction(FeedActionOp::Refresh))
        }
        other => Err(format!("InvalidIntent: unsupported feedAction op '{other}'").into()),
    }
}

fn parse_search_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "cancel" | "resetFilters" | "clearHistory" | "searchAsKeyword" | "loadMore" => {
            check_allowed_keys(obj, "searchAction.simple", &["kind", "op"])?;
            let parsed = match op.as_str() {
                "cancel" => SearchActionOp::Cancel,
                "resetFilters" => SearchActionOp::ResetFilters,
                "clearHistory" => SearchActionOp::ClearHistory,
                "searchAsKeyword" => SearchActionOp::SearchAsKeyword,
                "loadMore" => SearchActionOp::LoadMore,
                _ => unreachable!(),
            };
            Ok(UiIntent::SearchAction(parsed))
        }
        "syncQueryForSuggest" | "openDirectJump" => {
            check_allowed_keys(obj, "searchAction.query", &["kind", "op", "query"])?;
            let val: JsValue<'_> = obj.get("query").map_err(|e| format!("JsError: {e}"))?;
            let query = req_user_text_val(&val, "query", MAX_EDIT_DRAFT_CHARS)?;
            let parsed = if op == "syncQueryForSuggest" {
                SearchActionOp::SyncQueryForSuggest { query }
            } else {
                SearchActionOp::OpenDirectJump { query }
            };
            Ok(UiIntent::SearchAction(parsed))
        }
        "submit" => {
            check_allowed_keys(
                obj,
                "searchAction.submit",
                &["kind", "op", "query", "acceptSuggestion"],
            )?;
            let val: JsValue<'_> = obj.get("query").map_err(|e| format!("JsError: {e}"))?;
            let query = req_user_text_val(&val, "query", MAX_EDIT_DRAFT_CHARS)?;
            let accept_suggestion = opt_bool(obj, "acceptSuggestion")?.unwrap_or(false);
            Ok(UiIntent::SearchAction(SearchActionOp::Submit {
                query,
                accept_suggestion,
            }))
        }
        "selectTab" => {
            check_allowed_keys(obj, "searchAction.selectTab", &["kind", "op", "tab"])?;
            let raw = req_nonempty_str(obj, "tab", 16)?;
            let tab = match raw.as_str() {
                "video" => "video",
                "bangumi" => "bangumi",
                "ft" => "ft",
                "live" => "live",
                "user" => "user",
                other => {
                    return Err(format!("InvalidParams: unsupported search tab '{other}'").into());
                }
            };
            Ok(UiIntent::SearchAction(SearchActionOp::SelectTab { tab }))
        }
        "applyFilter" => {
            check_allowed_keys(
                obj,
                "searchAction.applyFilter",
                &["kind", "op", "key", "value"],
            )?;
            let raw_key = req_nonempty_str(obj, "key", 32)?;
            let val: JsValue<'_> = obj.get("value").map_err(|e| format!("JsError: {e}"))?;
            let Some(&(canonical, _, numeric, choices)) = crate::bindings::routes::SEARCH_FIELDS
                .iter()
                .find(|&&(k, alias, _, _)| k == raw_key || (!alias.is_empty() && alias == raw_key))
            else {
                return Err(format!(
                    "InvalidParams: search filter key '{raw_key}' is not whitelisted"
                )
                .into());
            };
            let value = if numeric {
                let n = if let Some(s) = val.as_string() {
                    let txt = s.to_string().map_err(|e| format!("JsError: {e}"))?;
                    txt.trim()
                        .parse::<u64>()
                        .map_err(|_| format!("InvalidParams: '{canonical}' must be uint"))?
                } else {
                    parse_nonneg_u64(&val, "value", 10_000)?
                };
                if n > 10_000 {
                    return Err(format!("InvalidParams: '{canonical}' out of range").into());
                }
                JsonValue::Number(Number::from(n))
            } else {
                let s = req_str_val(&val, "value", 32)?;
                if !choices.is_empty() && !choices.contains(&s.as_str()) {
                    return Err(format!("InvalidParams: invalid {canonical} '{s}'").into());
                }
                if !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    return Err(format!("InvalidParams: invalid {canonical} value").into());
                }
                JsonValue::String(s)
            };
            Ok(UiIntent::SearchAction(SearchActionOp::ApplyFilter {
                key: canonical,
                value,
            }))
        }
        "selectKeyword" | "removeHistory" => {
            check_allowed_keys(obj, "searchAction.keyword", &["kind", "op", "keyword"])?;
            let keyword = req_nonempty_user_text(obj, "keyword", MAX_QUERY_TEXT_CHARS)?;
            if op == "selectKeyword" {
                Ok(UiIntent::SearchAction(SearchActionOp::SelectKeyword {
                    keyword,
                }))
            } else {
                Ok(UiIntent::SearchAction(SearchActionOp::RemoveHistory {
                    keyword,
                }))
            }
        }
        "openResult" => {
            check_allowed_keys(obj, "searchAction.openResult", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::SearchAction(SearchActionOp::OpenResult { index }))
        }
        "openResultAuthor" => {
            check_allowed_keys(obj, "searchAction.openResultAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::SearchAction(SearchActionOp::OpenResultAuthor {
                mid,
            }))
        }
        "toggleFollowUser" => {
            check_allowed_keys(
                obj,
                "searchAction.toggleFollowUser",
                &["kind", "op", "index", "mid", "follow"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let mid = parse_decimal_mid(obj)?;
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::SearchAction(SearchActionOp::ToggleFollowUser {
                index,
                mid,
                follow,
            }))
        }
        other => {
            if let Some(card_op) = parse_card_menu_op(obj, "searchAction.cardMenu", other) {
                return card_op.map(|c| UiIntent::SearchAction(SearchActionOp::CardMenu(c)));
            }
            Err(format!("InvalidIntent: unsupported searchAction op '{other}'").into())
        }
    }
}

fn parse_settings_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "logout" => {
            check_allowed_keys(obj, "settingsAction.logout", &["kind", "op"])?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::Logout))
        }
        "clearCache" => {
            check_allowed_keys(obj, "settingsAction.clearCache", &["kind", "op"])?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::ClearCache))
        }
        "importBackup" => {
            check_allowed_keys(obj, "settingsAction.importBackup", &["kind", "op"])?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::ImportBackup))
        }
        "exportBackup" => {
            check_allowed_keys(obj, "settingsAction.exportBackup", &["kind", "op"])?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::ExportBackup))
        }
        "copyDiagnostics" => {
            check_allowed_keys(
                obj,
                "settingsAction.copyDiagnostics",
                &["kind", "op", "text"],
            )?;
            let text = req_nonempty_user_text(obj, "text", MAX_DIAGNOSTICS_TEXT_CHARS)?;
            if text.contains("://") || text.contains('\0') {
                return Err("InvalidParams: diagnostics text contains forbidden content"
                    .to_string()
                    .into());
            }
            Ok(UiIntent::SettingsAction(
                SettingsActionOp::CopyDiagnostics { text },
            ))
        }
        "addBlockUp" => {
            check_allowed_keys(obj, "settingsAction.addBlockUp", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::AddBlockUp {
                mid,
            }))
        }
        "addBlockKeyword" => {
            check_allowed_keys(
                obj,
                "settingsAction.addBlockKeyword",
                &["kind", "op", "pattern", "isRegex"],
            )?;
            let is_regex = req_bool(obj, "isRegex")?;
            let pattern = req_nonempty_user_text(obj, "pattern", MAX_BLOCK_KEYWORD_CHARS)?;
            Ok(UiIntent::SettingsAction(
                SettingsActionOp::AddBlockKeyword { pattern, is_regex },
            ))
        }
        "removeBlockKeyword" => {
            check_allowed_keys(
                obj,
                "settingsAction.removeBlockKeyword",
                &["kind", "op", "id"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::SettingsAction(
                SettingsActionOp::RemoveBlockKeyword { id },
            ))
        }
        "removeBlockUp" => {
            check_allowed_keys(obj, "settingsAction.removeBlockUp", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::RemoveBlockUp {
                mid,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported settingsAction op '{other}'").into()),
    }
}

fn parse_login_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    check_allowed_keys(obj, "loginAction", &["kind", "op"])?;
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "startQr" => Ok(UiIntent::LoginAction(LoginActionOp::StartQr)),
        "pollQr" => Ok(UiIntent::LoginAction(LoginActionOp::PollQr)),
        "logout" => Ok(UiIntent::LoginAction(LoginActionOp::Logout)),
        other => Err(format!(
            "InvalidIntent: unsupported loginAction op '{other}'"
        )),
    }
}

fn parse_message_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "body" => {
            check_allowed_keys(obj, "messageAction.body", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 10_000)?;
            Ok(UiIntent::MessageAction(MessageActionOp::Body { index }))
        }
        "actor" => {
            check_allowed_keys(obj, "messageAction.actor", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 10_000)?;
            Ok(UiIntent::MessageAction(MessageActionOp::Actor { index }))
        }
        "cover" => {
            check_allowed_keys(obj, "messageAction.cover", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 10_000)?;
            Ok(UiIntent::MessageAction(MessageActionOp::Cover { index }))
        }
        "control" => {
            check_allowed_keys(
                obj,
                "messageAction.control",
                &["kind", "op", "itemId", "controlIndex"],
            )?;
            let item_id = req_nonempty_unicode_id(obj, "itemId", MAX_SHORT_ID_LEN)?;
            let control_index = req_usize(obj, "controlIndex", 16)?;
            Ok(UiIntent::MessageAction(MessageActionOp::Control {
                item_id,
                control_index,
            }))
        }
        other => Err(format!(
            "InvalidIntent: unsupported messageAction op '{other}'"
        )),
    }
}

fn download_title(value: &JsValue<'_>) -> Result<String, String> {
    let title = req_str_val(value, "title", MAX_PARAM_STRING_BYTES)?;
    if title.chars().count() > MAX_PARAM_STRING_CHARS || title.contains('\0') {
        return Err("InvalidParams: invalid playback title".into());
    }
    Ok(title)
}

fn parse_download_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "play" => {
            check_allowed_keys(obj, "downloadAction.play", &["kind", "op", "id", "title"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let value = obj.get("title").map_err(|e| format!("JsError: {e}"))?;
            let title = download_title(&value)?;
            Ok(UiIntent::DownloadAction(DownloadActionOp::Play {
                id,
                title,
            }))
        }
        "detail" | "pause" | "resume" | "cancel" | "remove" => {
            check_allowed_keys(obj, "downloadAction.item", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "detail" => DownloadActionOp::Detail { id },
                "pause" => DownloadActionOp::Pause { id },
                "resume" => DownloadActionOp::Resume { id },
                "cancel" => DownloadActionOp::Cancel { id },
                "remove" => DownloadActionOp::Remove { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::DownloadAction(action))
        }
        "clearAll" => {
            check_allowed_keys(obj, "downloadAction.clearAll", &["kind", "op"])?;
            Ok(UiIntent::DownloadAction(DownloadActionOp::ClearAll))
        }
        "playAll" => {
            check_allowed_keys(obj, "downloadAction.playAll", &["kind", "op", "titles"])?;
            let pairs: rquickjs::Array<'_> =
                obj.get("titles").map_err(|e| format!("JsError: {e}"))?;
            if pairs.len() > MAX_QUEUE_IDS {
                return Err("InvalidParams: too many playback titles".into());
            }
            let mut titles = Vec::with_capacity(pairs.len());
            for pair in pairs.iter::<rquickjs::Array<'_>>() {
                let pair = pair.map_err(|e| format!("JsError: {e}"))?;
                if pair.len() != 2 {
                    return Err("InvalidParams: expected [id, title]".into());
                }
                let key = pair.get(0).map_err(|e| format!("JsError: {e}"))?;
                let id = req_str_val(&key, "id", MAX_SHORT_ID_LEN)?;
                if id.trim().is_empty() {
                    return Err("InvalidParams: missing playback id".into());
                }
                let value = pair.get(1).map_err(|e| format!("JsError: {e}"))?;
                titles.push((id, download_title(&value)?));
            }
            Ok(UiIntent::DownloadAction(DownloadActionOp::PlayAll {
                titles,
            }))
        }
        "setQuota" => {
            check_allowed_keys(obj, "downloadAction.setQuota", &["kind", "op", "quotaGb"])?;
            let val: JsValue<'_> = obj.get("quotaGb").map_err(|e| format!("JsError: {e}"))?;
            let quota_gb = parse_nonneg_u64(&val, "quotaGb", 20)?;
            if !matches!(quota_gb, 1 | 2 | 5 | 10 | 20) {
                return Err(format!("InvalidParams: invalid quotaGb '{quota_gb}'"));
            }
            Ok(UiIntent::DownloadAction(DownloadActionOp::SetQuota {
                quota_gb,
            }))
        }
        "removeBatch" => {
            check_allowed_keys(obj, "downloadAction.removeBatch", &["kind", "op", "ids"])?;
            let ids_val: JsValue<'_> = obj.get("ids").map_err(|e| format!("JsError: {e}"))?;
            let Some(arr) = ids_val.as_array() else {
                return Err(format!(
                    "TypeMismatch: 'ids' must be an array, got {:?}",
                    ids_val.type_of()
                ));
            };
            if arr.is_empty() || arr.len() > MAX_BATCH_IDS {
                return Err(format!(
                    "InvalidParams: 'ids' length must be 1..={MAX_BATCH_IDS}"
                ));
            }
            let mut ids = Vec::with_capacity(arr.len());
            for item in arr.iter::<JsValue<'_>>() {
                let v = item.map_err(|e| format!("JsError: {e}"))?;
                let id = req_str_val(&v, "ids[]", MAX_SHORT_ID_LEN)?;
                if id.is_empty() {
                    return Err("InvalidParams: empty id in removeBatch".into());
                }
                ids.push(id);
            }
            Ok(UiIntent::DownloadAction(DownloadActionOp::RemoveBatch {
                ids,
            }))
        }
        other => Err(format!(
            "InvalidIntent: unsupported downloadAction op '{other}'"
        )),
    }
}

fn parse_extension_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "import" => {
            check_allowed_keys(obj, "extensionAction.import", &["kind", "op"])?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::Import))
        }
        "refresh" => {
            check_allowed_keys(obj, "extensionAction.refresh", &["kind", "op"])?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::Refresh))
        }
        "install" => {
            check_allowed_keys(obj, "extensionAction.install", &["kind", "op"])?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::Install))
        }
        "defer" => {
            check_allowed_keys(obj, "extensionAction.defer", &["kind", "op"])?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::Defer))
        }
        "discard" => {
            check_allowed_keys(obj, "extensionAction.discard", &["kind", "op"])?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::Discard))
        }
        "enable" | "disable" | "modelCancel" | "remove" | "rollback" | "reload" | "cancel" => {
            check_allowed_keys(obj, "extensionAction.id", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "enable" => ExtensionActionOp::Enable { id },
                "disable" => ExtensionActionOp::Disable { id },
                "modelCancel" => ExtensionActionOp::ModelCancel { id },
                "remove" => ExtensionActionOp::Remove { id },
                "rollback" => ExtensionActionOp::Rollback { id },
                "reload" => ExtensionActionOp::Reload { id },
                "cancel" => ExtensionActionOp::Cancel { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::ExtensionAction(action))
        }
        "modelSelect" | "modelRemove" | "modelImport" => {
            check_allowed_keys(obj, "extensionAction.model", &["kind", "op", "id", "model"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let model = req_nonempty_str(obj, "model", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "modelSelect" => ExtensionActionOp::ModelSelect { id, model },
                "modelRemove" => ExtensionActionOp::ModelRemove { id, model },
                "modelImport" => ExtensionActionOp::ModelImport { id, model },
                _ => unreachable!(),
            };
            Ok(UiIntent::ExtensionAction(action))
        }
        "move" => {
            check_allowed_keys(obj, "extensionAction.move", &["kind", "op", "id", "delta"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let d_val: JsValue<'_> = obj.get("delta").map_err(|e| format!("JsError: {e}"))?;
            let delta = d_val
                .as_int()
                .or_else(|| {
                    d_val
                        .as_float()
                        .filter(|f| *f == -1.0 || *f == 1.0)
                        .map(|f| f as i32)
                })
                .filter(|d| *d == -1 || *d == 1)
                .ok_or_else(|| "InvalidParams: delta must be -1 or 1".to_string())?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::Move {
                id,
                delta,
            }))
        }
        "setParam" => {
            check_allowed_keys(
                obj,
                "extensionAction.setParam",
                &["kind", "op", "id", "paramId", "value"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let param_id = req_nonempty_unicode_id(obj, "paramId", MAX_SHORT_ID_LEN)?;
            let value = req_unit_f32(obj, "value")?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::SetParam {
                id,
                param_id,
                value,
            }))
        }
        "setPreset" => {
            check_allowed_keys(
                obj,
                "extensionAction.setPreset",
                &["kind", "op", "id", "presetLabel"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let preset_label = req_nonempty_unicode_id(obj, "presetLabel", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::SetPreset {
                id,
                preset_label,
            }))
        }
        "runTask" => {
            check_allowed_keys(
                obj,
                "extensionAction.runTask",
                &["kind", "op", "id", "taskId"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let task_id = req_nonempty_str(obj, "taskId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::RunTask {
                id,
                task_id,
            }))
        }
        "controllerAction" => {
            check_allowed_keys(
                obj,
                "extensionAction.controllerAction",
                &["kind", "op", "id", "actionKey"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let action_key = req_nonempty_str(obj, "actionKey", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::ExtensionAction(
                ExtensionActionOp::ControllerAction { id, action_key },
            ))
        }
        "controllerJob" => {
            check_allowed_keys(
                obj,
                "extensionAction.controllerJob",
                &["kind", "op", "id", "cancel"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let cancel = req_bool(obj, "cancel")?;
            Ok(UiIntent::ExtensionAction(
                ExtensionActionOp::ControllerJob { id, cancel },
            ))
        }
        "graphPreset" => {
            check_allowed_keys(
                obj,
                "extensionAction.graphPreset",
                &["kind", "op", "id", "preset"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let preset = req_nonempty_str(obj, "preset", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::GraphPreset {
                id,
                preset,
            }))
        }
        "graphOp" => {
            check_allowed_keys(
                obj,
                "extensionAction.graphOp",
                &["kind", "op", "id", "graphOp", "value"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let raw_op = req_nonempty_str(obj, "graphOp", 16)?;
            let (graph_op, max_chars) = match raw_op.as_str() {
                "import" => (ExtensionGraphOpKind::Import, MAX_GRAPH_JSON_CHARS),
                "save" => (ExtensionGraphOpKind::Save, MAX_FOLDER_NAME_CHARS),
                "restore" => (ExtensionGraphOpKind::Restore, MAX_FOLDER_NAME_CHARS),
                "remove" => (ExtensionGraphOpKind::Remove, MAX_FOLDER_NAME_CHARS),
                other => {
                    return Err(format!("InvalidParams: invalid graphOp '{other}'").into());
                }
            };
            let value = req_nonempty_user_text(obj, "value", max_chars)?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::GraphOp {
                id,
                graph_op,
                value,
            }))
        }
        "panelHit" => {
            check_allowed_keys(
                obj,
                "extensionAction.panelHit",
                &["kind", "op", "id", "hitIndex", "mount", "revision"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let hit_index = req_usize(obj, "hitIndex", 64)?;
            let mount = req_nonempty_unicode_id(obj, "mount", 64)?;
            let revision = opt_u64(obj, "revision", MAX_JS_SAFE_INTEGER)?
                .ok_or_else(|| "InvalidParams: missing required 'revision'".to_owned())?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::PanelHit {
                id,
                hit_index,
                mount,
                revision,
            }))
        }
        "panelSlider" => {
            check_allowed_keys(
                obj,
                "extensionAction.panelSlider",
                &[
                    "kind",
                    "op",
                    "id",
                    "hitIndex",
                    "value",
                    "mount",
                    "paramIndex",
                    "revision",
                    "dragContinue",
                ],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let hit_index = req_usize(obj, "hitIndex", 64)?;
            let value = req_unit_f32(obj, "value")?;
            let mount = opt_nonempty_unicode_str(obj, "mount", 64)?;
            let param_index = opt_usize(obj, "paramIndex", 256)?;
            let revision = opt_u64(obj, "revision", MAX_JS_SAFE_INTEGER)?;
            let drag_continue = opt_bool(obj, "dragContinue")?.unwrap_or(false);
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::PanelSlider {
                id,
                hit_index,
                value,
                mount,
                param_index,
                revision,
                drag_continue,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported extensionAction op '{other}'").into()),
    }
}

fn parse_intent(val: &JsValue<'_>) -> Result<UiIntent, ParseError> {
    if val.is_null() || val.is_undefined() || val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: intent must be an object, got {:?}",
            val.type_of()
        )
        .into());
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: intent must be an object, got {:?}",
            val.type_of()
        )
        .into());
    };

    let kind_val: JsValue<'_> = obj.get("kind").map_err(|e| format!("JsError: {e}"))?;
    let Some(kind_js) = kind_val.as_string() else {
        return Err(format!(
            "TypeMismatch: intent.kind must be a string, got {:?}",
            kind_val.type_of()
        )
        .into());
    };
    let kind = kind_js.to_string().map_err(|e| format!("JsError: {e}"))?;

    match kind.as_str() {
        "go" | "replace" => {
            check_allowed_keys(obj, &kind, &["kind", "route", "params"])?;
            let route_val: JsValue<'_> = obj.get("route").map_err(|e| format!("JsError: {e}"))?;
            let Some(route_js) = route_val.as_string() else {
                return Err(format!(
                    "TypeMismatch: intent.route must be a string, got {:?}",
                    route_val.type_of()
                )
                .into());
            };
            let route_str = route_js.to_string().map_err(|e| format!("JsError: {e}"))?;
            let dest = crate::bindings::routes::route_name(&route_str)
                .map_err(|e| format!("InvalidRoute: {e}"))?;
            let params_val: JsValue<'_> = obj.get("params").map_err(|e| format!("JsError: {e}"))?;
            let params = parse_route_params(&params_val)?;
            let route = Route::new(dest, params);
            if kind == "go" {
                Ok(UiIntent::Action(Action::Go(route)))
            } else {
                Ok(UiIntent::Action(Action::Replace(route)))
            }
        }
        "back" => {
            check_allowed_keys(obj, "back", &["kind"])?;
            Ok(UiIntent::Action(Action::Back))
        }
        "refresh" => {
            check_allowed_keys(obj, "refresh", &["kind"])?;
            Ok(UiIntent::Action(Action::Refresh))
        }
        "retry" => {
            check_allowed_keys(obj, "retry", &["kind", "phase"])?;
            let phase_val: JsValue<'_> = obj.get("phase").map_err(|e| format!("JsError: {e}"))?;
            let phase = if phase_val.is_undefined() || phase_val.is_null() {
                None
            } else {
                let raw = req_str_val(&phase_val, "phase", 16)?;
                match raw.as_str() {
                    "initial" => Some(LoadFailurePhase::Initial),
                    "refresh" => Some(LoadFailurePhase::Refresh),
                    "append" => Some(LoadFailurePhase::Append),
                    other => {
                        return Err(
                            format!("InvalidParams: unsupported retry phase '{other}'").into()
                        );
                    }
                }
            };
            Ok(UiIntent::Retry { phase })
        }
        "run" => {
            check_allowed_keys(obj, "run", &["kind", "command"])?;
            let cmd_val: JsValue<'_> = obj.get("command").map_err(|e| format!("JsError: {e}"))?;
            let Some(cmd_js) = cmd_val.as_string() else {
                return Err(format!(
                    "TypeMismatch: intent.command must be a string, got {:?}",
                    cmd_val.type_of()
                )
                .into());
            };
            let cmd_str = cmd_js.to_string().map_err(|e| format!("JsError: {e}"))?;
            let Some(whitelisted) = allowed_command(&cmd_str) else {
                return Err(
                    format!("InvalidCommand: command '{cmd_str}' is not whitelisted").into(),
                );
            };
            Ok(UiIntent::Action(Action::Run(whitelisted, JsonValue::Null)))
        }
        "menuSelect" => {
            check_allowed_keys(obj, "menuSelect", &["kind", "index"])?;
            let idx_val: JsValue<'_> = obj.get("index").map_err(|e| format!("JsError: {e}"))?;
            let index = parse_nonneg_u64(&idx_val, "index", 65535)?;
            Ok(UiIntent::Action(Action::Run(
                "ui.menu.select",
                JsonValue::Number(Number::from(index)),
            )))
        }
        "settingsUpdate" => {
            check_allowed_keys(obj, "settingsUpdate", &["kind", "key", "value"])?;
            let key = req_nonempty_str(obj, "key", 48)?;
            let val: JsValue<'_> = obj.get("value").map_err(|e| format!("JsError: {e}"))?;
            let (canonical, json_val) = validate_setting_update(&key, &val)?;
            Ok(UiIntent::Action(Action::Run(
                "settings.update",
                json!({ canonical: json_val }),
            )))
        }
        "settingsAction" => parse_settings_action(obj),
        "loginAction" => parse_login_action(obj).map_err(ParseError::from),
        "messageAction" => parse_message_action(obj).map_err(ParseError::from),
        "downloadAction" => parse_download_action(obj).map_err(ParseError::from),
        "extensionAction" => parse_extension_action(obj),
        "feedAction" => parse_feed_action(obj),
        "searchAction" => parse_search_action(obj),
        "favoritesAction" => parse_favorites_action(obj),
        "historyAction" => parse_history_action(obj),
        "watchLaterAction" => parse_watch_later_action(obj).map_err(ParseError::from),
        "followingAction" => parse_following_action(obj),
        "spaceAction" => parse_space_action(obj),
        "collectionAction" => parse_collection_action(obj),
        "groupsAction" => parse_groups_action(obj),
        "discussionAction" => parse_discussion_action(obj),
        "dynamicAction" => parse_dynamic_action(obj),
        "imageViewerAction" => parse_image_viewer_action(obj).map_err(ParseError::from),
        "watchAction" => parse_watch_action(obj),
        "playerAction" => parse_player_action(obj).map_err(ParseError::from),
        "drawerAction" => parse_drawer_action(obj),
        "liveAction" => parse_live_action(obj),
        "paletteAction" => parse_palette_action(obj),
        "retryMutation" => {
            check_allowed_keys(obj, "retryMutation", &["kind", "seq", "cancel"])?;
            let val: JsValue<'_> = obj.get("seq").map_err(|e| format!("JsError: {e}"))?;
            let seq = parse_nonneg_u64(&val, "seq", MAX_JS_SAFE_INTEGER)?;
            let cancel = opt_bool(obj, "cancel")?.unwrap_or(false);
            Ok(UiIntent::RetryMutation { seq, cancel })
        }
        "submitHostInput" => {
            check_allowed_keys(obj, "submitHostInput", &["kind", "seq", "value", "cancel"])?;
            let val: JsValue<'_> = obj.get("seq").map_err(|e| format!("JsError: {e}"))?;
            let seq = parse_nonneg_u64(&val, "seq", MAX_JS_SAFE_INTEGER)?;
            let cancel = opt_bool(obj, "cancel")?.unwrap_or(false);
            let value = if cancel {
                None
            } else {
                let raw: JsValue<'_> = obj.get("value").map_err(|e| format!("JsError: {e}"))?;
                Some(req_user_text_val(&raw, "value", MAX_QUERY_TEXT_CHARS)?)
            };
            Ok(UiIntent::SubmitHostInput { seq, value, cancel })
        }
        "actionBannerTrigger" => {
            check_allowed_keys(obj, "actionBannerTrigger", &["kind", "ticket"])?;
            let val: JsValue<'_> = obj.get("ticket").map_err(|e| format!("JsError: {e}"))?;
            let ticket = parse_nonneg_u64(&val, "ticket", MAX_JS_SAFE_INTEGER)?;
            Ok(UiIntent::ActionBannerTrigger { ticket })
        }
        "actionBannerDismiss" => {
            check_allowed_keys(obj, "actionBannerDismiss", &["kind"])?;
            Ok(UiIntent::ActionBannerDismiss)
        }
        _ => Err(format!("InvalidIntent: unsupported intent kind '{kind}'").into()),
    }
}

fn parse_library_top_tab(obj: &Object<'_>) -> Result<&'static str, String> {
    let raw = req_nonempty_str(obj, "tab", 16)?;
    match raw.as_str() {
        "local" => Ok("local"),
        "cloud" => Ok("cloud"),
        "later" => Ok("later"),
        "pgc" => Ok("pgc"),
        other => Err(format!("InvalidParams: invalid library tab '{other}'")),
    }
}

fn parse_folder_scope(obj: &Object<'_>) -> Result<&'static str, String> {
    let raw = req_nonempty_str(obj, "scope", 16)?;
    match raw.as_str() {
        "local" => Ok("local"),
        "cloud" => Ok("cloud"),
        other => Err(format!("InvalidParams: invalid folder scope '{other}'")),
    }
}

fn parse_decimal_mid(obj: &Object<'_>) -> Result<String, String> {
    let mid = req_nonempty_str(obj, "mid", 32)?;
    let trimmed = mid.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err("InvalidParams: mid must be decimal digits".into());
    }
    Ok(trimmed.to_owned())
}

fn parse_decimal_u64_field(obj: &Object<'_>, field: &str) -> Result<u64, String> {
    let raw = req_nonempty_str(obj, field, 32)?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("InvalidParams: '{field}' must be decimal digits"));
    }
    trimmed
        .parse::<u64>()
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| format!("InvalidParams: invalid '{field}'"))
}

fn parse_favorites_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "switchTopTab" => {
            check_allowed_keys(obj, "favoritesAction.switchTopTab", &["kind", "op", "tab"])?;
            let tab = parse_library_top_tab(obj)?;
            Ok(UiIntent::FavoritesAction(FavoritesActionOp::SwitchTopTab {
                tab,
            }))
        }
        "selectFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.selectFolder",
                &["kind", "op", "scope", "folderId", "replace"],
            )?;
            let scope = parse_folder_scope(obj)?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            let replace = opt_bool(obj, "replace")?.unwrap_or(false);
            Ok(UiIntent::FavoritesAction(FavoritesActionOp::SelectFolder {
                scope,
                folder_id,
                replace,
            }))
        }
        "setCloudOrder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.setCloudOrder",
                &["kind", "op", "order"],
            )?;
            let raw = req_nonempty_str(obj, "order", 16)?;
            let order = match raw.as_str() {
                "mtime" => "mtime",
                "view" => "view",
                "pubtime" => "pubtime",
                other => {
                    return Err(format!("InvalidParams: invalid cloud order '{other}'").into());
                }
            };
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::SetCloudOrder { order },
            ))
        }
        "setCloudKeyword" => {
            check_allowed_keys(
                obj,
                "favoritesAction.setCloudKeyword",
                &["kind", "op", "keyword"],
            )?;
            let val: JsValue<'_> = obj.get("keyword").map_err(|e| format!("JsError: {e}"))?;
            let keyword = req_user_text_val(&val, "keyword", MAX_QUERY_TEXT_CHARS)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::SetCloudKeyword { keyword },
            ))
        }
        "createLocalFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.createLocalFolder",
                &["kind", "op", "parentId", "name"],
            )?;
            let parent_id = opt_nonempty_unicode_str(obj, "parentId", MAX_SHORT_ID_LEN)?;
            let name = req_nonempty_user_text(obj, "name", MAX_FOLDER_NAME_CHARS)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::CreateLocalFolder { parent_id, name },
            ))
        }
        "renameLocalFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.renameLocalFolder",
                &["kind", "op", "folderId", "name"],
            )?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            let name = req_nonempty_user_text(obj, "name", MAX_FOLDER_NAME_CHARS)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::RenameLocalFolder { folder_id, name },
            ))
        }
        "deleteLocalFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.deleteLocalFolder",
                &["kind", "op", "folderId"],
            )?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::DeleteLocalFolder { folder_id },
            ))
        }
        "createCloudFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.createCloudFolder",
                &["kind", "op", "title", "isPrivate"],
            )?;
            let title = req_nonempty_user_text(obj, "title", MAX_FOLDER_NAME_CHARS)?;
            let is_private = req_bool(obj, "isPrivate")?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::CreateCloudFolder { title, is_private },
            ))
        }
        "editCloudFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.editCloudFolder",
                &["kind", "op", "folderId", "title", "intro", "isPrivate"],
            )?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            let title = opt_user_text(obj, "title", MAX_FOLDER_NAME_CHARS)?;
            let intro = opt_user_text(obj, "intro", MAX_FOLDER_INTRO_CHARS)?;
            let is_private = opt_bool(obj, "isPrivate")?;
            if title.is_none() && intro.is_none() && is_private.is_none() {
                return Err("InvalidParams: editCloudFolder requires at least one field"
                    .to_string()
                    .into());
            }
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::EditCloudFolder {
                    folder_id,
                    title,
                    intro,
                    is_private,
                },
            ))
        }
        "deleteCloudFolder" | "unsubscribeCloudFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.cloudFolderId",
                &["kind", "op", "folderId"],
            )?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            let action = if op == "deleteCloudFolder" {
                FavoritesActionOp::DeleteCloudFolder { folder_id }
            } else {
                FavoritesActionOp::UnsubscribeCloudFolder { folder_id }
            };
            Ok(UiIntent::FavoritesAction(action))
        }
        "importCloudFolder" => {
            check_allowed_keys(
                obj,
                "favoritesAction.importCloudFolder",
                &["kind", "op", "folderId", "targetFolderId", "name"],
            )?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            let target_folder_id =
                opt_nonempty_unicode_str(obj, "targetFolderId", MAX_SHORT_ID_LEN)?;
            let name = opt_user_text(obj, "name", MAX_FOLDER_NAME_CHARS)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::ImportCloudFolder {
                    folder_id,
                    target_folder_id,
                    name,
                },
            ))
        }
        "exportFolderM3u8" => {
            check_allowed_keys(
                obj,
                "favoritesAction.exportFolderM3u8",
                &["kind", "op", "scope", "folderId"],
            )?;
            let scope = parse_folder_scope(obj)?;
            let folder_id = req_nonempty_str(obj, "folderId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::ExportFolderM3u8 { scope, folder_id },
            ))
        }
        "organizeTransfer" => {
            check_allowed_keys(
                obj,
                "favoritesAction.organizeTransfer",
                &["kind", "op", "targetFolderId", "mode"],
            )?;
            let target_folder_id = req_nonempty_str(obj, "targetFolderId", MAX_SHORT_ID_LEN)?;
            let raw_mode = req_nonempty_str(obj, "mode", 16)?;
            let mode = match raw_mode.as_str() {
                "move" => "move",
                "copy" => "copy",
                other => {
                    return Err(format!("InvalidParams: invalid organize mode '{other}'").into());
                }
            };
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::OrganizeTransfer {
                    target_folder_id,
                    mode,
                },
            ))
        }
        "playAll" | "enqueueAll" => {
            check_allowed_keys(obj, "favoritesAction.queue", &["kind", "op", "ids"])?;
            let ids = parse_opt_id_list(obj, "ids", MAX_QUEUE_IDS)?;
            let action = if op == "playAll" {
                FavoritesActionOp::PlayAll { ids }
            } else {
                FavoritesActionOp::EnqueueAll { ids }
            };
            Ok(UiIntent::FavoritesAction(action))
        }
        "pickerSubmit" | "pickerCancel" | "pickerRetry" | "loadMore" | "refresh" | "back"
        | "goLogin" | "goSearch" => {
            check_allowed_keys(obj, "favoritesAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "pickerSubmit" => FavoritesActionOp::PickerSubmit,
                "pickerCancel" => FavoritesActionOp::PickerCancel,
                "pickerRetry" => FavoritesActionOp::PickerRetry,
                "loadMore" => FavoritesActionOp::LoadMore,
                "refresh" => FavoritesActionOp::Refresh,
                "back" => FavoritesActionOp::Back,
                "goLogin" => FavoritesActionOp::GoLogin,
                "goSearch" => FavoritesActionOp::GoSearch,
                _ => unreachable!(),
            };
            Ok(UiIntent::FavoritesAction(action))
        }
        "openVideo" | "removeVideo" | "pickerToggle" | "queueNext" | "enqueue"
        | "addWatchLater" | "blockAuthor" => {
            check_allowed_keys(obj, "favoritesAction.id", &["kind", "op", "id"])?;
            let id = req_nonempty_unicode_id(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "openVideo" => FavoritesActionOp::OpenVideo { id },
                "removeVideo" => FavoritesActionOp::RemoveVideo { id },
                "pickerToggle" => FavoritesActionOp::PickerToggle { id },
                "queueNext" => FavoritesActionOp::QueueNext { id },
                "enqueue" => FavoritesActionOp::Enqueue { id },
                "addWatchLater" => FavoritesActionOp::AddWatchLater { id },
                "blockAuthor" => FavoritesActionOp::BlockAuthor { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::FavoritesAction(action))
        }
        "organizeVideo" => {
            check_allowed_keys(
                obj,
                "favoritesAction.organizeVideo",
                &["kind", "op", "id", "mode"],
            )?;
            let id = req_nonempty_unicode_id(obj, "id", MAX_SHORT_ID_LEN)?;
            let raw_mode = req_nonempty_str(obj, "mode", 16)?;
            let mode = match raw_mode.as_str() {
                "move" => "move",
                "copy" => "copy",
                other => {
                    return Err(format!("InvalidParams: invalid organize mode '{other}'").into());
                }
            };
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::OrganizeVideo { id, mode },
            ))
        }
        "openVideoAuthor" => {
            check_allowed_keys(
                obj,
                "favoritesAction.openVideoAuthor",
                &["kind", "op", "mid"],
            )?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::OpenVideoAuthor { mid },
            ))
        }
        "openSeason" | "openEpisode" => {
            check_allowed_keys(obj, "favoritesAction.index", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            let action = if op == "openSeason" {
                FavoritesActionOp::OpenSeason { index }
            } else {
                FavoritesActionOp::OpenEpisode { index }
            };
            Ok(UiIntent::FavoritesAction(action))
        }
        "setPgcFollowStatus" => {
            check_allowed_keys(
                obj,
                "favoritesAction.setPgcFollowStatus",
                &["kind", "op", "seasonId", "status"],
            )?;
            let season_id = parse_decimal_u64_field(obj, "seasonId")?;
            let st_val: JsValue<'_> = obj.get("status").map_err(|e| format!("JsError: {e}"))?;
            let status = parse_nonneg_u64(&st_val, "status", 3)? as u8;
            if !(1..=3).contains(&status) {
                return Err(format!("InvalidParams: invalid pgc follow status '{status}'").into());
            }
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::SetPgcFollowStatus { season_id, status },
            ))
        }
        "unfollowSeason" => {
            check_allowed_keys(
                obj,
                "favoritesAction.unfollowSeason",
                &["kind", "op", "seasonId"],
            )?;
            let season_id = parse_decimal_u64_field(obj, "seasonId")?;
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::UnfollowSeason { season_id },
            ))
        }
        "selectPgcTarget" => {
            check_allowed_keys(
                obj,
                "favoritesAction.selectPgcTarget",
                &[
                    "kind",
                    "op",
                    "tab",
                    "followType",
                    "followStatus",
                    "timelineType",
                    "date",
                ],
            )?;
            let raw_tab = req_nonempty_str(obj, "tab", 16)?;
            let tab = match raw_tab.as_str() {
                "pgc" => "pgc",
                "timeline" => "timeline",
                other => {
                    return Err(format!("InvalidParams: invalid pgc target tab '{other}'").into());
                }
            };
            let opt_u8 = |field: &str, max: u64| -> Result<Option<u8>, String> {
                let v: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
                if v.is_undefined() || v.is_null() {
                    return Ok(None);
                }
                Ok(Some(parse_nonneg_u64(&v, field, max)? as u8))
            };
            let follow_type = opt_u8("followType", 4)?;
            let follow_status = opt_u8("followStatus", 4)?;
            let timeline_type = opt_u8("timelineType", 8)?;
            let date_val: JsValue<'_> = obj.get("date").map_err(|e| format!("JsError: {e}"))?;
            let date = if date_val.is_undefined() || date_val.is_null() {
                None
            } else {
                Some(req_str_val(&date_val, "date", 32)?)
            };
            Ok(UiIntent::FavoritesAction(
                FavoritesActionOp::SelectPgcTarget {
                    tab,
                    follow_type,
                    follow_status,
                    timeline_type,
                    date,
                },
            ))
        }
        other => Err(format!("InvalidIntent: unsupported favoritesAction op '{other}'").into()),
    }
}

fn parse_history_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "switchTab" => {
            check_allowed_keys(obj, "historyAction.switchTab", &["kind", "op", "tab"])?;
            let raw = req_nonempty_str(obj, "tab", 16)?;
            let tab = match raw.as_str() {
                "local" => "local",
                "cloud" => "cloud",
                other => {
                    return Err(format!("InvalidParams: invalid history tab '{other}'").into());
                }
            };
            Ok(UiIntent::HistoryAction(HistoryActionOp::SwitchTab { tab }))
        }
        "selectBusiness" => {
            check_allowed_keys(
                obj,
                "historyAction.selectBusiness",
                &["kind", "op", "business"],
            )?;
            let raw = req_nonempty_str(obj, "business", 16)?;
            let business = match raw.as_str() {
                "all" => "all",
                "archive" => "archive",
                "pgc" => "pgc",
                "live" => "live",
                other => {
                    return Err(format!("InvalidParams: invalid history business '{other}'").into());
                }
            };
            Ok(UiIntent::HistoryAction(HistoryActionOp::SelectBusiness {
                business,
            }))
        }
        "setQuery" => {
            check_allowed_keys(obj, "historyAction.setQuery", &["kind", "op", "query"])?;
            let val: JsValue<'_> = obj.get("query").map_err(|e| format!("JsError: {e}"))?;
            let query = req_user_text_val(&val, "query", MAX_QUERY_TEXT_CHARS)?;
            Ok(UiIntent::HistoryAction(HistoryActionOp::SetQuery { query }))
        }
        "setCloudPaused" => {
            check_allowed_keys(
                obj,
                "historyAction.setCloudPaused",
                &["kind", "op", "paused"],
            )?;
            let paused = req_bool(obj, "paused")?;
            Ok(UiIntent::HistoryAction(HistoryActionOp::SetCloudPaused {
                paused,
            }))
        }
        "clearSearch" | "clearLocalHistory" | "clearCloudHistory" | "resumeCloudHistory"
        | "retryCloudShadow" | "loadMore" | "goLogin" => {
            check_allowed_keys(obj, "historyAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "clearSearch" => HistoryActionOp::ClearSearch,
                "clearLocalHistory" => HistoryActionOp::ClearLocalHistory,
                "clearCloudHistory" => HistoryActionOp::ClearCloudHistory,
                "resumeCloudHistory" => HistoryActionOp::ResumeCloudHistory,
                "retryCloudShadow" => HistoryActionOp::RetryCloudShadow,
                "loadMore" => HistoryActionOp::LoadMore,
                "goLogin" => HistoryActionOp::GoLogin,
                _ => unreachable!(),
            };
            Ok(UiIntent::HistoryAction(action))
        }
        "openItem" | "removeItem" | "queueNext" | "enqueue" | "addWatchLater" | "blockAuthor" => {
            check_allowed_keys(obj, "historyAction.id", &["kind", "op", "id"])?;
            let id = req_nonempty_unicode_id(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "openItem" => HistoryActionOp::OpenItem { id },
                "removeItem" => HistoryActionOp::RemoveItem { id },
                "queueNext" => HistoryActionOp::QueueNext { id },
                "enqueue" => HistoryActionOp::Enqueue { id },
                "addWatchLater" => HistoryActionOp::AddWatchLater { id },
                "blockAuthor" => HistoryActionOp::BlockAuthor { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::HistoryAction(action))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "historyAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::HistoryAction(HistoryActionOp::OpenAuthor { mid }))
        }
        other => Err(format!("InvalidIntent: unsupported historyAction op '{other}'").into()),
    }
}

fn parse_watch_later_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "switchTopTab" => {
            check_allowed_keys(obj, "watchLaterAction.switchTopTab", &["kind", "op", "tab"])?;
            let tab = parse_library_top_tab(obj)?;
            Ok(UiIntent::WatchLaterAction(
                WatchLaterActionOp::SwitchTopTab { tab },
            ))
        }
        "setFilter" => {
            check_allowed_keys(
                obj,
                "watchLaterAction.setFilter",
                &["kind", "op", "pending"],
            )?;
            let pending = req_bool(obj, "pending")?;
            Ok(UiIntent::WatchLaterAction(WatchLaterActionOp::SetFilter {
                pending,
            }))
        }
        "playAll" | "enqueueAll" | "clearViewed" | "clearAll" | "goLogin" => {
            check_allowed_keys(obj, "watchLaterAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "playAll" => WatchLaterActionOp::PlayAll,
                "enqueueAll" => WatchLaterActionOp::EnqueueAll,
                "clearViewed" => WatchLaterActionOp::ClearViewed,
                "clearAll" => WatchLaterActionOp::ClearAll,
                "goLogin" => WatchLaterActionOp::GoLogin,
                _ => unreachable!(),
            };
            Ok(UiIntent::WatchLaterAction(action))
        }
        "openItem" | "removeItem" | "queueNext" | "enqueue" | "blockAuthor" => {
            check_allowed_keys(obj, "watchLaterAction.id", &["kind", "op", "id"])?;
            let id = req_nonempty_unicode_id(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "openItem" => WatchLaterActionOp::OpenItem { id },
                "removeItem" => WatchLaterActionOp::RemoveItem { id },
                "queueNext" => WatchLaterActionOp::QueueNext { id },
                "enqueue" => WatchLaterActionOp::Enqueue { id },
                "blockAuthor" => WatchLaterActionOp::BlockAuthor { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::WatchLaterAction(action))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "watchLaterAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::WatchLaterAction(WatchLaterActionOp::OpenAuthor {
                mid,
            }))
        }
        other => Err(format!(
            "InvalidIntent: unsupported watchLaterAction op '{other}'"
        )),
    }
}

fn parse_signed_tag_id_val(val: &JsValue<'_>, field: &str) -> Result<i64, String> {
    if let Some(i) = val.as_int() {
        return Ok(i64::from(i));
    }
    if let Some(f) = val.as_float() {
        if !f.is_finite()
            || f.fract() != 0.0
            || f < -(MAX_JS_SAFE_INTEGER as f64)
            || f > (MAX_JS_SAFE_INTEGER as f64)
        {
            return Err(format!("InvalidParams: '{field}' must be a valid integer"));
        }
        return Ok(f as i64);
    }
    if let Some(s) = val.as_string() {
        let raw = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 24 {
            return Err(format!("InvalidParams: invalid '{field}'"));
        }
        return trimmed
            .parse::<i64>()
            .map_err(|_| format!("InvalidParams: '{field}' must be an integer string"));
    }
    Err(format!(
        "TypeMismatch: '{field}' must be an integer or string"
    ))
}

fn parse_signed_tag_id(obj: &Object<'_>, field: &str) -> Result<i64, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    parse_signed_tag_id_val(&val, field)
}

fn parse_opt_decimal_u64_field(obj: &Object<'_>, field: &str) -> Result<Option<u64>, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let raw = req_str_val(&val, field, 32)?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("InvalidParams: '{field}' must be decimal digits"));
    }
    trimmed
        .parse::<u64>()
        .ok()
        .filter(|&n| n > 0)
        .map(Some)
        .ok_or_else(|| format!("InvalidParams: invalid '{field}'"))
}

fn parse_dynamic_card_op(
    obj: &Object<'_>,
    scope_name: &str,
    op: &str,
) -> Option<Result<DynamicCardOp, ParseError>> {
    let res = match op {
        "openDynamic" | "openDynamicComments" | "copyDynamicLink" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "dynamicId"])?;
            let dynamic_id = req_nonempty_str(obj, "dynamicId", MAX_SHORT_ID_LEN)?;
            Ok(match op {
                "openDynamic" => DynamicCardOp::OpenDynamic { dynamic_id },
                "openDynamicComments" => DynamicCardOp::OpenDynamicComments { dynamic_id },
                "copyDynamicLink" => DynamicCardOp::CopyDynamicLink { dynamic_id },
                _ => unreachable!(),
            })
        })(),
        "openDynamicVideo" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "dynamicId", "orig"])?;
            let dynamic_id = req_nonempty_str(obj, "dynamicId", MAX_SHORT_ID_LEN)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(DynamicCardOp::OpenDynamicVideo { dynamic_id, orig })
        })(),
        "openDynamicImage" => (|| {
            check_allowed_keys(
                obj,
                scope_name,
                &["kind", "op", "dynamicId", "index", "orig"],
            )?;
            let dynamic_id = req_nonempty_str(obj, "dynamicId", MAX_SHORT_ID_LEN)?;
            let index = req_usize(obj, "index", 256)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(DynamicCardOp::OpenDynamicImage {
                dynamic_id,
                index,
                orig,
            })
        })(),
        "openDynamicRichLink" => (|| {
            check_allowed_keys(
                obj,
                scope_name,
                &["kind", "op", "dynamicId", "urlIndex", "orig"],
            )?;
            let dynamic_id = req_nonempty_str(obj, "dynamicId", MAX_SHORT_ID_LEN)?;
            let url_index = req_usize(obj, "urlIndex", 256)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(DynamicCardOp::OpenDynamicRichLink {
                dynamic_id,
                url_index,
                orig,
            })
        })(),
        "openDynamicAttachment" => (|| {
            check_allowed_keys(
                obj,
                scope_name,
                &["kind", "op", "dynamicId", "attachmentIndex", "orig"],
            )?;
            let dynamic_id = req_nonempty_str(obj, "dynamicId", MAX_SHORT_ID_LEN)?;
            let attachment_index = req_usize(obj, "attachmentIndex", 32)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(DynamicCardOp::OpenDynamicAttachment {
                dynamic_id,
                attachment_index,
                orig,
            })
        })(),
        "toggleDynamicLike" => (|| {
            check_allowed_keys(obj, scope_name, &["kind", "op", "dynamicId", "liked"])?;
            let dynamic_id = req_nonempty_str(obj, "dynamicId", MAX_SHORT_ID_LEN)?;
            let liked = req_bool(obj, "liked")?;
            Ok(DynamicCardOp::ToggleDynamicLike { dynamic_id, liked })
        })(),
        _ => return None,
    };
    Some(res)
}

fn parse_following_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    if let Some(card_op) = parse_card_menu_op(obj, "followingAction.cardMenu", op.as_str()) {
        return card_op.map(|c| UiIntent::FollowingAction(FollowingActionOp::CardMenu(c)));
    }
    if let Some(dyn_op) = parse_dynamic_card_op(obj, "followingAction.dynamicCard", op.as_str()) {
        return dyn_op.map(|d| UiIntent::FollowingAction(FollowingActionOp::DynamicCard(d)));
    }
    match op.as_str() {
        "selectCreator" => {
            check_allowed_keys(
                obj,
                "followingAction.selectCreator",
                &["kind", "op", "hostMid"],
            )?;
            let val: JsValue<'_> = obj.get("hostMid").map_err(|e| format!("JsError: {e}"))?;
            let raw = req_str_val(&val, "hostMid", 32)?;
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return Err("InvalidParams: hostMid must be empty or decimal digits"
                    .to_string()
                    .into());
            }
            Ok(UiIntent::FollowingAction(
                FollowingActionOp::SelectCreator {
                    host_mid: trimmed.to_owned(),
                },
            ))
        }
        "selectFeedType" => {
            check_allowed_keys(
                obj,
                "followingAction.selectFeedType",
                &["kind", "op", "feedType"],
            )?;
            let raw = req_nonempty_str(obj, "feedType", 16)?;
            let feed_type = match raw.as_str() {
                "video" => "video",
                "all" => "all",
                "draw" => "draw",
                other => {
                    return Err(format!("InvalidParams: invalid feedType '{other}'").into());
                }
            };
            Ok(UiIntent::FollowingAction(
                FollowingActionOp::SelectFeedType { feed_type },
            ))
        }
        "openVideo" => {
            check_allowed_keys(obj, "followingAction.openVideo", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::FollowingAction(FollowingActionOp::OpenVideo {
                index,
            }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "followingAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::FollowingAction(FollowingActionOp::OpenAuthor {
                mid,
            }))
        }
        "openRelations" | "loadMore" | "refresh" | "goLogin" => {
            check_allowed_keys(obj, "followingAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "openRelations" => FollowingActionOp::OpenRelations,
                "loadMore" => FollowingActionOp::LoadMore,
                "refresh" => FollowingActionOp::Refresh,
                "goLogin" => FollowingActionOp::GoLogin,
                _ => unreachable!(),
            };
            Ok(UiIntent::FollowingAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported followingAction op '{other}'").into()),
    }
}

fn parse_space_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    if let Some(card_op) = parse_card_menu_op(obj, "spaceAction.cardMenu", op.as_str()) {
        return card_op.map(|c| UiIntent::SpaceAction(SpaceActionOp::CardMenu(c)));
    }
    if let Some(dyn_op) = parse_dynamic_card_op(obj, "spaceAction.dynamicCard", op.as_str()) {
        return dyn_op.map(|d| UiIntent::SpaceAction(SpaceActionOp::DynamicCard(d)));
    }
    match op.as_str() {
        "selectTab" => {
            check_allowed_keys(obj, "spaceAction.selectTab", &["kind", "op", "tab"])?;
            let raw = req_nonempty_str(obj, "tab", 24)?;
            let tab = match raw.as_str() {
                "videos" => "videos",
                "collections" => "collections",
                "favorites" => "favorites",
                "dynamics" => "dynamics",
                "coins" => "coins",
                "likes" => "likes",
                "followings" => "followings",
                "followers" => "followers",
                other => return Err(format!("InvalidParams: invalid space tab '{other}'").into()),
            };
            Ok(UiIntent::SpaceAction(SpaceActionOp::SelectTab { tab }))
        }
        "setOrder" => {
            check_allowed_keys(obj, "spaceAction.setOrder", &["kind", "op", "order"])?;
            let raw = req_nonempty_str(obj, "order", 16)?;
            let order = match raw.as_str() {
                "pubdate" => "pubdate",
                "click" => "click",
                "stow" => "stow",
                other => {
                    return Err(format!("InvalidParams: invalid space order '{other}'").into());
                }
            };
            Ok(UiIntent::SpaceAction(SpaceActionOp::SetOrder { order }))
        }
        "setKeyword" => {
            check_allowed_keys(obj, "spaceAction.setKeyword", &["kind", "op", "keyword"])?;
            let val: JsValue<'_> = obj.get("keyword").map_err(|e| format!("JsError: {e}"))?;
            let keyword = req_user_text_val(&val, "keyword", MAX_QUERY_TEXT_CHARS)?;
            Ok(UiIntent::SpaceAction(SpaceActionOp::SetKeyword { keyword }))
        }
        "toggleFollow" => {
            check_allowed_keys(
                obj,
                "spaceAction.toggleFollow",
                &["kind", "op", "mid", "follow"],
            )?;
            let mid = parse_decimal_mid(obj)?;
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::SpaceAction(SpaceActionOp::ToggleFollow {
                mid,
                follow,
            }))
        }
        "toggleBlock" => {
            check_allowed_keys(
                obj,
                "spaceAction.toggleBlock",
                &["kind", "op", "mid", "block"],
            )?;
            let mid = parse_decimal_mid(obj)?;
            let block = req_bool(obj, "block")?;
            Ok(UiIntent::SpaceAction(SpaceActionOp::ToggleBlock {
                mid,
                block,
            }))
        }
        "openGroups" | "openAuthor" => {
            check_allowed_keys(obj, "spaceAction.mid", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            let action = if op == "openGroups" {
                SpaceActionOp::OpenGroups { mid }
            } else {
                SpaceActionOp::OpenAuthor { mid }
            };
            Ok(UiIntent::SpaceAction(action))
        }
        "openRelations" => {
            check_allowed_keys(
                obj,
                "spaceAction.openRelations",
                &["kind", "op", "tab", "standalone"],
            )?;
            let raw = req_nonempty_str(obj, "tab", 24)?;
            let tab = match raw.as_str() {
                "followings" => "followings",
                "followers" => "followers",
                other => {
                    return Err(format!("InvalidParams: invalid relations tab '{other}'").into());
                }
            };
            let standalone = opt_bool(obj, "standalone")?.unwrap_or(false);
            Ok(UiIntent::SpaceAction(SpaceActionOp::OpenRelations {
                tab,
                standalone,
            }))
        }
        "openVideo" | "openFolder" => {
            check_allowed_keys(obj, "spaceAction.index", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            let action = if op == "openVideo" {
                SpaceActionOp::OpenVideo { index }
            } else {
                SpaceActionOp::OpenFolder { index }
            };
            Ok(UiIntent::SpaceAction(action))
        }
        "loadMore" | "refresh" | "retryProfile" | "retryFeed" | "goLogin" | "back" => {
            check_allowed_keys(obj, "spaceAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "loadMore" => SpaceActionOp::LoadMore,
                "refresh" => SpaceActionOp::Refresh,
                "retryProfile" => SpaceActionOp::RetryProfile,
                "retryFeed" => SpaceActionOp::RetryFeed,
                "goLogin" => SpaceActionOp::GoLogin,
                "back" => SpaceActionOp::Back,
                _ => unreachable!(),
            };
            Ok(UiIntent::SpaceAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported spaceAction op '{other}'").into()),
    }
}

fn parse_collection_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    if let Some(card_op) = parse_card_menu_op(obj, "collectionAction.cardMenu", op.as_str()) {
        return card_op.map(|c| UiIntent::CollectionAction(CollectionActionOp::CardMenu(c)));
    }
    match op.as_str() {
        "openVideo" => {
            check_allowed_keys(obj, "collectionAction.openVideo", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::CollectionAction(CollectionActionOp::OpenVideo {
                index,
            }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "collectionAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::CollectionAction(CollectionActionOp::OpenAuthor {
                mid,
            }))
        }
        "playAll" | "enqueueAll" | "loadMore" | "refresh" => {
            check_allowed_keys(obj, "collectionAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "playAll" => CollectionActionOp::PlayAll,
                "enqueueAll" => CollectionActionOp::EnqueueAll,
                "loadMore" => CollectionActionOp::LoadMore,
                "refresh" => CollectionActionOp::Refresh,
                _ => unreachable!(),
            };
            Ok(UiIntent::CollectionAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported collectionAction op '{other}'").into()),
    }
}

fn parse_groups_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "openGroup" => {
            check_allowed_keys(obj, "groupsAction.openGroup", &["kind", "op", "tagId"])?;
            let tag_id = parse_signed_tag_id(obj, "tagId")?;
            Ok(UiIntent::GroupsAction(GroupsActionOp::OpenGroup { tag_id }))
        }
        "openUser" | "openAssign" => {
            check_allowed_keys(obj, "groupsAction.mid", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            let action = if op == "openUser" {
                GroupsActionOp::OpenUser { mid }
            } else {
                GroupsActionOp::OpenAssign { mid }
            };
            Ok(UiIntent::GroupsAction(action))
        }
        "createGroup" => {
            check_allowed_keys(obj, "groupsAction.createGroup", &["kind", "op", "name"])?;
            let name = req_nonempty_user_text(obj, "name", MAX_TAG_NAME_CHARS)?;
            Ok(UiIntent::GroupsAction(GroupsActionOp::CreateGroup { name }))
        }
        "renameGroup" => {
            check_allowed_keys(
                obj,
                "groupsAction.renameGroup",
                &["kind", "op", "tagId", "name"],
            )?;
            let tag_id = parse_signed_tag_id(obj, "tagId")?;
            if tag_id <= 0 {
                return Err("InvalidParams: renameGroup requires tagId > 0"
                    .to_string()
                    .into());
            }
            let name = req_nonempty_user_text(obj, "name", MAX_TAG_NAME_CHARS)?;
            Ok(UiIntent::GroupsAction(GroupsActionOp::RenameGroup {
                tag_id,
                name,
            }))
        }
        "deleteGroup" => {
            check_allowed_keys(obj, "groupsAction.deleteGroup", &["kind", "op", "tagId"])?;
            let tag_id = parse_signed_tag_id(obj, "tagId")?;
            if tag_id <= 0 {
                return Err("InvalidParams: deleteGroup requires tagId > 0"
                    .to_string()
                    .into());
            }
            Ok(UiIntent::GroupsAction(GroupsActionOp::DeleteGroup {
                tag_id,
            }))
        }
        "setUserTags" => {
            check_allowed_keys(
                obj,
                "groupsAction.setUserTags",
                &["kind", "op", "fid", "tagIds"],
            )?;
            let fid_raw = req_nonempty_str(obj, "fid", 32)?;
            let fid = fid_raw.trim();
            if fid.is_empty() || !fid.bytes().all(|b| b.is_ascii_digit()) {
                return Err("InvalidParams: fid must be decimal digits"
                    .to_string()
                    .into());
            }
            let ids_val: JsValue<'_> = obj.get("tagIds").map_err(|e| format!("JsError: {e}"))?;
            let Some(arr) = ids_val.as_array() else {
                return Err("TypeMismatch: 'tagIds' must be an array".to_string().into());
            };
            if arr.len() > MAX_TAG_ASSIGN_IDS {
                return Err(
                    format!("InvalidParams: 'tagIds' length exceeds {MAX_TAG_ASSIGN_IDS}").into(),
                );
            }
            let mut tag_ids = Vec::with_capacity(arr.len());
            for item in arr.iter::<JsValue<'_>>() {
                let v = item.map_err(|e| format!("JsError: {e}"))?;
                tag_ids.push(parse_signed_tag_id_val(&v, "tagIds")?);
            }
            Ok(UiIntent::GroupsAction(GroupsActionOp::SetUserTags {
                fid: fid.to_owned(),
                tag_ids,
            }))
        }
        "loadMore" | "refresh" | "goLogin" | "back" => {
            check_allowed_keys(obj, "groupsAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "loadMore" => GroupsActionOp::LoadMore,
                "refresh" => GroupsActionOp::Refresh,
                "goLogin" => GroupsActionOp::GoLogin,
                "back" => GroupsActionOp::Back,
                _ => unreachable!(),
            };
            Ok(UiIntent::GroupsAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported groupsAction op '{other}'").into()),
    }
}

fn parse_discussion_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "setSort" => {
            check_allowed_keys(obj, "discussionAction.setSort", &["kind", "op", "sort"])?;
            let raw = req_nonempty_str(obj, "sort", 16)?;
            let sort = match raw.as_str() {
                "hot" => "hot",
                "time" => "time",
                other => {
                    return Err(format!("InvalidParams: invalid comment sort '{other}'").into());
                }
            };
            Ok(UiIntent::DiscussionAction(DiscussionActionOp::SetSort {
                sort,
            }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "discussionAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::DiscussionAction(DiscussionActionOp::OpenAuthor {
                mid,
            }))
        }
        "openThread" => {
            check_allowed_keys(
                obj,
                "discussionAction.openThread",
                &["kind", "op", "rootRpid", "highlightRpid"],
            )?;
            let root_rpid = parse_decimal_u64_field(obj, "rootRpid")?;
            let highlight_rpid = parse_opt_decimal_u64_field(obj, "highlightRpid")?;
            Ok(UiIntent::DiscussionAction(DiscussionActionOp::OpenThread {
                root_rpid,
                highlight_rpid,
            }))
        }
        "toggleLike" => {
            check_allowed_keys(
                obj,
                "discussionAction.toggleLike",
                &["kind", "op", "rpid", "liked"],
            )?;
            let rpid = parse_decimal_u64_field(obj, "rpid")?;
            let liked = req_bool(obj, "liked")?;
            Ok(UiIntent::DiscussionAction(DiscussionActionOp::ToggleLike {
                rpid,
                liked,
            }))
        }
        "deleteComment" | "copyComment" => {
            check_allowed_keys(obj, "discussionAction.rpid", &["kind", "op", "rpid"])?;
            let rpid = parse_decimal_u64_field(obj, "rpid")?;
            let action = if op == "deleteComment" {
                DiscussionActionOp::DeleteComment { rpid }
            } else {
                DiscussionActionOp::CopyComment { rpid }
            };
            Ok(UiIntent::DiscussionAction(action))
        }
        "openPicture" => {
            check_allowed_keys(
                obj,
                "discussionAction.openPicture",
                &["kind", "op", "rpid", "index"],
            )?;
            let rpid = parse_decimal_u64_field(obj, "rpid")?;
            let index = req_usize(obj, "index", 64)?;
            Ok(UiIntent::DiscussionAction(
                DiscussionActionOp::OpenPicture { rpid, index },
            ))
        }
        "openRichLink" => {
            check_allowed_keys(
                obj,
                "discussionAction.openRichLink",
                &["kind", "op", "rpid", "urlIndex"],
            )?;
            let rpid = parse_decimal_u64_field(obj, "rpid")?;
            let url_index = req_usize(obj, "urlIndex", 256)?;
            Ok(UiIntent::DiscussionAction(
                DiscussionActionOp::OpenRichLink { rpid, url_index },
            ))
        }
        "postComment" => {
            check_allowed_keys(
                obj,
                "discussionAction.postComment",
                &["kind", "op", "message", "rootRpid", "parentRpid"],
            )?;
            let message = req_nonempty_user_text(obj, "message", MAX_COMMENT_CHARS)?;
            let root_rpid = parse_opt_decimal_u64_field(obj, "rootRpid")?;
            let parent_rpid = parse_opt_decimal_u64_field(obj, "parentRpid")?;
            Ok(UiIntent::DiscussionAction(
                DiscussionActionOp::PostComment {
                    message,
                    root_rpid,
                    parent_rpid,
                },
            ))
        }
        "recordRecentEmote" => {
            check_allowed_keys(
                obj,
                "discussionAction.recordRecentEmote",
                &["kind", "op", "text"],
            )?;
            let text = req_nonempty_user_text(obj, "text", MAX_EMOTE_TOKEN_CHARS)?;
            Ok(UiIntent::DiscussionAction(
                DiscussionActionOp::RecordRecentEmote { text },
            ))
        }
        "closeThread" | "loadEmotes" | "loadMore" | "loadThreadMore" | "retryComments"
        | "retryThread" | "retryFocused" | "refresh" | "goLogin" => {
            check_allowed_keys(obj, "discussionAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "closeThread" => DiscussionActionOp::CloseThread,
                "loadEmotes" => DiscussionActionOp::LoadEmotes,
                "loadMore" => DiscussionActionOp::LoadMore,
                "loadThreadMore" => DiscussionActionOp::LoadThreadMore,
                "retryComments" => DiscussionActionOp::RetryComments,
                "retryThread" => DiscussionActionOp::RetryThread,
                "retryFocused" => DiscussionActionOp::RetryFocused,
                "refresh" => DiscussionActionOp::Refresh,
                "goLogin" => DiscussionActionOp::GoLogin,
                _ => unreachable!(),
            };
            Ok(UiIntent::DiscussionAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported discussionAction op '{other}'").into()),
    }
}

fn parse_dynamic_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "openAuthor" => {
            check_allowed_keys(obj, "dynamicAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::DynamicAction(DynamicActionOp::OpenAuthor { mid }))
        }
        "toggleFollowAuthor" => {
            check_allowed_keys(
                obj,
                "dynamicAction.toggleFollowAuthor",
                &["kind", "op", "follow"],
            )?;
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::DynamicAction(
                DynamicActionOp::ToggleFollowAuthor { follow },
            ))
        }
        "toggleLike" => {
            check_allowed_keys(obj, "dynamicAction.toggleLike", &["kind", "op", "liked"])?;
            let liked = req_bool(obj, "liked")?;
            Ok(UiIntent::DynamicAction(DynamicActionOp::ToggleLike {
                liked,
            }))
        }
        "openImage" => {
            check_allowed_keys(
                obj,
                "dynamicAction.openImage",
                &["kind", "op", "index", "orig"],
            )?;
            let index = req_usize(obj, "index", 256)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(UiIntent::DynamicAction(DynamicActionOp::OpenImage {
                index,
                orig,
            }))
        }
        "openAttachment" => {
            check_allowed_keys(
                obj,
                "dynamicAction.openAttachment",
                &["kind", "op", "attachmentIndex", "orig"],
            )?;
            let attachment_index = req_usize(obj, "attachmentIndex", 32)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(UiIntent::DynamicAction(DynamicActionOp::OpenAttachment {
                attachment_index,
                orig,
            }))
        }
        "openRichLink" => {
            check_allowed_keys(
                obj,
                "dynamicAction.openRichLink",
                &["kind", "op", "blockIndex", "urlIndex", "orig"],
            )?;
            let block_index = req_usize(obj, "blockIndex", 2048)?;
            let url_index = req_usize(obj, "urlIndex", 256)?;
            let orig = opt_bool(obj, "orig")?.unwrap_or(false);
            Ok(UiIntent::DynamicAction(DynamicActionOp::OpenRichLink {
                block_index,
                url_index,
                orig,
            }))
        }
        "copyLink" | "openOrig" | "refresh" | "goLogin" | "back" => {
            check_allowed_keys(obj, "dynamicAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "copyLink" => DynamicActionOp::CopyLink,
                "openOrig" => DynamicActionOp::OpenOrig,
                "refresh" => DynamicActionOp::Refresh,
                "goLogin" => DynamicActionOp::GoLogin,
                "back" => DynamicActionOp::Back,
                _ => unreachable!(),
            };
            Ok(UiIntent::DynamicAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported dynamicAction op '{other}'").into()),
    }
}

fn parse_image_viewer_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "step" => {
            check_allowed_keys(obj, "imageViewerAction.step", &["kind", "op", "delta"])?;
            let d_val: JsValue<'_> = obj.get("delta").map_err(|e| format!("JsError: {e}"))?;
            let delta = d_val
                .as_int()
                .or_else(|| {
                    d_val
                        .as_float()
                        .filter(|f| *f == -1.0 || *f == 1.0)
                        .map(|f| f as i32)
                })
                .filter(|d| *d == -1 || *d == 1)
                .ok_or_else(|| "InvalidParams: delta must be -1 or 1".to_string())?;
            Ok(UiIntent::ImageViewerAction(ImageViewerActionOp::Step {
                delta,
            }))
        }
        "copyLink" | "copyPostLink" | "retryOriginal" | "close" => {
            check_allowed_keys(obj, "imageViewerAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "copyLink" => ImageViewerActionOp::CopyLink,
                "copyPostLink" => ImageViewerActionOp::CopyPostLink,
                "retryOriginal" => ImageViewerActionOp::RetryOriginal,
                "close" => ImageViewerActionOp::Close,
                _ => unreachable!(),
            };
            Ok(UiIntent::ImageViewerAction(action))
        }
        other => Err(format!(
            "InvalidIntent: unsupported imageViewerAction op '{other}'"
        )),
    }
}

fn req_nonneg_u64(obj: &Object<'_>, field: &str, max_val: u64) -> Result<u64, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    parse_nonneg_u64(&val, field, max_val)
}

fn req_f64_range(obj: &Object<'_>, field: &str, min_val: f64, max_val: f64) -> Result<f64, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let num = val
        .as_float()
        .or_else(|| val.as_int().map(f64::from))
        .ok_or_else(|| {
            format!(
                "TypeMismatch: '{field}' must be a number, got {:?}",
                val.type_of()
            )
        })?;
    if !num.is_finite() || num < min_val || num > max_val {
        return Err(format!(
            "InvalidParams: '{field}' must be in [{min_val}, {max_val}]"
        ));
    }
    Ok(num)
}

fn req_i64_range(obj: &Object<'_>, field: &str, min_val: i64, max_val: i64) -> Result<i64, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    let num = if let Some(i) = val.as_int() {
        i64::from(i)
    } else if let Some(f) = val.as_float() {
        if !f.is_finite() || f.fract() != 0.0 || f < (min_val as f64) || f > (max_val as f64) {
            return Err(format!(
                "InvalidParams: '{field}' must be an integer in [{min_val}, {max_val}]"
            ));
        }
        f as i64
    } else {
        return Err(format!(
            "TypeMismatch: '{field}' must be an integer, got {:?}",
            val.type_of()
        ));
    };
    if num < min_val || num > max_val {
        return Err(format!(
            "InvalidParams: '{field}' must be in [{min_val}, {max_val}]"
        ));
    }
    Ok(num)
}

fn parse_hex_color(obj: &Object<'_>, field: &str) -> Result<String, String> {
    let raw = req_nonempty_str(obj, field, 16)?;
    let trimmed = raw.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        Ok(trimmed.to_ascii_uppercase())
    } else {
        Err(format!("InvalidParams: '{field}' must be #RRGGBB"))
    }
}

fn parse_watch_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    if let Some(card_op) = parse_card_menu_op(obj, "watchAction.cardMenu", op.as_str()) {
        return card_op.map(|c| UiIntent::WatchAction(WatchActionOp::CardMenu(c)));
    }
    match op.as_str() {
        "playCurrent"
        | "openFavoritesPicker"
        | "toggleWatchLater"
        | "enqueueCurrent"
        | "restartFromZero"
        | "copyVideoLink"
        | "copyProgressLink"
        | "fetchAiSummary"
        | "queueClear"
        | "queueCycleMode"
        | "enqueueAllEpisodes"
        | "dismissResume"
        | "dismissFocus"
        | "retryFocus"
        | "retryRelated"
        | "retryDetail" => {
            check_allowed_keys(obj, "watchAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "playCurrent" => WatchActionOp::PlayCurrent,
                "openFavoritesPicker" => WatchActionOp::OpenFavoritesPicker,
                "toggleWatchLater" => WatchActionOp::ToggleWatchLater,
                "enqueueCurrent" => WatchActionOp::EnqueueCurrent,
                "restartFromZero" => WatchActionOp::RestartFromZero,
                "copyVideoLink" => WatchActionOp::CopyVideoLink,
                "copyProgressLink" => WatchActionOp::CopyProgressLink,
                "fetchAiSummary" => WatchActionOp::FetchAiSummary,
                "queueClear" => WatchActionOp::QueueClear,
                "queueCycleMode" => WatchActionOp::QueueCycleMode,
                "enqueueAllEpisodes" => WatchActionOp::EnqueueAllEpisodes,
                "dismissResume" => WatchActionOp::DismissResume,
                "dismissFocus" => WatchActionOp::DismissFocus,
                "retryFocus" => WatchActionOp::RetryFocus,
                "retryRelated" => WatchActionOp::RetryRelated,
                "retryDetail" => WatchActionOp::RetryDetail,
                _ => unreachable!(),
            };
            Ok(UiIntent::WatchAction(action))
        }
        "selectPart" => {
            check_allowed_keys(obj, "watchAction.selectPart", &["kind", "op", "partId"])?;
            let part_id = req_nonempty_str(obj, "partId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::WatchAction(WatchActionOp::SelectPart { part_id }))
        }
        "selectEpisode" => {
            check_allowed_keys(
                obj,
                "watchAction.selectEpisode",
                &["kind", "op", "episodeId"],
            )?;
            let episode_id = req_nonempty_str(obj, "episodeId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::WatchAction(WatchActionOp::SelectEpisode {
                episode_id,
            }))
        }
        "selectSeason" => {
            check_allowed_keys(obj, "watchAction.selectSeason", &["kind", "op", "seasonId"])?;
            let season_id = req_nonempty_str(obj, "seasonId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::WatchAction(WatchActionOp::SelectSeason {
                season_id,
            }))
        }
        "selectSection" => {
            check_allowed_keys(
                obj,
                "watchAction.selectSection",
                &["kind", "op", "sectionIndex"],
            )?;
            let section_index = req_usize(obj, "sectionIndex", 1024)?;
            Ok(UiIntent::WatchAction(WatchActionOp::SelectSection {
                section_index,
            }))
        }
        "seekChapter" => {
            check_allowed_keys(obj, "watchAction.seekChapter", &["kind", "op", "ms"])?;
            let ms = req_nonneg_u64(obj, "ms", MAX_JS_SAFE_INTEGER)?;
            Ok(UiIntent::WatchAction(WatchActionOp::SeekChapter { ms }))
        }
        "interact" => {
            check_allowed_keys(
                obj,
                "watchAction.interact",
                &["kind", "op", "action", "multiply", "selectLike"],
            )?;
            let raw = req_nonempty_str(obj, "action", 16)?;
            let action = match raw.as_str() {
                "like" => "like",
                "unlike" => "unlike",
                "coin" => "coin",
                "triple" => "triple",
                other => {
                    return Err(
                        format!("InvalidParams: unsupported interact action '{other}'").into(),
                    );
                }
            };
            let multiply = obj
                .get::<_, JsValue<'_>>("multiply")
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
                .map(|v| parse_nonneg_u64(&v, "multiply", 2))
                .transpose()?
                .unwrap_or(1)
                .clamp(1, 2) as u8;
            let select_like = opt_bool(obj, "selectLike")?.unwrap_or(false);
            Ok(UiIntent::WatchAction(WatchActionOp::Interact {
                action,
                multiply,
                select_like,
            }))
        }
        "followAuthor" => {
            check_allowed_keys(obj, "watchAction.followAuthor", &["kind", "op", "follow"])?;
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::WatchAction(WatchActionOp::FollowAuthor {
                follow,
            }))
        }
        "setPgcFollowStatus" => {
            check_allowed_keys(
                obj,
                "watchAction.setPgcFollowStatus",
                &["kind", "op", "status"],
            )?;
            let status = req_nonneg_u64(obj, "status", 3)? as u8;
            if !(1..=3).contains(&status) {
                return Err("InvalidParams: status must be 1..=3".to_string().into());
            }
            Ok(UiIntent::WatchAction(WatchActionOp::SetPgcFollowStatus {
                status,
            }))
        }
        "followSeries" => {
            check_allowed_keys(obj, "watchAction.followSeries", &["kind", "op", "follow"])?;
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::WatchAction(WatchActionOp::FollowSeries {
                follow,
            }))
        }
        "startInlineDownload" => {
            check_allowed_keys(
                obj,
                "watchAction.startInlineDownload",
                &["kind", "op", "quality", "audioOnly"],
            )?;
            let quality = req_nonneg_u64(obj, "quality", 1_000_000)? as u32;
            let audio_only = req_bool(obj, "audioOnly")?;
            Ok(UiIntent::WatchAction(WatchActionOp::StartInlineDownload {
                quality,
                audio_only,
            }))
        }
        "toggleAutoNext" => {
            check_allowed_keys(
                obj,
                "watchAction.toggleAutoNext",
                &["kind", "op", "enabled"],
            )?;
            let enabled = req_bool(obj, "enabled")?;
            Ok(UiIntent::WatchAction(WatchActionOp::ToggleAutoNext {
                enabled,
            }))
        }
        "queuePlay" | "queueRemove" => {
            check_allowed_keys(
                obj,
                "watchAction.queueItem",
                &["kind", "op", "index", "videoId", "partId"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let video_id = req_nonempty_str(obj, "videoId", MAX_SHORT_ID_LEN)?;
            let part_id = req_nonempty_str(obj, "partId", MAX_SHORT_ID_LEN)?;
            if op == "queuePlay" {
                Ok(UiIntent::WatchAction(WatchActionOp::QueuePlay {
                    index,
                    video_id,
                    part_id,
                }))
            } else {
                Ok(UiIntent::WatchAction(WatchActionOp::QueueRemove {
                    index,
                    video_id,
                    part_id,
                }))
            }
        }
        "queueMove" => {
            check_allowed_keys(
                obj,
                "watchAction.queueMove",
                &["kind", "op", "index", "to", "videoId", "partId"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let to = req_usize(obj, "to", 20_000)?;
            let video_id = req_nonempty_str(obj, "videoId", MAX_SHORT_ID_LEN)?;
            let part_id = req_nonempty_str(obj, "partId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::WatchAction(WatchActionOp::QueueMove {
                index,
                to,
                video_id,
                part_id,
            }))
        }
        "openRelated" => {
            check_allowed_keys(obj, "watchAction.openRelated", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::WatchAction(WatchActionOp::OpenRelated { index }))
        }
        "openRelatedAuthor" => {
            check_allowed_keys(obj, "watchAction.openRelatedAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::WatchAction(WatchActionOp::OpenRelatedAuthor {
                mid,
            }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "watchAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::WatchAction(WatchActionOp::OpenAuthor { mid }))
        }
        "resumePlay" => {
            check_allowed_keys(
                obj,
                "watchAction.resumePlay",
                &["kind", "op", "partIndex", "positionMs"],
            )?;
            let part_index = req_usize(obj, "partIndex", 20_000)?;
            let position_ms = req_nonneg_u64(obj, "positionMs", MAX_JS_SAFE_INTEGER)?;
            Ok(UiIntent::WatchAction(WatchActionOp::ResumePlay {
                part_index,
                position_ms,
            }))
        }
        "openDrawer" => {
            check_allowed_keys(
                obj,
                "watchAction.openDrawer",
                &["kind", "op", "section", "anchor"],
            )?;
            let section = req_token_str(obj, "section", 48)?;
            let _ = parse_optional_anchor(obj)?;
            Ok(UiIntent::WatchAction(WatchActionOp::OpenDrawer { section }))
        }
        "selectTab" => {
            check_allowed_keys(obj, "watchAction.selectTab", &["kind", "op", "tab"])?;
            let raw = req_nonempty_str(obj, "tab", 24)?;
            let tab = match raw.as_str() {
                "comments" => "comments",
                "queue" => "queue",
                "related" => "related",
                "subtitles" => "subtitles",
                other => {
                    return Err(format!("InvalidParams: unsupported watch tab '{other}'").into());
                }
            };
            Ok(UiIntent::WatchAction(WatchActionOp::SelectTab { tab }))
        }
        "selectEpisodeListTab" => {
            check_allowed_keys(
                obj,
                "watchAction.selectEpisodeListTab",
                &["kind", "op", "tab"],
            )?;
            let raw = req_nonempty_str(obj, "tab", 24)?;
            let tab = match raw.as_str() {
                "queue" => "queue",
                "parts" => "parts",
                "season" => "season",
                "chapters" => "chapters",
                other => {
                    return Err(
                        format!("InvalidParams: unsupported episode list tab '{other}'").into(),
                    );
                }
            };
            Ok(UiIntent::WatchAction(WatchActionOp::SelectEpisodeListTab {
                tab,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported watchAction op '{other}'").into()),
    }
}

fn parse_player_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "toggle"
        | "toggleMute"
        | "toggleFullscreen"
        | "togglePip"
        | "toggleLock"
        | "toggleDanmaku"
        | "toggleSubtitles"
        | "screenshot"
        | "retry"
        | "prev"
        | "next"
        | "confirmAutoNext"
        | "cancelAutoNext"
        | "clearLoop"
        | "closePlayer" => {
            check_allowed_keys(obj, "playerAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "toggle" => PlayerActionOp::Toggle,
                "toggleMute" => PlayerActionOp::ToggleMute,
                "toggleFullscreen" => PlayerActionOp::ToggleFullscreen,
                "togglePip" => PlayerActionOp::TogglePip,
                "toggleLock" => PlayerActionOp::ToggleLock,
                "toggleDanmaku" => PlayerActionOp::ToggleDanmaku,
                "toggleSubtitles" => PlayerActionOp::ToggleSubtitles,
                "screenshot" => PlayerActionOp::Screenshot,
                "retry" => PlayerActionOp::Retry,
                "prev" => PlayerActionOp::Prev,
                "next" => PlayerActionOp::Next,
                "confirmAutoNext" => PlayerActionOp::ConfirmAutoNext,
                "cancelAutoNext" => PlayerActionOp::CancelAutoNext,
                "clearLoop" => PlayerActionOp::ClearLoop,
                "closePlayer" => PlayerActionOp::ClosePlayer,
                _ => unreachable!(),
            };
            Ok(UiIntent::PlayerAction(action))
        }
        "seek" => {
            check_allowed_keys(obj, "playerAction.seek", &["kind", "op", "ms"])?;
            let ms = req_nonneg_u64(obj, "ms", MAX_JS_SAFE_INTEGER)?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::Seek { ms }))
        }
        "seekRelative" => {
            check_allowed_keys(obj, "playerAction.seekRelative", &["kind", "op", "deltaMs"])?;
            let delta_ms = req_i64_range(obj, "deltaMs", -3_600_000, 3_600_000)?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SeekRelative {
                delta_ms,
            }))
        }
        "scrubPreview" => {
            check_allowed_keys(obj, "playerAction.scrubPreview", &["kind", "op", "ms"])?;
            let val: JsValue<'_> = obj.get("ms").map_err(|e| format!("JsError: {e}"))?;
            let ms = if val.is_null() || val.is_undefined() {
                None
            } else {
                Some(parse_nonneg_u64(&val, "ms", MAX_JS_SAFE_INTEGER)?)
            };
            Ok(UiIntent::PlayerAction(PlayerActionOp::ScrubPreview { ms }))
        }
        "setVolume" => {
            check_allowed_keys(obj, "playerAction.setVolume", &["kind", "op", "volume"])?;
            let volume = req_unit_f32(obj, "volume")?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetVolume { volume }))
        }
        "setSpeed" => {
            check_allowed_keys(obj, "playerAction.setSpeed", &["kind", "op", "speed"])?;
            let speed = req_f64_range(obj, "speed", 0.25, 4.0)?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetSpeed { speed }))
        }
        "setQuality" => {
            check_allowed_keys(obj, "playerAction.setQuality", &["kind", "op", "quality"])?;
            let quality = req_nonneg_u64(obj, "quality", 1_000_000)? as u32;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetQuality {
                quality,
            }))
        }
        "setAudioQuality" => {
            check_allowed_keys(
                obj,
                "playerAction.setAudioQuality",
                &["kind", "op", "quality"],
            )?;
            let quality = req_nonneg_u64(obj, "quality", 1_000_000)? as u32;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetAudioQuality {
                quality,
            }))
        }
        "setLine" => {
            check_allowed_keys(obj, "playerAction.setLine", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 256)?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetLine { index }))
        }
        "setControlsVisible" => {
            check_allowed_keys(
                obj,
                "playerAction.setControlsVisible",
                &["kind", "op", "visible"],
            )?;
            let visible = req_bool(obj, "visible")?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetControlsVisible {
                visible,
            }))
        }
        "setAudioFocus" => {
            check_allowed_keys(
                obj,
                "playerAction.setAudioFocus",
                &["kind", "op", "enabled"],
            )?;
            let enabled = req_bool(obj, "enabled")?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::SetAudioFocus {
                enabled,
            }))
        }
        "openDrawer" => {
            check_allowed_keys(
                obj,
                "playerAction.openDrawer",
                &["kind", "op", "section", "anchor"],
            )?;
            let section = req_token_str(obj, "section", 48)?;
            let _ = parse_optional_anchor(obj)?;
            Ok(UiIntent::PlayerAction(PlayerActionOp::OpenDrawer {
                section,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported playerAction op '{other}'")),
    }
}

fn parse_drawer_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "close"
        | "setLoopA"
        | "setLoopB"
        | "clearLoop"
        | "tracksManual"
        | "queueClear"
        | "queueCycleMode"
        | "enqueueAllEpisodes" => {
            check_allowed_keys(obj, "drawerAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "close" => DrawerActionOp::Close,
                "setLoopA" => DrawerActionOp::SetLoopA,
                "setLoopB" => DrawerActionOp::SetLoopB,
                "clearLoop" => DrawerActionOp::ClearLoop,
                "tracksManual" => DrawerActionOp::TracksManual,
                "queueClear" => DrawerActionOp::QueueClear,
                "queueCycleMode" => DrawerActionOp::QueueCycleMode,
                "enqueueAllEpisodes" => DrawerActionOp::EnqueueAllEpisodes,
                _ => unreachable!(),
            };
            Ok(UiIntent::DrawerAction(action))
        }
        "selectSection" => {
            check_allowed_keys(obj, "drawerAction.selectSection", &["kind", "op", "section"])?;
            let section = req_token_str(obj, "section", 48)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SelectSection {
                section,
            }))
        }
        "setAspect" => {
            check_allowed_keys(obj, "drawerAction.setAspect", &["kind", "op", "ratio"])?;
            let raw = req_nonempty_str(obj, "ratio", 16)?;
            let ratio = match raw.as_str() {
                "fit" => "fit",
                "fill" => "fill",
                "16:9" => "16:9",
                "4:3" => "4:3",
                other => {
                    return Err(
                        format!("InvalidParams: unsupported aspect ratio '{other}'").into(),
                    );
                }
            };
            Ok(UiIntent::DrawerAction(DrawerActionOp::SetAspect { ratio }))
        }
        "setMirror" => {
            check_allowed_keys(obj, "drawerAction.setMirror", &["kind", "op", "enabled"])?;
            let enabled = req_bool(obj, "enabled")?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SetMirror {
                enabled,
            }))
        }
        "setSleepMinutes" => {
            check_allowed_keys(
                obj,
                "drawerAction.setSleepMinutes",
                &["kind", "op", "minutes"],
            )?;
            let minutes = req_nonneg_u64(obj, "minutes", 1440)? as u32;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SetSleepMinutes {
                minutes,
            }))
        }
        "setSleepStopAt" => {
            check_allowed_keys(obj, "drawerAction.setSleepStopAt", &["kind", "op", "mode"])?;
            let raw = req_nonempty_str(obj, "mode", 24)?;
            let mode = match raw.as_str() {
                "off" => "off",
                "end-of-track" => "end-of-track",
                "end-of-queue" => "end-of-queue",
                other => {
                    return Err(format!("InvalidParams: unsupported sleep mode '{other}'").into());
                }
            };
            Ok(UiIntent::DrawerAction(DrawerActionOp::SetSleepStopAt {
                mode,
            }))
        }
        "addBookmark" => {
            check_allowed_keys(obj, "drawerAction.addBookmark", &["kind", "op", "label"])?;
            let val: JsValue<'_> = obj.get("label").map_err(|e| format!("JsError: {e}"))?;
            let label = req_user_text_val(&val, "label", MAX_BOOKMARK_LABEL_CHARS)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::AddBookmark { label }))
        }
        "removeBookmark" => {
            check_allowed_keys(obj, "drawerAction.removeBookmark", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::RemoveBookmark { id }))
        }
        "seekBookmark" => {
            check_allowed_keys(obj, "drawerAction.seekBookmark", &["kind", "op", "ms"])?;
            let ms = req_nonneg_u64(obj, "ms", MAX_JS_SAFE_INTEGER)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SeekBookmark { ms }))
        }
        "tracksDanmaku" | "tracksSubtitles" | "tracksChapters" => {
            check_allowed_keys(obj, "drawerAction.tracksToggle", &["kind", "op", "enabled"])?;
            let enabled = req_bool(obj, "enabled")?;
            let action = match op.as_str() {
                "tracksDanmaku" => DrawerActionOp::TracksDanmaku { enabled },
                "tracksSubtitles" => DrawerActionOp::TracksSubtitles { enabled },
                "tracksChapters" => DrawerActionOp::TracksChapters { enabled },
                _ => unreachable!(),
            };
            Ok(UiIntent::DrawerAction(action))
        }
        "tracksStyleToggle" => {
            check_allowed_keys(
                obj,
                "drawerAction.tracksStyleToggle",
                &["kind", "op", "key", "value"],
            )?;
            let raw = req_nonempty_str(obj, "key", 24)?;
            let key = match raw.as_str() {
                "top" => "top",
                "bottom" => "bottom",
                "scroll" => "scroll",
                "overlap" => "overlap",
                other => {
                    return Err(
                        format!("InvalidParams: unsupported danmaku toggle '{other}'").into(),
                    );
                }
            };
            let value = req_bool(obj, "value")?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::TracksStyleToggle {
                key,
                value,
            }))
        }
        "tracksStyleNumber" => {
            check_allowed_keys(
                obj,
                "drawerAction.tracksStyleNumber",
                &["kind", "op", "key", "value"],
            )?;
            let raw = req_nonempty_str(obj, "key", 24)?;
            let key = match raw.as_str() {
                "opacity" => "opacity",
                "area" => "area",
                "fontSize" => "fontSize",
                "speed" => "speed",
                other => {
                    return Err(
                        format!("InvalidParams: unsupported danmaku number '{other}'").into(),
                    );
                }
            };
            let value = req_f64_range(obj, "value", 0.0, 100.0)? as f32;
            Ok(UiIntent::DrawerAction(DrawerActionOp::TracksStyleNumber {
                key,
                value,
            }))
        }
        "tracksPrimary" | "tracksSecondary" => {
            check_allowed_keys(obj, "drawerAction.tracksChoice", &["kind", "op", "track"])?;
            let val: JsValue<'_> = obj.get("track").map_err(|e| format!("JsError: {e}"))?;
            let track = if val.is_null() || val.is_undefined() {
                None
            } else {
                Some(req_str_val(&val, "track", 32)?)
            };
            if op == "tracksPrimary" {
                Ok(UiIntent::DrawerAction(DrawerActionOp::TracksPrimary {
                    track,
                }))
            } else {
                Ok(UiIntent::DrawerAction(DrawerActionOp::TracksSecondary {
                    track,
                }))
            }
        }
        "tracksOffset" => {
            check_allowed_keys(obj, "drawerAction.tracksOffset", &["kind", "op", "ms"])?;
            let ms = req_i64_range(obj, "ms", -600_000, 600_000)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::TracksOffset { ms }))
        }
        "tracksRetry" => {
            check_allowed_keys(obj, "drawerAction.tracksRetry", &["kind", "op", "target"])?;
            let raw = req_nonempty_str(obj, "target", 24)?;
            let target = match raw.as_str() {
                "settings" => "settings",
                "catalog" => "catalog",
                "danmaku" => "danmaku",
                "chapters" => "chapters",
                "lyrics" => "lyrics",
                "primary" => "primary",
                "secondary" => "secondary",
                other => {
                    return Err(format!("InvalidParams: unsupported retry target '{other}'").into());
                }
            };
            Ok(UiIntent::DrawerAction(DrawerActionOp::TracksRetry {
                target,
            }))
        }
        "tracksLyricOp" => {
            check_allowed_keys(
                obj,
                "drawerAction.tracksLyricOp",
                &["kind", "op", "lyricOp", "line", "input", "version"],
            )?;
            let raw = req_nonempty_str(obj, "lyricOp", 24)?;
            let lyric_op = match raw.as_str() {
                "paste" => "paste",
                "file" => "file",
                "export" => "export",
                "rename" => "rename",
                "remove" => "remove",
                "line" => "line",
                "translation" => "translation",
                "clearTranslation" => "clearTranslation",
                "time" => "time",
                other => {
                    return Err(format!("InvalidParams: unsupported lyricOp '{other}'").into());
                }
            };
            let line = obj
                .get::<_, JsValue<'_>>("line")
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
                .map(|v| parse_nonneg_u64(&v, "line", 100_000).map(|n| n as usize))
                .transpose()?;
            let input_val: JsValue<'_> = obj.get("input").map_err(|e| format!("JsError: {e}"))?;
            let input = if input_val.is_undefined() || input_val.is_null() {
                None
            } else {
                Some(req_user_text_val(&input_val, "input", MAX_LYRIC_INPUT_CHARS)?)
            };
            let version = obj
                .get::<_, JsValue<'_>>("version")
                .ok()
                .filter(|v| !v.is_undefined() && !v.is_null())
                .map(|v| parse_nonneg_u64(&v, "version", MAX_JS_SAFE_INTEGER))
                .transpose()?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::TracksLyricOp {
                op: lyric_op,
                line,
                input,
                version,
            }))
        }
        "sendDanmaku" => {
            check_allowed_keys(
                obj,
                "drawerAction.sendDanmaku",
                &["kind", "op", "text", "mode", "color"],
            )?;
            let val: JsValue<'_> = obj.get("text").map_err(|e| format!("JsError: {e}"))?;
            let text = req_user_text_val(&val, "text", MAX_DANMAKU_CHARS)?;
            let mode = req_nonneg_u64(obj, "mode", 16)? as u8;
            if !matches!(mode, 1 | 4 | 5) {
                return Err("InvalidParams: danmaku mode must be 1, 4, or 5"
                    .to_string()
                    .into());
            }
            let color = parse_hex_color(obj, "color")?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SendDanmaku {
                text,
                mode,
                color,
            }))
        }
        "downloadStartBatch" => {
            check_allowed_keys(
                obj,
                "drawerAction.downloadStartBatch",
                &["kind", "op", "quality", "audioOnly", "partIds"],
            )?;
            let quality = req_nonneg_u64(obj, "quality", 1_000_000)? as u32;
            let audio_only = req_bool(obj, "audioOnly")?;
            let part_ids = parse_opt_id_list(obj, "partIds", MAX_BATCH_IDS)?.unwrap_or_default();
            if part_ids.is_empty() {
                return Err("InvalidParams: partIds must not be empty".to_string().into());
            }
            Ok(UiIntent::DrawerAction(DrawerActionOp::DownloadStartBatch {
                quality,
                audio_only,
                part_ids,
            }))
        }
        "sceneSave" => {
            check_allowed_keys(obj, "drawerAction.sceneSave", &["kind", "op", "name"])?;
            let val: JsValue<'_> = obj.get("name").map_err(|e| format!("JsError: {e}"))?;
            let name = req_user_text_val(&val, "name", MAX_SCENE_NAME_CHARS)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SceneSave { name }))
        }
        "sceneRestore" | "sceneOverwrite" | "sceneDelete" => {
            check_allowed_keys(obj, "drawerAction.sceneId", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "sceneRestore" => DrawerActionOp::SceneRestore { id },
                "sceneOverwrite" => DrawerActionOp::SceneOverwrite { id },
                "sceneDelete" => DrawerActionOp::SceneDelete { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::DrawerAction(action))
        }
        "sceneRename" | "sceneCopy" => {
            check_allowed_keys(obj, "drawerAction.sceneRename", &["kind", "op", "id", "name"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let val: JsValue<'_> = obj.get("name").map_err(|e| format!("JsError: {e}"))?;
            let name = req_user_text_val(&val, "name", MAX_SCENE_NAME_CHARS)?;
            if op == "sceneRename" {
                Ok(UiIntent::DrawerAction(DrawerActionOp::SceneRename {
                    id,
                    name,
                }))
            } else {
                Ok(UiIntent::DrawerAction(DrawerActionOp::SceneCopy {
                    id,
                    name,
                }))
            }
        }
        "pluginBypass" => {
            check_allowed_keys(obj, "drawerAction.pluginBypass", &["kind", "op", "enabled"])?;
            let enabled = req_bool(obj, "enabled")?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::PluginBypass {
                enabled,
            }))
        }
        "pluginMove" => {
            check_allowed_keys(
                obj,
                "drawerAction.pluginMove",
                &["kind", "op", "id", "delta"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let delta = req_i64_range(obj, "delta", -1, 1)? as i32;
            if delta == 0 {
                return Err("InvalidParams: delta must be -1 or 1".to_string().into());
            }
            Ok(UiIntent::DrawerAction(DrawerActionOp::PluginMove {
                id,
                delta,
            }))
        }
        "openExtension" => {
            check_allowed_keys(obj, "drawerAction.openExtension", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::OpenExtension { id }))
        }
        "queuePlay" | "queueRemove" => {
            check_allowed_keys(
                obj,
                "drawerAction.queueItem",
                &["kind", "op", "index", "videoId", "partId"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let video_id = req_nonempty_str(obj, "videoId", MAX_SHORT_ID_LEN)?;
            let part_id = req_nonempty_str(obj, "partId", MAX_SHORT_ID_LEN)?;
            if op == "queuePlay" {
                Ok(UiIntent::DrawerAction(DrawerActionOp::QueuePlay {
                    index,
                    video_id,
                    part_id,
                }))
            } else {
                Ok(UiIntent::DrawerAction(DrawerActionOp::QueueRemove {
                    index,
                    video_id,
                    part_id,
                }))
            }
        }
        "queueMove" => {
            check_allowed_keys(
                obj,
                "drawerAction.queueMove",
                &["kind", "op", "index", "to", "videoId", "partId"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let to = req_usize(obj, "to", 20_000)?;
            let video_id = req_nonempty_str(obj, "videoId", MAX_SHORT_ID_LEN)?;
            let part_id = req_nonempty_str(obj, "partId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::QueueMove {
                index,
                to,
                video_id,
                part_id,
            }))
        }
        "queueToggleAutoNext" => {
            check_allowed_keys(
                obj,
                "drawerAction.queueToggleAutoNext",
                &["kind", "op", "enabled"],
            )?;
            let enabled = req_bool(obj, "enabled")?;
            Ok(UiIntent::DrawerAction(
                DrawerActionOp::QueueToggleAutoNext { enabled },
            ))
        }
        "selectPart" => {
            check_allowed_keys(obj, "drawerAction.selectPart", &["kind", "op", "partId"])?;
            let part_id = req_nonempty_str(obj, "partId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SelectPart {
                part_id,
            }))
        }
        "selectEpisode" => {
            check_allowed_keys(
                obj,
                "drawerAction.selectEpisode",
                &["kind", "op", "episodeId"],
            )?;
            let episode_id = req_nonempty_str(obj, "episodeId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SelectEpisode {
                episode_id,
            }))
        }
        "selectSeason" => {
            check_allowed_keys(obj, "drawerAction.selectSeason", &["kind", "op", "seasonId"])?;
            let season_id = req_nonempty_str(obj, "seasonId", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SelectSeason {
                season_id,
            }))
        }
        "selectSectionIndex" => {
            check_allowed_keys(
                obj,
                "drawerAction.selectSectionIndex",
                &["kind", "op", "sectionIndex"],
            )?;
            let section_index = req_usize(obj, "sectionIndex", 1024)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SelectSectionIndex {
                section_index,
            }))
        }
        "seekChapter" => {
            check_allowed_keys(obj, "drawerAction.seekChapter", &["kind", "op", "ms"])?;
            let ms = req_nonneg_u64(obj, "ms", MAX_JS_SAFE_INTEGER)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SeekChapter { ms }))
        }
        "selectQueueRow" => {
            check_allowed_keys(
                obj,
                "drawerAction.selectQueueRow",
                &["kind", "op", "index"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::DrawerAction(DrawerActionOp::SelectQueueRow {
                index,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported drawerAction op '{other}'").into()),
    }
}

fn parse_live_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "selectTab" => {
            check_allowed_keys(obj, "liveAction.selectTab", &["kind", "op", "tab"])?;
            let raw = req_nonempty_str(obj, "tab", 16)?;
            let tab = match raw.as_str() {
                "popular" => "popular",
                "followed" => "followed",
                other => {
                    return Err(format!("InvalidParams: unsupported live tab '{other}'").into());
                }
            };
            Ok(UiIntent::LiveAction(LiveActionOp::SelectTab { tab }))
        }
        "selectArea" => {
            check_allowed_keys(
                obj,
                "liveAction.selectArea",
                &["kind", "op", "parentAreaId", "areaId"],
            )?;
            let parent_val: JsValue<'_> =
                obj.get("parentAreaId").map_err(|e| format!("JsError: {e}"))?;
            let area_val: JsValue<'_> = obj.get("areaId").map_err(|e| format!("JsError: {e}"))?;
            let parent_area_id = if parent_val.is_null() || parent_val.is_undefined() {
                String::new()
            } else {
                req_str_val(&parent_val, "parentAreaId", 32)?
            };
            let area_id = if area_val.is_null() || area_val.is_undefined() {
                String::new()
            } else {
                req_str_val(&area_val, "areaId", 32)?
            };
            Ok(UiIntent::LiveAction(LiveActionOp::SelectArea {
                parent_area_id,
                area_id,
            }))
        }
        "openRoom" => {
            check_allowed_keys(obj, "liveAction.openRoom", &["kind", "op", "roomId"])?;
            let room_id = req_nonneg_u64(obj, "roomId", MAX_JS_SAFE_INTEGER)?;
            if room_id == 0 {
                return Err("InvalidParams: roomId must be > 0".to_string().into());
            }
            Ok(UiIntent::LiveAction(LiveActionOp::OpenRoom { room_id }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "liveAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = parse_decimal_mid(obj)?;
            Ok(UiIntent::LiveAction(LiveActionOp::OpenAuthor { mid }))
        }
        "followAnchor" => {
            check_allowed_keys(
                obj,
                "liveAction.followAnchor",
                &["kind", "op", "mid", "follow"],
            )?;
            let mid = parse_decimal_mid(obj)?;
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::LiveAction(LiveActionOp::FollowAnchor {
                mid,
                follow,
            }))
        }
        "sendDanmaku" => {
            check_allowed_keys(obj, "liveAction.sendDanmaku", &["kind", "op", "msg"])?;
            let val: JsValue<'_> = obj.get("msg").map_err(|e| format!("JsError: {e}"))?;
            let msg = req_user_text_val(&val, "msg", MAX_LIVE_DANMAKU_CHARS)?;
            Ok(UiIntent::LiveAction(LiveActionOp::SendDanmaku { msg }))
        }
        "selectQuality" => {
            check_allowed_keys(obj, "liveAction.selectQuality", &["kind", "op", "quality"])?;
            let quality = req_nonneg_u64(obj, "quality", 1_000_000)? as u32;
            Ok(UiIntent::LiveAction(LiveActionOp::SelectQuality {
                quality,
            }))
        }
        "selectLine" => {
            check_allowed_keys(obj, "liveAction.selectLine", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 256)?;
            Ok(UiIntent::LiveAction(LiveActionOp::SelectLine { index }))
        }
        "toggleDanmaku" | "refresh" | "loadMore" | "goLogin" => {
            check_allowed_keys(obj, "liveAction.unit", &["kind", "op"])?;
            let action = match op.as_str() {
                "toggleDanmaku" => LiveActionOp::ToggleDanmaku,
                "refresh" => LiveActionOp::Refresh,
                "loadMore" => LiveActionOp::LoadMore,
                "goLogin" => LiveActionOp::GoLogin,
                _ => unreachable!(),
            };
            Ok(UiIntent::LiveAction(action))
        }
        other => Err(format!("InvalidIntent: unsupported liveAction op '{other}'").into()),
    }
}

fn parse_palette_action(obj: &Object<'_>) -> Result<UiIntent, ParseError> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "executeRoute" => {
            check_allowed_keys(
                obj,
                "paletteAction.executeRoute",
                &["kind", "op", "route", "params"],
            )?;
            let route_raw = req_nonempty_str(obj, "route", 32)?;
            let route = crate::bindings::routes::route_name(&route_raw)
                .map_err(|e| format!("InvalidRoute: {e}"))?;
            let params_val: JsValue<'_> =
                obj.get("params").map_err(|e| format!("JsError: {e}"))?;
            let params = parse_route_params(&params_val)?;
            Ok(UiIntent::PaletteAction(PaletteActionOp::ExecuteRoute {
                route,
                params,
            }))
        }
        "executeCommand" => {
            check_allowed_keys(
                obj,
                "paletteAction.executeCommand",
                &["kind", "op", "command", "param"],
            )?;
            let raw = req_nonempty_str(obj, "command", 32)?;
            let command = match raw.as_str() {
                "player.toggle" => "player.toggle",
                "player.next" => "player.next",
                "player.audioFocus" => "player.audioFocus",
                "player.danmaku" => "player.danmaku",
                "player.subtitles" => "player.subtitles",
                "player.more" => "player.more",
                "player.timer" => "player.timer",
                "player.timerEnd" => "player.timerEnd",
                "player.pluginBypass" => "player.pluginBypass",
                "settings.update" => "settings.update",
                other => {
                    return Err(
                        format!("InvalidCommand: unsupported palette command '{other}'").into(),
                    );
                }
            };
            let param_val: JsValue<'_> = obj.get("param").map_err(|e| format!("JsError: {e}"))?;
            let param = if param_val.is_undefined() || param_val.is_null() {
                JsonValue::Null
            } else if param_val.is_object() && !param_val.is_array() {
                parse_route_params(&param_val)?
            } else {
                parse_param_scalar(&param_val, "param")?
            };
            if command == "settings.update" {
                let valid = param.as_object().is_some_and(|map| {
                    map.len() == 1
                        && map
                            .get("themeMode")
                            .and_then(JsonValue::as_str)
                            .is_some_and(|m| matches!(m, "system" | "light" | "dark"))
                });
                if !valid {
                    return Err(
                        "InvalidParams: palette settings.update only permits { themeMode: system|light|dark }"
                            .to_string()
                            .into(),
                    );
                }
            }
            Ok(UiIntent::PaletteAction(PaletteActionOp::ExecuteCommand {
                command,
                param,
            }))
        }
        "directJump" => {
            check_allowed_keys(obj, "paletteAction.directJump", &["kind", "op", "query"])?;
            let val: JsValue<'_> = obj.get("query").map_err(|e| format!("JsError: {e}"))?;
            let query = req_user_text_val(&val, "query", MAX_QUERY_TEXT_CHARS)?;
            Ok(UiIntent::PaletteAction(PaletteActionOp::DirectJump {
                query,
            }))
        }
        "literalSearch" => {
            check_allowed_keys(
                obj,
                "paletteAction.literalSearch",
                &["kind", "op", "query", "tab"],
            )?;
            let val: JsValue<'_> = obj.get("query").map_err(|e| format!("JsError: {e}"))?;
            let query = req_user_text_val(&val, "query", MAX_QUERY_TEXT_CHARS)?;
            let raw_tab = req_nonempty_str(obj, "tab", 16)?;
            let tab = match raw_tab.as_str() {
                "video" => "video",
                "user" => "user",
                "live" => "live",
                other => {
                    return Err(
                        format!("InvalidParams: unsupported literal search tab '{other}'").into(),
                    );
                }
            };
            Ok(UiIntent::PaletteAction(PaletteActionOp::LiteralSearch {
                query,
                tab,
            }))
        }
        "openHelp" => {
            check_allowed_keys(obj, "paletteAction.openHelp", &["kind", "op"])?;
            Ok(UiIntent::PaletteAction(PaletteActionOp::OpenHelp))
        }
        other => Err(format!("InvalidIntent: unsupported paletteAction op '{other}'").into()),
    }
}

fn parse_optional_anchor(obj: &Object<'_>) -> Result<Option<[f32; 4]>, String> {
    let val: JsValue<'_> = obj.get("anchor").map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let read_num = |v: &JsValue<'_>, field: &str| -> Result<f32, String> {
        let raw = v
            .as_float()
            .or_else(|| v.as_int().map(f64::from))
            .ok_or_else(|| format!("TypeMismatch: expected number for '{field}'"))?;
        if !raw.is_finite() || !(-100_000.0..=100_000.0).contains(&raw) {
            return Err(format!("InvalidParams: '{field}' must be finite in [-100000, 100000]"));
        }
        Ok(raw as f32)
    };
    let rect = if let Some(arr) = val.as_array() {
        if arr.len() != 4 {
            return Err("InvalidParams: anchor must be a 4-tuple [x, y, w, h]".into());
        }
        let x = read_num(&arr.get::<JsValue<'_>>(0).map_err(|e| format!("JsError: {e}"))?, "anchor[0]")?;
        let y = read_num(&arr.get::<JsValue<'_>>(1).map_err(|e| format!("JsError: {e}"))?, "anchor[1]")?;
        let w = read_num(&arr.get::<JsValue<'_>>(2).map_err(|e| format!("JsError: {e}"))?, "anchor[2]")?;
        let h = read_num(&arr.get::<JsValue<'_>>(3).map_err(|e| format!("JsError: {e}"))?, "anchor[3]")?;
        [x, y, w, h]
    } else if let Some(aobj) = val.as_object() {
        let x = read_num(&aobj.get::<_, JsValue<'_>>("x").map_err(|e| format!("JsError: {e}"))?, "anchor.x")?;
        let y = read_num(&aobj.get::<_, JsValue<'_>>("y").map_err(|e| format!("JsError: {e}"))?, "anchor.y")?;
        let w = read_num(&aobj.get::<_, JsValue<'_>>("width").map_err(|e| format!("JsError: {e}"))?, "anchor.width")?;
        let h = read_num(&aobj.get::<_, JsValue<'_>>("height").map_err(|e| format!("JsError: {e}"))?, "anchor.height")?;
        [x, y, w, h]
    } else {
        return Err("TypeMismatch: anchor must be [x, y, w, h] or { x, y, width, height }".into());
    };
    if rect[2] < 0.0 || rect[3] < 0.0 {
        return Err("InvalidParams: anchor width and height must be non-negative".into());
    }
    Ok(Some(rect))
}

/// Installs the strictly validated global `__lim_ui_intents = { emit }` bridge
/// into QuickJS.
pub(crate) fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<UiIntentStore>>,
) -> rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    ns.set(
        "emit",
        Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>, intent_val: JsValue<'js>| -> rquickjs::Result<Object<'js>> {
                match parse_intent(&intent_val) {
                    Ok(intent) => {
                        let drawer_anchor = match &intent {
                            UiIntent::PlayerAction(PlayerActionOp::OpenDrawer { section })
                            | UiIntent::WatchAction(WatchActionOp::OpenDrawer { section }) => {
                                let anchor = intent_val
                                    .as_object()
                                    .and_then(|o| parse_optional_anchor(&o).ok().flatten());
                                Some((section.clone(), anchor))
                            }
                            _ => None,
                        };
                        let mut guard = store
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: UiIntentStore"))?;
                        guard.push(intent).map_err(|m| throw_js(&ctx, m))?;
                        if let Some((section, anchor)) = drawer_anchor {
                            guard.set_drawer_anchor(section, anchor);
                        }
                        let res = Object::new(ctx.clone())?;
                        res.set("ok", true)?;
                        Ok(res)
                    }
                    Err(ParseError::TooLong { field, max_chars }) => {
                        let res = Object::new(ctx.clone())?;
                        res.set("ok", false)?;
                        res.set("code", "TOO_LONG")?;
                        res.set("field", field)?;
                        res.set("maxChars", max_chars as u32)?;
                        Ok(res)
                    }
                    Err(ParseError::Fatal(msg)) => Err(throw_js(&ctx, msg)),
                }
            },
        )?,
    )?;

    ctx.globals().set("__lim_ui_intents", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};
    use lim_ui_core::UiEngine;
    use serde_json::json;

    fn setup_runtime() -> Result<(LimJsRuntime, Rc<RefCell<UiIntentStore>>)> {
        let handle = EngineHandle::new(UiEngine::new());
        let vm = LimJsRuntime::new(handle.clone())?;
        let store = Rc::new(RefCell::new(UiIntentStore::new()));
        {
            let _phase = handle.enter_phase(EnginePhase::Script)?;
            vm.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .map_err(|e| anyhow::anyhow!("install ui_intents failed: {e}"))?;
        }
        Ok((vm, store))
    }

    #[test]
    fn download_labels_are_bounded_text_only() -> Result<()> {
        let (vm, store) = setup_runtime()?;
        for args in [
            "op:'play', id:'a', title:'album', url:'file:///x'",
            "op:'play', id:'a', title:'a'.repeat(513)",
            "op:'playAll', titles:[['a',1]]",
            "op:'playAll', titles:[['a','title','extra']]",
            "op:'playAll', titles:new Array(1025)",
        ] {
            let code = format!("__lim_ui_intents.emit({{kind:'downloadAction',{args}}})");
            assert!(vm.eval::<()>(&code).is_err());
        }
        assert!(store.borrow().is_empty());
        vm.eval::<()>(
            "__lim_ui_intents.emit({kind:'downloadAction',op:'playAll',titles:[['a','part']]});",
        )?;
        assert_eq!(
            store.borrow_mut().take_all(),
            vec![UiIntent::DownloadAction(DownloadActionOp::PlayAll {
                titles: vec![("a".into(), "part".into())],
            })]
        );
        Ok(())
    }

    #[test]
    fn emits_valid_closed_enum_intents_and_drains_in_order() -> Result<()> {
        let (vm, store) = setup_runtime()?;

        let keys_json: String =
            vm.eval("JSON.stringify(Object.keys(globalThis.__lim_ui_intents))")?;
        assert_eq!(keys_json, r#"["emit"]"#);

        vm.eval::<()>(
            r#"
            __lim_ui_intents.emit({ kind: 'go', route: 'me' });
            __lim_ui_intents.emit({
                kind: 'go',
                route: 'space',
                params: { mid: 3546555555555555, tab: 'videos', standalone: true, extra: null },
            });
            __lim_ui_intents.emit({
                kind: 'replace',
                route: 'article',
                params: { dynamicId: '42' },
            });
            __lim_ui_intents.emit({ kind: 'back' });
            __lim_ui_intents.emit({ kind: 'refresh' });
            __lim_ui_intents.emit({ kind: 'run', command: 'history.articleNotice' });
            __lim_ui_intents.emit({ kind: 'run', command: 'ui.dismiss' });
            __lim_ui_intents.emit({ kind: 'run', command: 'ui.update.check' });
            __lim_ui_intents.emit({ kind: 'run', command: 'ui.append' });
            __lim_ui_intents.emit({ kind: 'run', command: 'player.toggle' });
            __lim_ui_intents.emit({ kind: 'menuSelect', index: 3 });
            __lim_ui_intents.emit({ kind: 'settingsUpdate', key: 'themeMode', value: 'dark' });
            __lim_ui_intents.emit({ kind: 'settingsUpdate', key: 'showDanmaku', value: true });
            __lim_ui_intents.emit({ kind: 'settingsUpdate', key: 'preferredLiveQuality', value: 20000 });
            __lim_ui_intents.emit({ kind: 'settingsAction', op: 'clearCache' });
            __lim_ui_intents.emit({ kind: 'settingsAction', op: 'addBlockKeyword', pattern: 'ads', isRegex: false });
            __lim_ui_intents.emit({ kind: 'settingsAction', op: 'copyDiagnostics', text: 'App v1.0' });
            __lim_ui_intents.emit({ kind: 'loginAction', op: 'pollQr' });
            __lim_ui_intents.emit({ kind: 'messageAction', op: 'control', itemId: 'msg-1', controlIndex: 1 });
            __lim_ui_intents.emit({ kind: 'downloadAction', op: 'setQuota', quotaGb: 5 });
            __lim_ui_intents.emit({ kind: 'downloadAction', op: 'removeBatch', ids: ['d1', 'd2'] });
            __lim_ui_intents.emit({ kind: 'extensionAction', op: 'panelSlider', id: 'demo.fx', hitIndex: 2, value: 0.75 });
            "#,
        )?;

        assert_eq!(store.borrow().len(), 22);
        let actions = store.borrow_mut().take_all();
        assert_eq!(store.borrow().len(), 0);
        assert!(store.borrow().is_empty());

        assert_eq!(
            actions,
            vec![
                UiIntent::Action(Action::Go(Route::new("me", JsonValue::Null))),
                UiIntent::Action(Action::Go(Route::new(
                    "space",
                    json!({
                        "mid": 3546555555555555_u64,
                        "tab": "videos",
                        "standalone": true,
                        "extra": null,
                    })
                ))),
                UiIntent::Action(Action::Replace(Route::new(
                    "dynamic",
                    json!({ "dynamicId": "42" })
                ))),
                UiIntent::Action(Action::Back),
                UiIntent::Action(Action::Refresh),
                UiIntent::Action(Action::Run("history.articleNotice", JsonValue::Null)),
                UiIntent::Action(Action::Run("ui.dismiss", JsonValue::Null)),
                UiIntent::Action(Action::Run("ui.update.check", JsonValue::Null)),
                UiIntent::Action(Action::Run("ui.append", JsonValue::Null)),
                UiIntent::Action(Action::Run("player.toggle", JsonValue::Null)),
                UiIntent::Action(Action::Run("ui.menu.select", json!(3))),
                UiIntent::Action(Action::Run(
                    "settings.update",
                    json!({ "themeMode": "dark" })
                )),
                UiIntent::Action(Action::Run(
                    "settings.update",
                    json!({ "showDanmaku": true })
                )),
                UiIntent::Action(Action::Run(
                    "settings.update",
                    json!({ "preferredLiveQuality": 20000 })
                )),
                UiIntent::SettingsAction(SettingsActionOp::ClearCache),
                UiIntent::SettingsAction(SettingsActionOp::AddBlockKeyword {
                    pattern: "ads".into(),
                    is_regex: false,
                }),
                UiIntent::SettingsAction(SettingsActionOp::CopyDiagnostics {
                    text: "App v1.0".into(),
                }),
                UiIntent::LoginAction(LoginActionOp::PollQr),
                UiIntent::MessageAction(MessageActionOp::Control {
                    item_id: "msg-1".into(),
                    control_index: 1,
                }),
                UiIntent::DownloadAction(DownloadActionOp::SetQuota { quota_gb: 5 }),
                UiIntent::DownloadAction(DownloadActionOp::RemoveBatch {
                    ids: vec!["d1".into(), "d2".into()],
                }),
                UiIntent::ExtensionAction(ExtensionActionOp::PanelSlider {
                    id: "demo.fx".into(),
                    hit_index: 2,
                    value: 0.75,
                    mount: None,
                    param_index: None,
                    revision: None,
                    drag_continue: false,
                }),
            ]
        );

        vm.eval::<()>("__lim_ui_intents.emit({ kind: 'back' });")?;
        assert_eq!(store.borrow().len(), 1);
        store.borrow_mut().clear();
        assert_eq!(store.borrow().len(), 0);
        Ok(())
    }

    #[test]
    fn rejects_unknown_routes_commands_kinds_removed_ui_ops_and_unsafe_params() -> Result<()> {
        let (vm, store) = setup_runtime()?;

        let rejected_cases = [
            ("__lim_ui_intents.emit(null)", "TypeMismatch"),
            ("__lim_ui_intents.emit(undefined)", "TypeMismatch"),
            ("__lim_ui_intents.emit([])", "TypeMismatch"),
            ("__lim_ui_intents.emit('go')", "TypeMismatch"),
            (
                "__lim_ui_intents.emit({ kind: 'play', videoId: 'BV1' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'paletteAction', op: 'executeCommand', command: 'settings.update', param: { enablePlayQueue: false } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'paletteAction', op: 'executeCommand', command: 'settings.update', param: { themeMode: 'neon' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'paletteAction', op: 'executeCommand', command: 'settings.update', param: { themeMode: 'dark', extra: true } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'unknown_route' })",
                "InvalidRoute",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', extra: 1 })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'run', command: 'settings.update' })",
                "InvalidCommand",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsAction', op: 'openSelectMenu', key: 'glassMode' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsAction', op: 'copyDiagnostics', text: 'http://127.0.0.1/secret' })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'searchAction', op: 'toggleFilters', open: true })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'searchAction', op: 'dismissSuggestions' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'searchAction', op: 'editDraft', text: 'abc' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'favoritesAction', op: 'openSortMenu' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'favoritesAction', op: 'setLocalQuery', query: 'x' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'historyAction', op: 'openCloudMenu' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'watchLaterAction', op: 'openCleanMenu' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsAction', op: 'importBackup', path: '/etc/passwd' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { path: '/etc/passwd' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { url: 'http://127.0.0.1:8080/media/x' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { token: 'abc' } })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { cookie: 'SESSDATA=1' } })",
                "InvalidParams",
            ),
        ];

        for (script, expected_err) in rejected_cases {
            let err = vm
                .eval::<()>(script)
                .expect_err(&format!("expected rejection for: {script}"))
                .to_string();
            assert!(
                err.contains(expected_err),
                "unexpected error for {script}: {err} (expected {expected_err})"
            );
        }
        assert_eq!(store.borrow().len(), 0);
        Ok(())
    }

    #[test]
    fn rejects_overflow_beyond_pending_intent_limit() -> Result<()> {
        let (vm, store) = setup_runtime()?;
        let fill = format!(
            "for (let i = 0; i < {MAX_PENDING_INTENTS}; i++) __lim_ui_intents.emit({{ kind: 'back' }});"
        );
        vm.eval::<()>(&fill)?;
        assert_eq!(store.borrow().len(), MAX_PENDING_INTENTS);
        assert!(
            vm.eval::<()>("__lim_ui_intents.emit({ kind: 'back' })")
                .is_err()
        );
        assert_eq!(store.borrow().len(), MAX_PENDING_INTENTS);
        Ok(())
    }

    #[test]
    fn accepts_and_validates_m3_feed_and_search_intents() -> Result<()> {
        let (vm, store) = setup_runtime()?;
        vm.eval::<()>(
            r#"
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'selectCategory', category: 'music' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'selectBoard', board: 'weekly' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'selectWeeklyIssue', weeklyNumber: 370, weeklyName: 'Issue 370' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'openVideo', index: 2 });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'queryCardFacts', videoId: 'BV123' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'queueNext', videoId: 'BV123' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'refresh' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'loadMore' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'syncQueryForSuggest', query: 'concert' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'submit', query: 'concert' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'selectTab', tab: 'user' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'applyFilter', key: 'order', value: 'click' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'toggleFollowUser', index: 0, mid: '10001', follow: true });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'cancel' });
            "#,
        )?;
        let drained = store.borrow_mut().take_all();
        assert_eq!(drained.len(), 14);
        assert!(matches!(
            &drained[4],
            UiIntent::FeedAction(FeedActionOp::CardMenu(CardMenuOp::QueryFacts { video_id })) if video_id == "BV123"
        ));
        assert!(matches!(
            &drained[8],
            UiIntent::SearchAction(SearchActionOp::SyncQueryForSuggest { query }) if query == "concert"
        ));
        assert!(matches!(
            &drained[9],
            UiIntent::SearchAction(SearchActionOp::Submit { query, accept_suggestion: false }) if query == "concert"
        ));
        Ok(())
    }

    #[test]
    fn panel_hit_requires_nonempty_mount_and_revision() -> Result<()> {
        let (vm, store) = setup_runtime()?;
        assert!(
            vm.eval::<()>(
                r#"__lim_ui_intents.emit({ kind: 'extensionAction', op: 'panelHit', id: 'ext.eq', hitIndex: 0 });"#
            )
            .is_err()
        );
        assert!(
            vm.eval::<()>(
                r#"__lim_ui_intents.emit({ kind: 'extensionAction', op: 'panelHit', id: 'ext.eq', hitIndex: 0, mount: 'm1' });"#
            )
            .is_err()
        );
        assert!(
            vm.eval::<()>(
                r#"__lim_ui_intents.emit({ kind: 'extensionAction', op: 'panelHit', id: 'ext.eq', hitIndex: 0, revision: 1 });"#
            )
            .is_err()
        );
        vm.eval::<()>(
            r#"__lim_ui_intents.emit({ kind: 'extensionAction', op: 'panelHit', id: 'ext.eq', hitIndex: 1, mount: 'm1', revision: 2 });"#,
        )?;
        let drained = store.borrow_mut().take_all();
        assert_eq!(
            drained,
            vec![UiIntent::ExtensionAction(ExtensionActionOp::PanelHit {
                id: "ext.eq".into(),
                hit_index: 1,
                mount: "m1".into(),
                revision: 2,
            })]
        );
        Ok(())
    }

    #[test]
    fn accepts_and_validates_library_intents() -> Result<()> {
        let (vm, store) = setup_runtime()?;
        vm.eval::<()>(
            r#"
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'switchTopTab', tab: 'cloud' });
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'selectFolder', scope: 'local', folderId: 'root', replace: true });
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'pickerToggle', id: 'folder-1' });
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'selectPgcTarget', tab: 'timeline', timelineType: 4, date: '12-04' });
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'setPgcFollowStatus', seasonId: '28220', status: 2 });
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'unfollowSeason', seasonId: '28220' });
            __lim_ui_intents.emit({ kind: 'historyAction', op: 'switchTab', tab: 'cloud' });
            __lim_ui_intents.emit({ kind: 'historyAction', op: 'selectBusiness', business: 'pgc' });
            __lim_ui_intents.emit({ kind: 'historyAction', op: 'setCloudPaused', paused: true });
            __lim_ui_intents.emit({ kind: 'historyAction', op: 'clearCloudHistory' });
            __lim_ui_intents.emit({ kind: 'watchLaterAction', op: 'setFilter', pending: true });
            __lim_ui_intents.emit({ kind: 'watchLaterAction', op: 'clearViewed' });
            __lim_ui_intents.emit({ kind: 'watchLaterAction', op: 'clearAll' });
            __lim_ui_intents.emit({ kind: 'retry', phase: 'append' });
            "#,
        )?;
        let drained = store.borrow_mut().take_all();
        assert_eq!(drained.len(), 14);
        assert!(matches!(
            &drained[4],
            UiIntent::FavoritesAction(FavoritesActionOp::SetPgcFollowStatus {
                season_id: 28220,
                status: 2
            })
        ));
        assert!(matches!(
            &drained[8],
            UiIntent::HistoryAction(HistoryActionOp::SetCloudPaused { paused: true })
        ));
        assert!(matches!(
            &drained[11],
            UiIntent::WatchLaterAction(WatchLaterActionOp::ClearViewed)
        ));
        Ok(())
    }

    #[test]
    fn unicode_char_limits_accept_120_cjk_chars_and_gracefully_return_too_long_without_throwing()
    -> Result<()> {
        let (vm, store) = setup_runtime()?;

        let ok_results: String = vm.eval(
            r#"
            const q120 = '\u55b5'.repeat(120);
            const results = [
                __lim_ui_intents.emit({ kind: 'searchAction', op: 'syncQueryForSuggest', query: q120 }),
                __lim_ui_intents.emit({ kind: 'searchAction', op: 'submit', query: q120 }),
                __lim_ui_intents.emit({ kind: 'searchAction', op: 'selectKeyword', keyword: q120 }),
                __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'setCloudKeyword', keyword: q120 }),
                __lim_ui_intents.emit({ kind: 'historyAction', op: 'setQuery', query: q120 }),
                __lim_ui_intents.emit({ kind: 'feedAction', op: 'selectWeeklyIssue', weeklyNumber: 42, weeklyName: q120 }),
                __lim_ui_intents.emit({ kind: 'settingsAction', op: 'addBlockKeyword', pattern: q120, isRegex: false }),
            ];
            JSON.stringify(results);
            "#,
        )?;
        let parsed: Vec<JsonValue> = serde_json::from_str(&ok_results)?;
        assert_eq!(parsed.len(), 7);
        assert!(parsed.iter().all(|r| r == &json!({ "ok": true })));

        let expected = "\u{55b5}".repeat(120);
        assert_eq!(expected.len(), 360);
        let drained = store.borrow_mut().take_all();
        assert_eq!(drained.len(), 7);
        assert_eq!(
            drained[0],
            UiIntent::SearchAction(SearchActionOp::SyncQueryForSuggest {
                query: expected.clone(),
            })
        );
        assert_eq!(
            drained[6],
            UiIntent::SettingsAction(SettingsActionOp::AddBlockKeyword {
                pattern: expected,
                is_regex: false,
            })
        );

        let err_results: String = vm.eval(
            r#"
            const q600 = '\u97f3'.repeat(600);
            const q1100 = '\u4e50'.repeat(1100);
            const q300 = '\u5c4f'.repeat(300);
            JSON.stringify([
                __lim_ui_intents.emit({ kind: 'searchAction', op: 'selectKeyword', keyword: q600 }),
                __lim_ui_intents.emit({ kind: 'searchAction', op: 'syncQueryForSuggest', query: q1100 }),
                __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'setCloudKeyword', keyword: q600 }),
                __lim_ui_intents.emit({ kind: 'historyAction', op: 'setQuery', query: q600 }),
                __lim_ui_intents.emit({ kind: 'feedAction', op: 'selectWeeklyIssue', weeklyNumber: 9, weeklyName: q600 }),
                __lim_ui_intents.emit({ kind: 'settingsAction', op: 'addBlockKeyword', pattern: q300, isRegex: false }),
            ]);
            "#,
        )?;
        let too_long: Vec<JsonValue> = serde_json::from_str(&err_results)?;
        assert_eq!(
            too_long,
            vec![
                json!({ "ok": false, "code": "TOO_LONG", "field": "keyword", "maxChars": 512 }),
                json!({ "ok": false, "code": "TOO_LONG", "field": "query", "maxChars": 1024 }),
                json!({ "ok": false, "code": "TOO_LONG", "field": "keyword", "maxChars": 512 }),
                json!({ "ok": false, "code": "TOO_LONG", "field": "query", "maxChars": 512 }),
                json!({ "ok": false, "code": "TOO_LONG", "field": "weeklyName", "maxChars": 512 }),
                json!({ "ok": false, "code": "TOO_LONG", "field": "pattern", "maxChars": 256 }),
            ]
        );
        assert!(store.borrow().is_empty());

        let boundary_ok: String = vm.eval(
            r#"
            JSON.stringify([
                __lim_ui_intents.emit({ kind: 'searchAction', op: 'submit', query: '\u6c49'.repeat(1024) }),
                __lim_ui_intents.emit({ kind: 'historyAction', op: 'setQuery', query: '\u6c49'.repeat(512) }),
                __lim_ui_intents.emit({ kind: 'settingsAction', op: 'addBlockKeyword', pattern: '\u6c49'.repeat(256), isRegex: true }),
            ]);
            "#,
        )?;
        let boundary_parsed: Vec<JsonValue> = serde_json::from_str(&boundary_ok)?;
        assert!(boundary_parsed.iter().all(|r| r == &json!({ "ok": true })));
        assert_eq!(store.borrow_mut().take_all().len(), 3);
        Ok(())
    }

    #[test]
    fn requires_stable_identity_fields_and_rejects_missing_or_empty_ids() -> Result<()> {
        let (vm, store) = setup_runtime()?;

        vm.eval::<()>(
            r#"
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'removeVideo', id: 'BV1FAV0002' });
            __lim_ui_intents.emit({ kind: 'favoritesAction', op: 'pickerToggle', id: 'folder-99' });
            __lim_ui_intents.emit({ kind: 'historyAction', op: 'removeItem', id: 'BV1HIST001' });
            __lim_ui_intents.emit({ kind: 'watchLaterAction', op: 'removeItem', id: 'BV1LATER03' });
            __lim_ui_intents.emit({ kind: 'messageAction', op: 'control', itemId: 'msg-8842', controlIndex: 0 });
            __lim_ui_intents.emit({ kind: 'extensionAction', op: 'setParam', id: 'demo.eq', paramId: 'gain', value: 0.5 });
            __lim_ui_intents.emit({ kind: 'extensionAction', op: 'setPreset', id: 'demo.eq', presetLabel: 'VocalBoost' });
            "#,
        )?;

        let drained = store.borrow_mut().take_all();
        assert_eq!(drained.len(), 7);

        let rejected = [
            (
                "__lim_ui_intents.emit({ kind: 'favoritesAction', op: 'removeVideo' })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'favoritesAction', op: 'removeVideo', id: '' })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'favoritesAction', op: 'pickerToggle', id: '   ' })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'historyAction', op: 'removeItem' })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'watchLaterAction', op: 'removeItem', id: '' })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'messageAction', op: 'control', controlIndex: 0 })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'extensionAction', op: 'setParam', id: 'a', value: 0.5 })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'extensionAction', op: 'setPreset', id: 'a' })",
                "TypeMismatch",
            ),
        ];
        for (script, expected_err) in rejected {
            let err = vm
                .eval::<()>(script)
                .expect_err(&format!("expected rejection for: {script}"))
                .to_string();
            assert!(
                err.contains(expected_err),
                "unexpected error for {script}: {err} (expected {expected_err})"
            );
        }
        assert!(store.borrow().is_empty());
        Ok(())
    }
}
