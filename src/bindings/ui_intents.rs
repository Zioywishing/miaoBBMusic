//! Closed-enum UI intent queue bridging TS Signals event handlers back to
//! `crate::model::Action` (and host-resolved M2 page operations) without
//! exposing any generic host dispatch method, raw paths, URLs, or credentials.

#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc};

use lim_rquickjs::rquickjs::{self, Ctx, Exception, Function, Object, Value as JsValue};
use serde_json::{Map, Number, Value as JsonValue, json};

use crate::model::{Action, Route};

const MAX_PENDING_INTENTS: usize = 64;
const MAX_PARAMS_FIELDS: usize = 16;
const MAX_PARAM_KEY_LEN: usize = 32;
const MAX_PARAM_STRING_BYTES: usize = 1024;
const MAX_SHORT_ID_LEN: usize = 128;
const MAX_BATCH_IDS: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SettingsActionOp {
    Logout,
    ClearCache,
    ImportBackup,
    ExportBackup,
    CopyDiagnostics,
    AddBlockUp { mid: Option<String> },
    AddBlockKeyword { pattern: String, is_regex: bool },
    RemoveBlockKeyword { id: String },
    RemoveBlockUp { mid: String },
    OpenSelectMenu { key: &'static str },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LoginActionOp {
    StartQr,
    PollQr,
    Logout,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MessageActionOp {
    Body { index: usize },
    Actor { index: usize },
    Cover { index: usize },
    Control { index: usize, control_index: usize },
    DismissNotice,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DownloadActionOp {
    Play { id: String },
    Detail { id: String },
    Pause { id: String },
    Resume { id: String },
    Cancel { id: String },
    Remove { id: String },
    RemoveBatch { ids: Vec<String> },
    ClearAll,
    PlayAll,
    SetQuota { quota_gb: u64 },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExtensionActionOp {
    Import,
    Refresh,
    Install,
    Defer,
    Discard,
    Enable { id: String },
    Disable { id: String },
    ModelCancel { id: String },
    Remove { id: String },
    Rollback { id: String },
    Reload { id: String },
    Cancel { id: String },
    OpenGraphMenu { id: String },
    ModelSelect { id: String, model: String },
    ModelRemove { id: String, model: String },
    ModelImport { id: String, model: String },
    Move { id: String, delta: i32 },
    SetParam { id: String, index: usize, value: f32 },
    SetPreset { id: String, preset_index: usize },
    RunTask { id: String, task_id: String },
    ControllerAction { id: String, action_key: String },
    ControllerJob { id: String, cancel: bool },
    GraphPreset { id: String, preset: String },
    PanelHit { id: String, hit_index: usize },
    PanelSlider { id: String, hit_index: usize, value: f32 },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FeedActionOp {
    OpenVideo { index: usize },
    OpenAuthor { mid: String },
    OpenTileMenu { index: usize, anchor: [f32; 4] },
    SelectCategory { category: String },
    SelectBoard { board: String },
    OpenWeeklyMenu { anchor: Option<[f32; 4]> },
    SelectWeeklyIssue { weekly_number: u32, weekly_name: String },
    PlayChart,
    LoadMore,
    Refresh,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SearchActionOp {
    Focus,
    Blur,
    Cancel,
    Submit,
    ClearInput,
    EditDraft { text: String },
    SelectTab { tab: &'static str },
    ToggleFilters { open: bool },
    ApplyFilter { key: &'static str, value: JsonValue },
    ResetFilters,
    SelectKeyword { keyword: String },
    RemoveHistory { keyword: String },
    ClearHistory,
    DismissSuggestions,
    OpenDirectJump,
    EditLinkQuery,
    SearchAsKeyword,
    OpenResult { index: usize },
    OpenResultAuthor { mid: String },
    OpenResultMenu { index: usize, anchor: [f32; 4] },
    ToggleFollowUser { index: usize, mid: String, follow: bool },
    LoadMore,
}

/// Strictly validated closed-enum UI intent emitted from TS Signals widgets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum UiIntent {
    Action(Action),
    SettingsAction(SettingsActionOp),
    LoginAction(LoginActionOp),
    MessageAction(MessageActionOp),
    DownloadAction(DownloadActionOp),
    ExtensionAction(ExtensionActionOp),
    FeedAction(FeedActionOp),
    SearchAction(SearchActionOp),
}

/// Bounded owner-thread queue of validated UI navigation and whitelisted
/// command intents emitted by TS Signals widgets.
#[derive(Default)]
pub(crate) struct UiIntentStore {
    pending: Vec<UiIntent>,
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

    /// Drops all pending intents (e.g. during teardown or unmount).
    pub(crate) fn clear(&mut self) {
        self.pending.clear();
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

fn allowed_select_setting_key(key: &str) -> Option<&'static str> {
    match key {
        "glassMode" => Some("glassMode"),
        "preferredVideoQualityWifi" => Some("preferredVideoQualityWifi"),
        "preferredVideoQualityCellular" => Some("preferredVideoQualityCellular"),
        "preferredAudioQuality" => Some("preferredAudioQuality"),
        "preferredLiveQuality" => Some("preferredLiveQuality"),
        _ => None,
    }
}

fn validate_setting_update(key: &str, val: &JsValue<'_>) -> Result<(&'static str, JsonValue), String> {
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
    if text.is_empty() {
        return Err(format!("InvalidParams: '{field}' must not be empty"));
    }
    Ok(text)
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

fn parse_anchor_tuple(val: &JsValue<'_>, field: &str) -> Result<[f32; 4], String> {
    let Some(arr) = val.as_array() else {
        return Err(format!(
            "TypeMismatch: '{field}' must be a 4-number tuple, got {:?}",
            val.type_of()
        ));
    };
    if arr.len() != 4 {
        return Err(format!("InvalidParams: '{field}' must have 4 elements"));
    }
    let mut out = [0.0_f32; 4];
    for (idx, slot) in out.iter_mut().enumerate() {
        let item: JsValue<'_> = arr.get(idx).map_err(|e| format!("JsError: {e}"))?;
        let num = item
            .as_float()
            .or_else(|| item.as_int().map(f64::from))
            .ok_or_else(|| {
                format!(
                    "TypeMismatch: '{field}[{idx}]' must be a number, got {:?}",
                    item.type_of()
                )
            })?;
        if !num.is_finite() || num.abs() > 100_000.0 {
            return Err(format!("InvalidParams: '{field}[{idx}]' out of range"));
        }
        *slot = num as f32;
    }
    Ok(out)
}

fn parse_opt_anchor_tuple(obj: &Object<'_>, field: &str) -> Result<Option<[f32; 4]>, String> {
    let val: JsValue<'_> = obj.get(field).map_err(|e| format!("JsError: {e}"))?;
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    parse_anchor_tuple(&val, field).map(Some)
}

fn req_token_str(obj: &Object<'_>, field: &str, max_bytes: usize) -> Result<String, String> {
    let text = req_nonempty_str(obj, field, max_bytes)?;
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!("InvalidParams: '{field}' contains invalid characters"));
    }
    Ok(text)
}

fn parse_feed_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "openVideo" => {
            check_allowed_keys(obj, "feedAction.openVideo", &["kind", "op", "index"])?;
            let index = req_usize(obj, "index", 20_000)?;
            Ok(UiIntent::FeedAction(FeedActionOp::OpenVideo { index }))
        }
        "openAuthor" => {
            check_allowed_keys(obj, "feedAction.openAuthor", &["kind", "op", "mid"])?;
            let mid = req_nonempty_str(obj, "mid", 32)?;
            if !mid.trim().bytes().all(|b| b.is_ascii_digit()) {
                return Err("InvalidParams: mid must be decimal digits".into());
            }
            Ok(UiIntent::FeedAction(FeedActionOp::OpenAuthor { mid }))
        }
        "openTileMenu" => {
            check_allowed_keys(
                obj,
                "feedAction.openTileMenu",
                &["kind", "op", "index", "anchor"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let anchor_val: JsValue<'_> =
                obj.get("anchor").map_err(|e| format!("JsError: {e}"))?;
            let anchor = parse_anchor_tuple(&anchor_val, "anchor")?;
            Ok(UiIntent::FeedAction(FeedActionOp::OpenTileMenu {
                index,
                anchor,
            }))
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
        "openWeeklyMenu" => {
            check_allowed_keys(
                obj,
                "feedAction.openWeeklyMenu",
                &["kind", "op", "anchor"],
            )?;
            let anchor = parse_opt_anchor_tuple(obj, "anchor")?;
            Ok(UiIntent::FeedAction(FeedActionOp::OpenWeeklyMenu {
                anchor,
            }))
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
            let weekly_number = parse_nonneg_u64(&num_val, "weeklyNumber", u64::from(u32::MAX))? as u32;
            let name_val: JsValue<'_> = obj
                .get("weeklyName")
                .map_err(|e| format!("JsError: {e}"))?;
            let weekly_name = req_str_val(&name_val, "weeklyName", 256)?;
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
        other => Err(format!("InvalidIntent: unsupported feedAction op '{other}'")),
    }
}

fn parse_search_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "focus" | "blur" | "cancel" | "submit" | "clearInput" | "resetFilters"
        | "clearHistory" | "dismissSuggestions" | "openDirectJump" | "editLinkQuery"
        | "searchAsKeyword" | "loadMore" => {
            check_allowed_keys(obj, "searchAction.simple", &["kind", "op"])?;
            let parsed = match op.as_str() {
                "focus" => SearchActionOp::Focus,
                "blur" => SearchActionOp::Blur,
                "cancel" => SearchActionOp::Cancel,
                "submit" => SearchActionOp::Submit,
                "clearInput" => SearchActionOp::ClearInput,
                "resetFilters" => SearchActionOp::ResetFilters,
                "clearHistory" => SearchActionOp::ClearHistory,
                "dismissSuggestions" => SearchActionOp::DismissSuggestions,
                "openDirectJump" => SearchActionOp::OpenDirectJump,
                "editLinkQuery" => SearchActionOp::EditLinkQuery,
                "searchAsKeyword" => SearchActionOp::SearchAsKeyword,
                "loadMore" => SearchActionOp::LoadMore,
                _ => unreachable!(),
            };
            Ok(UiIntent::SearchAction(parsed))
        }
        "editDraft" => {
            check_allowed_keys(obj, "searchAction.editDraft", &["kind", "op", "text"])?;
            let text_val: JsValue<'_> = obj.get("text").map_err(|e| format!("JsError: {e}"))?;
            let text = req_str_val(&text_val, "text", 2048)?;
            Ok(UiIntent::SearchAction(SearchActionOp::EditDraft { text }))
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
                other => return Err(format!("InvalidParams: unsupported search tab '{other}'")),
            };
            Ok(UiIntent::SearchAction(SearchActionOp::SelectTab { tab }))
        }
        "toggleFilters" => {
            check_allowed_keys(
                obj,
                "searchAction.toggleFilters",
                &["kind", "op", "open"],
            )?;
            let open = req_bool(obj, "open")?;
            Ok(UiIntent::SearchAction(SearchActionOp::ToggleFilters {
                open,
            }))
        }
        "applyFilter" => {
            check_allowed_keys(
                obj,
                "searchAction.applyFilter",
                &["kind", "op", "key", "value"],
            )?;
            let raw_key = req_nonempty_str(obj, "key", 32)?;
            let val: JsValue<'_> = obj.get("value").map_err(|e| format!("JsError: {e}"))?;
            let (key, value) = match raw_key.as_str() {
                "order" => {
                    let s = req_str_val(&val, "value", 32)?;
                    if !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                        return Err("InvalidParams: invalid order value".into());
                    }
                    ("order", JsonValue::String(s))
                }
                "pubtimeRange" => {
                    let s = req_str_val(&val, "value", 32)?;
                    if !matches!(s.as_str(), "all" | "1d" | "7d" | "180d") {
                        return Err(format!("InvalidParams: invalid pubtimeRange '{s}'"));
                    }
                    ("pubtimeRange", JsonValue::String(s))
                }
                "duration" | "tid" | "userType" => {
                    let canonical = match raw_key.as_str() {
                        "duration" => "duration",
                        "tid" => "tid",
                        "userType" => "userType",
                        _ => unreachable!(),
                    };
                    let n = if let Some(s) = val.as_string() {
                        let txt = s.to_string().map_err(|e| format!("JsError: {e}"))?;
                        txt.trim()
                            .parse::<u64>()
                            .map_err(|_| format!("InvalidParams: '{canonical}' must be uint"))?
                    } else {
                        parse_nonneg_u64(&val, "value", 10_000)?
                    };
                    if n > 10_000 {
                        return Err(format!("InvalidParams: '{canonical}' out of range"));
                    }
                    (canonical, JsonValue::Number(Number::from(n)))
                }
                other => {
                    return Err(format!(
                        "InvalidParams: search filter key '{other}' is not whitelisted"
                    ));
                }
            };
            Ok(UiIntent::SearchAction(SearchActionOp::ApplyFilter {
                key,
                value,
            }))
        }
        "selectKeyword" | "removeHistory" => {
            check_allowed_keys(
                obj,
                "searchAction.keyword",
                &["kind", "op", "keyword"],
            )?;
            let keyword = req_nonempty_str(obj, "keyword", 512)?;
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
            check_allowed_keys(
                obj,
                "searchAction.openResultAuthor",
                &["kind", "op", "mid"],
            )?;
            let mid = req_nonempty_str(obj, "mid", 32)?;
            if !mid.trim().bytes().all(|b| b.is_ascii_digit()) {
                return Err("InvalidParams: mid must be decimal digits".into());
            }
            Ok(UiIntent::SearchAction(SearchActionOp::OpenResultAuthor {
                mid,
            }))
        }
        "openResultMenu" => {
            check_allowed_keys(
                obj,
                "searchAction.openResultMenu",
                &["kind", "op", "index", "anchor"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let anchor_val: JsValue<'_> =
                obj.get("anchor").map_err(|e| format!("JsError: {e}"))?;
            let anchor = parse_anchor_tuple(&anchor_val, "anchor")?;
            Ok(UiIntent::SearchAction(SearchActionOp::OpenResultMenu {
                index,
                anchor,
            }))
        }
        "toggleFollowUser" => {
            check_allowed_keys(
                obj,
                "searchAction.toggleFollowUser",
                &["kind", "op", "index", "mid", "follow"],
            )?;
            let index = req_usize(obj, "index", 20_000)?;
            let mid = req_nonempty_str(obj, "mid", 32)?;
            if !mid.trim().bytes().all(|b| b.is_ascii_digit()) {
                return Err("InvalidParams: mid must be decimal digits".into());
            }
            let follow = req_bool(obj, "follow")?;
            Ok(UiIntent::SearchAction(SearchActionOp::ToggleFollowUser {
                index,
                mid,
                follow,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported searchAction op '{other}'")),
    }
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
        if text.len() > MAX_PARAM_STRING_BYTES {
            return Err(format!(
                "InvalidParams: string param '{key}' exceeds {MAX_PARAM_STRING_BYTES} bytes"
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

fn parse_settings_action(obj: &Object<'_>) -> Result<UiIntent, String> {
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
            check_allowed_keys(obj, "settingsAction.copyDiagnostics", &["kind", "op"])?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::CopyDiagnostics))
        }
        "addBlockUp" => {
            check_allowed_keys(obj, "settingsAction.addBlockUp", &["kind", "op", "mid"])?;
            let mid_val: JsValue<'_> = obj.get("mid").map_err(|e| format!("JsError: {e}"))?;
            let mid = if mid_val.is_undefined() || mid_val.is_null() {
                None
            } else {
                let text = req_str_val(&mid_val, "mid", 32)?;
                let trimmed = text.trim();
                if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("InvalidParams: mid must be decimal digits".into());
                }
                Some(trimmed.to_owned())
            };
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
            let pattern = req_nonempty_str(obj, "pattern", 512)?;
            let is_regex = req_bool(obj, "isRegex")?;
            Ok(UiIntent::SettingsAction(
                SettingsActionOp::AddBlockKeyword { pattern, is_regex },
            ))
        }
        "removeBlockKeyword" => {
            check_allowed_keys(obj, "settingsAction.removeBlockKeyword", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            Ok(UiIntent::SettingsAction(
                SettingsActionOp::RemoveBlockKeyword { id },
            ))
        }
        "removeBlockUp" => {
            check_allowed_keys(obj, "settingsAction.removeBlockUp", &["kind", "op", "mid"])?;
            let mid = req_nonempty_str(obj, "mid", 32)?;
            Ok(UiIntent::SettingsAction(SettingsActionOp::RemoveBlockUp {
                mid,
            }))
        }
        "openSelectMenu" => {
            check_allowed_keys(
                obj,
                "settingsAction.openSelectMenu",
                &["kind", "op", "key"],
            )?;
            let raw_key = req_nonempty_str(obj, "key", 48)?;
            let Some(key) = allowed_select_setting_key(&raw_key) else {
                return Err(format!(
                    "InvalidParams: select key '{raw_key}' is not whitelisted"
                ));
            };
            Ok(UiIntent::SettingsAction(SettingsActionOp::OpenSelectMenu {
                key,
            }))
        }
        other => Err(format!("InvalidIntent: unsupported settingsAction op '{other}'")),
    }
}

fn parse_login_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    check_allowed_keys(obj, "loginAction", &["kind", "op"])?;
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "startQr" => Ok(UiIntent::LoginAction(LoginActionOp::StartQr)),
        "pollQr" => Ok(UiIntent::LoginAction(LoginActionOp::PollQr)),
        "logout" => Ok(UiIntent::LoginAction(LoginActionOp::Logout)),
        other => Err(format!("InvalidIntent: unsupported loginAction op '{other}'")),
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
                &["kind", "op", "index", "controlIndex"],
            )?;
            let index = req_usize(obj, "index", 10_000)?;
            let control_index = req_usize(obj, "controlIndex", 16)?;
            Ok(UiIntent::MessageAction(MessageActionOp::Control {
                index,
                control_index,
            }))
        }
        "dismissNotice" => {
            check_allowed_keys(obj, "messageAction.dismissNotice", &["kind", "op"])?;
            Ok(UiIntent::MessageAction(MessageActionOp::DismissNotice))
        }
        other => Err(format!("InvalidIntent: unsupported messageAction op '{other}'")),
    }
}

fn parse_download_action(obj: &Object<'_>) -> Result<UiIntent, String> {
    let op = req_nonempty_str(obj, "op", 32)?;
    match op.as_str() {
        "play" | "detail" | "pause" | "resume" | "cancel" | "remove" => {
            check_allowed_keys(obj, "downloadAction.item", &["kind", "op", "id"])?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let action = match op.as_str() {
                "play" => DownloadActionOp::Play { id },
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
            check_allowed_keys(obj, "downloadAction.playAll", &["kind", "op"])?;
            Ok(UiIntent::DownloadAction(DownloadActionOp::PlayAll))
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
        other => Err(format!("InvalidIntent: unsupported downloadAction op '{other}'")),
    }
}

fn parse_extension_action(obj: &Object<'_>) -> Result<UiIntent, String> {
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
        "enable" | "disable" | "modelCancel" | "remove" | "rollback" | "reload" | "cancel"
        | "openGraphMenu" => {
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
                "openGraphMenu" => ExtensionActionOp::OpenGraphMenu { id },
                _ => unreachable!(),
            };
            Ok(UiIntent::ExtensionAction(action))
        }
        "modelSelect" | "modelRemove" | "modelImport" => {
            check_allowed_keys(
                obj,
                "extensionAction.model",
                &["kind", "op", "id", "model"],
            )?;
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
                &["kind", "op", "id", "index", "value"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let index = req_usize(obj, "index", 256)?;
            let value = req_unit_f32(obj, "value")?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::SetParam {
                id,
                index,
                value,
            }))
        }
        "setPreset" => {
            check_allowed_keys(
                obj,
                "extensionAction.setPreset",
                &["kind", "op", "id", "presetIndex"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let preset_index = req_usize(obj, "presetIndex", 128)?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::SetPreset {
                id,
                preset_index,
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
        "panelHit" => {
            check_allowed_keys(
                obj,
                "extensionAction.panelHit",
                &["kind", "op", "id", "hitIndex"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let hit_index = req_usize(obj, "hitIndex", 64)?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::PanelHit {
                id,
                hit_index,
            }))
        }
        "panelSlider" => {
            check_allowed_keys(
                obj,
                "extensionAction.panelSlider",
                &["kind", "op", "id", "hitIndex", "value"],
            )?;
            let id = req_nonempty_str(obj, "id", MAX_SHORT_ID_LEN)?;
            let hit_index = req_usize(obj, "hitIndex", 64)?;
            let value = req_unit_f32(obj, "value")?;
            Ok(UiIntent::ExtensionAction(ExtensionActionOp::PanelSlider {
                id,
                hit_index,
                value,
            }))
        }
        other => Err(format!(
            "InvalidIntent: unsupported extensionAction op '{other}'"
        )),
    }
}

fn parse_intent(val: &JsValue<'_>) -> Result<UiIntent, String> {
    if val.is_null() || val.is_undefined() || val.is_array() || val.is_function() {
        return Err(format!(
            "TypeMismatch: intent must be an object, got {:?}",
            val.type_of()
        ));
    }
    let Some(obj) = val.as_object() else {
        return Err(format!(
            "TypeMismatch: intent must be an object, got {:?}",
            val.type_of()
        ));
    };

    let kind_val: JsValue<'_> = obj.get("kind").map_err(|e| format!("JsError: {e}"))?;
    let Some(kind_js) = kind_val.as_string() else {
        return Err(format!(
            "TypeMismatch: intent.kind must be a string, got {:?}",
            kind_val.type_of()
        ));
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
                ));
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
        "run" => {
            check_allowed_keys(obj, "run", &["kind", "command"])?;
            let cmd_val: JsValue<'_> = obj.get("command").map_err(|e| format!("JsError: {e}"))?;
            let Some(cmd_js) = cmd_val.as_string() else {
                return Err(format!(
                    "TypeMismatch: intent.command must be a string, got {:?}",
                    cmd_val.type_of()
                ));
            };
            let cmd_str = cmd_js.to_string().map_err(|e| format!("JsError: {e}"))?;
            let Some(whitelisted) = allowed_command(&cmd_str) else {
                return Err(format!(
                    "InvalidCommand: command '{cmd_str}' is not whitelisted"
                ));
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
        "loginAction" => parse_login_action(obj),
        "messageAction" => parse_message_action(obj),
        "downloadAction" => parse_download_action(obj),
        "extensionAction" => parse_extension_action(obj),
        "feedAction" => parse_feed_action(obj),
        "searchAction" => parse_search_action(obj),
        _ => Err(format!("InvalidIntent: unsupported intent kind '{kind}'")),
    }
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
            move |ctx: Ctx<'js>, intent_val: JsValue<'js>| -> rquickjs::Result<()> {
                let intent = parse_intent(&intent_val).map_err(|m| throw_js(&ctx, m))?;
                let mut guard = store
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: UiIntentStore"))?;
                guard.push(intent).map_err(|m| throw_js(&ctx, m))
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
            __lim_ui_intents.emit({ kind: 'settingsAction', op: 'addBlockKeyword', pattern: '广告', isRegex: false });
            __lim_ui_intents.emit({ kind: 'loginAction', op: 'pollQr' });
            __lim_ui_intents.emit({ kind: 'messageAction', op: 'control', index: 0, controlIndex: 1 });
            __lim_ui_intents.emit({ kind: 'downloadAction', op: 'setQuota', quotaGb: 5 });
            __lim_ui_intents.emit({ kind: 'downloadAction', op: 'removeBatch', ids: ['d1', 'd2'] });
            __lim_ui_intents.emit({ kind: 'extensionAction', op: 'panelSlider', id: 'demo.fx', hitIndex: 2, value: 0.75 });
            "#,
        )?;

        assert_eq!(store.borrow().len(), 21);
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
                UiIntent::Action(Action::Run("settings.update", json!({ "themeMode": "dark" }))),
                UiIntent::Action(Action::Run("settings.update", json!({ "showDanmaku": true }))),
                UiIntent::Action(Action::Run(
                    "settings.update",
                    json!({ "preferredLiveQuality": 20000 })
                )),
                UiIntent::SettingsAction(SettingsActionOp::ClearCache),
                UiIntent::SettingsAction(SettingsActionOp::AddBlockKeyword {
                    pattern: "广告".into(),
                    is_regex: false,
                }),
                UiIntent::LoginAction(LoginActionOp::PollQr),
                UiIntent::MessageAction(MessageActionOp::Control {
                    index: 0,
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
    fn rejects_unknown_routes_commands_kinds_and_unsafe_params() -> Result<()> {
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
                "__lim_ui_intents.emit({ kind: 'go', route: 'unknown_route' })",
                "InvalidRoute",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'replace', route: '../secret' })",
                "InvalidRoute",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'back', route: 'me' })",
                "InvalidIntent",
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
                "__lim_ui_intents.emit({ kind: 'run', command: 'ui.menu.select' })",
                "InvalidCommand",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: -1 })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: 1.5 })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: '0' })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'menuSelect', index: 0, extra: 1 })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsUpdate', key: 'secretKey', value: true })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsUpdate', key: 'themeMode', value: 'neon' })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsUpdate', key: 'showDanmaku', value: 'yes' })",
                "TypeMismatch",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'settingsAction', op: 'importBackup', path: '/etc/passwd' })",
                "InvalidIntent",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'downloadAction', op: 'setQuota', quotaGb: 99 })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'downloadAction', op: 'removeBatch', ids: [] })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'extensionAction', op: 'setParam', id: 'a', index: 0, value: 1.5 })",
                "InvalidParams",
            ),
            (
                "__lim_ui_intents.emit({ kind: 'extensionAction', op: 'move', id: 'a', delta: 2 })",
                "InvalidParams",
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
            (
                "__lim_ui_intents.emit({ kind: 'go', route: 'me', params: { headers: 'x' } })",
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
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'selectWeeklyIssue', weeklyNumber: 370, weeklyName: '第 370 期' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'openVideo', index: 2 });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'openTileMenu', index: 1, anchor: [10, 20, 100, 60] });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'refresh' });
            __lim_ui_intents.emit({ kind: 'feedAction', op: 'loadMore' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'submit' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'selectTab', tab: 'user' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'toggleFilters', open: true });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'applyFilter', key: 'order', value: 'click' });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'toggleFollowUser', index: 0, mid: '10001', follow: true });
            __lim_ui_intents.emit({ kind: 'searchAction', op: 'cancel' });
            "#,
        )?;
        let drained = store.borrow_mut().take_all();
        assert_eq!(drained.len(), 13);
        assert!(matches!(
            &drained[0],
            UiIntent::FeedAction(FeedActionOp::SelectCategory { category }) if category == "music"
        ));
        assert!(matches!(
            &drained[7],
            UiIntent::SearchAction(SearchActionOp::Submit)
        ));
        assert!(matches!(
            &drained[11],
            UiIntent::SearchAction(SearchActionOp::ToggleFollowUser { index: 0, mid, follow: true }) if mid == "10001"
        ));

        for bad in [
            "__lim_ui_intents.emit({ kind: 'feedAction', op: 'unknownOp' })",
            "__lim_ui_intents.emit({ kind: 'feedAction', op: 'selectCategory', category: '' })",
            "__lim_ui_intents.emit({ kind: 'searchAction', op: 'selectTab', tab: 'invalid_tab' })",
            "__lim_ui_intents.emit({ kind: 'searchAction', op: 'toggleFollowUser', index: 0, mid: '', follow: true })",
            "__lim_ui_intents.emit({ kind: 'searchAction', op: 'submit', extra: 1 })",
        ] {
            assert!(vm.eval::<()>(bad).is_err(), "must reject: {bad}");
        }
        assert_eq!(store.borrow().len(), 0);
        Ok(())
    }
}
