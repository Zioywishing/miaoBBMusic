//! Pure non-drawing data projections and host-authoritative action resolution
//! for the 6 M2 pure TS Signals pages (`Settings`, `Login`, `Messages`,
//! `Downloads`, `Plugins`, and `Plugin`).
//!
//! Zero Skia/UiEngine drawing occurs here. No filesystem paths, raw media proxy
//! URLs, cookies, tokens, or credentials ever cross into QuickJS.

#![forbid(unsafe_code)]

use chrono::{DateTime, Local};
use serde_json::{Map, Value, json};

use crate::{
    bindings::{
        media_image::MediaImageStore,
        ui_intents::{DownloadActionOp, LoginActionOp, MessageActionOp, SettingsActionOp},
    },
    model::{Action, Button, Page, Route},
};

const GB: u64 = 1024 * 1024 * 1024;
const LOGOUT_PROMPT: &str = "退出当前 B 站账号？本地收藏、历史与设置将保留。";

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn num(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|v| u64::try_from(v).ok()))
        .or_else(|| value.as_str().and_then(|t| t.trim().parse::<u64>().ok()))
        .unwrap_or(0)
}

fn first<'a>(item: &'a Value, keys: &[&str]) -> &'a str {
    for &key in keys {
        let val = s(&item[key]);
        if !val.is_empty() {
            return val;
        }
    }
    ""
}

fn cover(item: &Value) -> &str {
    first(item, &["coverResourceId", "coverUrl", "coverId"])
}

fn video_id(item: &Value) -> &str {
    first(item, &["videoId", "id", "bvid"])
}

fn decimal_id(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        text.trim().to_owned()
    } else if let Some(n) = value.as_u64() {
        n.to_string()
    } else if let Some(n) = value.as_i64() {
        n.to_string()
    } else {
        String::new()
    }
}

pub(crate) fn byte_label(bytes: u64) -> String {
    if bytes < 1_000_000 {
        format!("{} KB", (bytes + 500) / 1000)
    } else if bytes < 1_000_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.2} GB", bytes as f64 / 1e9)
    }
}

pub(crate) fn binary_bytes(value: u64) -> String {
    let mut scale = 1_u64;
    let mut unit = 0;
    while unit < 4 && value >= scale * 1024 {
        scale *= 1024;
        unit += 1;
    }
    let prec = [0, 0, 1, 2, 2][unit];
    let factor = 10_u128.pow(prec);
    let rounded = (value as u128 * factor + scale as u128 / 2) / scale as u128;
    let whole = rounded / factor;
    let suffix = ["B", "KB", "MB", "GB", "TB"][unit];
    if prec == 0 {
        format!("{whole} {suffix}")
    } else {
        format!(
            "{whole}.{:0width$} {suffix}",
            rounded % factor,
            width = prec as usize
        )
    }
}

fn date(value: &Value) -> Option<DateTime<Local>> {
    let stamp = num(value);
    if stamp == 0 {
        return None;
    }
    let ms = if stamp < 1_000_000_000_000 {
        stamp * 1000
    } else {
        stamp
    };
    DateTime::from_timestamp_millis(ms.try_into().ok()?).map(|d| d.with_timezone(&Local))
}

fn relative_time(stamp: &Value, now: &DateTime<Local>) -> String {
    let Some(time) = date(stamp) else {
        return String::new();
    };
    match now.signed_duration_since(time).num_seconds() {
        ..=59 => "刚刚".into(),
        secs @ 60..=3599 => format!("{}分钟前", secs / 60),
        secs @ 3600..=86399 => format!("{}小时前", secs / 3600),
        secs @ 86400..=604799 => format!("{}天前", secs / 86400),
        _ => time.format("%Y-%m-%d").to_string(),
    }
}

// ---------------------------------------------------------------------------
// 1. Settings projection & action resolution
// ---------------------------------------------------------------------------

const SETTINGS_STR_KEYS: &[&str] = &[
    "themeMode",
    "glassMode",
    "preferredVideoQuality",
    "preferredVideoQualityWifi",
    "preferredVideoQualityCellular",
    "preferredAudioQuality",
];

const SETTINGS_BOOL_KEYS: &[&str] = &[
    "followSystem",
    "autoNext",
    "subtitleEnabled",
    "showHomeCategories",
    "showSearchHistory",
    "showSearchDiscovery",
    "showComments",
    "showCommentBadges",
    "showRelated",
    "showVideoChapters",
    "enablePlayQueue",
    "restoreQueueOnLaunch",
    "showDanmaku",
    "showSubtitles",
    "autoPlayNext",
    "enableMiniPlayer",
    "enablePlayerGestures",
    "autoRotateFullscreen",
    "resumePlayback",
    "showResumePrompt",
    "syncCloudHistory",
];

fn sanitized_settings_values(settings: &Value, force_dark: bool) -> Value {
    let mut map = Map::new();
    for &key in SETTINGS_STR_KEYS {
        if let Some(val) = settings[key].as_str() {
            map.insert(key.to_owned(), Value::String(val.to_owned()));
        }
    }
    for &key in SETTINGS_BOOL_KEYS {
        if let Some(val) = settings[key].as_bool() {
            map.insert(key.to_owned(), Value::Bool(val));
        }
    }
    if let Some(qn) = settings["preferredLiveQuality"].as_u64() {
        map.insert("preferredLiveQuality".into(), json!(qn));
    } else if let Some(qn) = settings["preferredLiveQuality"].as_str() {
        map.insert("preferredLiveQuality".into(), json!(qn));
    }
    if force_dark {
        map.insert("themeMode".into(), Value::String("dark".into()));
    }
    Value::Object(map)
}

pub(crate) fn settings_projection(
    route: &Route,
    auth: &Value,
    settings: &Value,
    page: &Page,
    pending: bool,
    coarse: bool,
    force_dark: bool,
    installed_plugins: &[Value],
    media_images: &mut MediaImageStore,
) -> Value {
    let section = {
        let sec = s(&route.params["section"]);
        if sec.is_empty() {
            s(&route.params["tab"])
        } else {
            sec
        }
    };
    let signed = auth["status"] == "authenticated";
    let user = &auth["user"];
    let name = if signed {
        s(&user["name"]).to_owned()
    } else {
        String::new()
    };
    let uid = if signed {
        decimal_id(&user["id"])
    } else {
        String::new()
    };
    let avatar_asset = if signed {
        media_images.register_asset(s(&user["avatarResourceId"]))
    } else {
        String::new()
    };
    let cache_label = page.extra["storage"]["mediaCacheBytes"]
        .as_u64()
        .map(byte_label);
    let rules = &page.extra["blocklist"];
    let rules_count = rules
        .is_object()
        .then(|| list(&rules["keywords"]).len() + list(&rules["ups"]).len());

    let diagnostics = if matches!(section, "diagnostics" | "about") {
        let data = &page.extra["diagnostics"];
        let ready = data.is_object();
        let build = &settings["buildInfo"];
        let plugins: Vec<Value> = installed_plugins
            .iter()
            .map(|p| {
                json!({
                    "name": s(&p["name"]),
                    "version": s(&p["version"]),
                    "enabled": p["enabled"] == true,
                })
            })
            .collect();
        let counts: Vec<String> = [
            "folders",
            "favoriteVideos",
            "watchHistory",
            "bookmarks",
            "audioScenes",
            "localLyrics",
        ]
        .iter()
        .map(|k| data["counts"][*k].as_u64().unwrap_or_default().to_string())
        .collect();
        let storage_bytes = data["storageBytes"].as_u64().unwrap_or_default();
        json!({
            "ready": ready,
            "checking": settings["updateChecking"] == true,
            "hasSummary": ready,
            "appName": s(&data["appName"]),
            "fallbackName": miaobb_native_host::app_name(false),
            "appVersion": s(&data["appVersion"]),
            "platform": s(&data["platform"]),
            "arch": s(&data["arch"]),
            "buildVersion": s(&build["version"]),
            "buildCommit": s(&build["commit"]),
            "buildChannel": s(&build["channel"]),
            "isAndroid": build["isAndroid"] == true,
            "plugins": plugins,
            "pluginCount": list(&data["plugins"]).len(),
            "counts": counts,
            "cacheLabel": byte_label(storage_bytes),
        })
    } else {
        Value::Null
    };

    let blocklist = if section == "blocklist" {
        let ready = rules.is_object();
        let keywords: Vec<Value> = list(&rules["keywords"])
            .iter()
            .map(|r| {
                json!({
                    "id": decimal_id(&r["id"]),
                    "pattern": s(&r["pattern"]),
                    "isRegex": r["isRegex"] == true,
                })
            })
            .collect();
        let ups: Vec<Value> = list(&rules["ups"])
            .iter()
            .map(|u| {
                json!({
                    "mid": decimal_id(&u["mid"]),
                    "name": s(&u["name"]),
                })
            })
            .collect();
        json!({
            "ready": ready,
            "keywords": keywords,
            "ups": ups,
        })
    } else {
        Value::Null
    };

    json!({
        "section": section,
        "signed": signed,
        "name": name,
        "uid": uid,
        "avatarAsset": avatar_asset,
        "pending": pending,
        "coarse": coarse,
        "values": sanitized_settings_values(settings, force_dark),
        "cacheLabel": cache_label,
        "rulesCount": rules_count,
        "diagnostics": diagnostics,
        "blocklist": blocklist,
    })
}

fn login_generation_payload(page: &Page) -> Value {
    page.account
        .generation
        .map_or_else(|| json!({}), |n| json!({"loginGeneration": n.to_string()}))
}

fn diagnostics_copy_summary(page: &Page, installed_plugins: &[Value]) -> Option<String> {
    let data = &page.extra["diagnostics"];
    if !data.is_object() {
        return None;
    }
    let storage_bytes = data["storageBytes"].as_u64().unwrap_or_default();
    let counts = [
        ("收藏夹", "folders"),
        ("视频", "favoriteVideos"),
        ("历史", "watchHistory"),
        ("书签", "bookmarks"),
        ("本地字幕", "localLyrics"),
    ]
    .iter()
    .map(|(label, key)| format!("{label} {}", data["counts"][*key].as_u64().unwrap_or_default()))
    .collect::<Vec<_>>()
    .join(" · ");
    let line1 = format!(
        "{} v{} · {} · {}",
        s(&data["appName"]),
        s(&data["appVersion"]),
        s(&data["platform"]),
        s(&data["arch"]),
    );
    let plugin_count = if data["plugins"].is_array() {
        list(&data["plugins"]).len()
    } else {
        installed_plugins.len()
    };
    let line2 = format!("已安装插件 {plugin_count} 个");
    let line3 = format!("{counts} · 缓存 {}", crate::library::bytes(storage_bytes));
    Some(format!("{line1}\n{line2}\n{line3}"))
}

fn settings_select_menu(key: &'static str, settings: &Value) -> Action {
    let current_str = settings[key].as_str().unwrap_or_default();
    let buttons: Vec<Button> = match key {
        "glassMode" => {
            let active_val = if current_str.is_empty() {
                "auto"
            } else {
                current_str
            };
            [
                ("auto", "自动"),
                ("liquid", "液态玻璃 · 质量"),
                ("liquidPerformance", "液态玻璃 · 性能"),
                ("blur", "高斯模糊"),
                ("tint", "半透明底色"),
            ]
            .into_iter()
            .map(|(val, label)| {
                Button::new(label, Action::Run("settings.update", json!({ key: val })))
                    .active(val == active_val)
            })
            .collect()
        }
        "preferredVideoQualityWifi" | "preferredVideoQualityCellular" => {
            let fallback = if key == "preferredVideoQualityWifi" {
                match settings["preferredVideoQuality"].as_str() {
                    Some("highest" | "1080p60" | "1080p+" | "1080p" | "720p" | "480p") => {
                        settings["preferredVideoQuality"].as_str().unwrap()
                    }
                    _ => "highest",
                }
            } else {
                "720p"
            };
            let active_val = if current_str.is_empty() {
                fallback
            } else {
                current_str
            };
            [
                ("highest", "最高画质"),
                ("1080p60", "1080P60"),
                ("1080p+", "1080P 高码率"),
                ("1080p", "1080P"),
                ("720p", "720P"),
                ("480p", "480P"),
            ]
            .into_iter()
            .map(|(val, label)| {
                Button::new(label, Action::Run("settings.update", json!({ key: val })))
                    .active(val == active_val)
            })
            .collect()
        }
        "preferredAudioQuality" => {
            let active_val = if current_str.is_empty() {
                "auto"
            } else {
                current_str
            };
            [
                ("auto", "自动最高"),
                ("flac", "Hi-Res 无损"),
                ("high", "高品质"),
                ("standard", "标准"),
            ]
            .into_iter()
            .map(|(val, label)| {
                Button::new(label, Action::Run("settings.update", json!({ key: val })))
                    .active(val == active_val)
            })
            .collect()
        }
        "preferredLiveQuality" => {
            let active_qn = settings[key]
                .as_u64()
                .or_else(|| {
                    settings[key]
                        .as_str()
                        .filter(|raw| *raw == raw.trim())
                        .and_then(|raw| raw.parse::<u64>().ok())
                })
                .unwrap_or(0);
            [
                (0u64, "自动"),
                (80, "流畅"),
                (150, "高清"),
                (250, "超清"),
                (400, "蓝光"),
                (10000, "原画"),
                (20000, "4K"),
            ]
            .into_iter()
            .map(|(qn, label)| {
                Button::new(label, Action::Run("settings.update", json!({ key: qn })))
                    .active(qn == active_qn)
            })
            .collect()
        }
        _ => return Action::None,
    };
    Action::Menu(buttons)
}

pub(crate) fn resolve_settings_action(
    op: &SettingsActionOp,
    page: &Page,
    settings: &Value,
    installed_plugins: &[Value],
) -> Action {
    match op {
        SettingsActionOp::Logout => Action::Confirm(
            LOGOUT_PROMPT.into(),
            Box::new(Action::Run("auth.logout", login_generation_payload(page))),
        ),
        SettingsActionOp::ClearCache => Action::Confirm(
            "清理临时媒体缓存？已下载的离线文件将保留。".into(),
            Box::new(Action::Run("cache.clear", json!({}))),
        ),
        SettingsActionOp::ImportBackup => Action::Input {
            label: "输入要合并的 .json 备份文件完整路径".into(),
            initial: String::new(),
            submit: Box::new(Action::Run("library.importJson", json!({"path": "$input"}))),
        },
        SettingsActionOp::ExportBackup => Action::Input {
            label: "保存到新的 .json 文件，输入完整路径".into(),
            initial: String::new(),
            submit: Box::new(Action::Run("library.exportJson", json!({"path": "$input"}))),
        },
        SettingsActionOp::CopyDiagnostics => diagnostics_copy_summary(page, installed_plugins)
            .map_or(Action::None, |text| Action::Run("ui.copy", json!({"text": text}))),
        SettingsActionOp::AddBlockUp { mid: Some(mid) } => {
            Action::Run("blocklist.addUp", json!({"mid": mid}))
        }
        SettingsActionOp::AddBlockUp { mid: None } => Action::Input {
            label: "输入 UP 主的 UID".into(),
            initial: String::new(),
            submit: Box::new(Action::Run("blocklist.addUp", json!({"mid": "$input"}))),
        },
        SettingsActionOp::AddBlockKeyword { pattern, is_regex } => Action::Run(
            "blocklist.addKeyword",
            json!({"pattern": pattern.trim(), "isRegex": is_regex}),
        ),
        SettingsActionOp::RemoveBlockKeyword { id } => {
            Action::Run("blocklist.removeKeyword", json!({"id": id}))
        }
        SettingsActionOp::RemoveBlockUp { mid } => {
            Action::Run("blocklist.removeUp", json!({"mid": mid}))
        }
        SettingsActionOp::OpenSelectMenu { key } => settings_select_menu(key, settings),
    }
}

// ---------------------------------------------------------------------------
// 2. Login projection & action resolution
// ---------------------------------------------------------------------------

pub(crate) fn login_qr(page: &Page) -> Option<&str> {
    let image = page.account.qr.as_deref()?;
    (page.extra["auth"]["status"] == "waiting" && !image.is_empty()).then_some(image)
}

pub(crate) fn login_projection(
    auth: &Value,
    settings: &Value,
    page: &Page,
    loading: bool,
    pending: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let effective_auth = if page.extra["auth"].is_object() {
        &page.extra["auth"]
    } else {
        auth
    };
    let user = &effective_auth["user"];
    let status = s(&effective_auth["status"]);
    let display = {
        let d = s(&user["displayName"]);
        if d.is_empty() {
            s(&user["name"])
        } else {
            d
        }
    };
    let uid = decimal_id(&user["id"]);
    let avatar_asset = media_images.register_asset(s(&user["avatarResourceId"]));
    let qr_opt = login_qr(page);
    let qr_asset = qr_opt
        .map(|qr| media_images.register_asset(qr))
        .unwrap_or_default();

    json!({
        "status": status,
        "sessionExpired": settings["sessionExpired"] == true,
        "pending": pending,
        "loading": loading,
        "authenticated": auth["status"] == "authenticated",
        "hasQr": qr_opt.is_some(),
        "qrAsset": qr_asset,
        "error": s(&page.extra["error"]),
        "user": {
            "name": display,
            "uid": uid,
            "mid": uid,
            "avatarAsset": avatar_asset,
        },
    })
}

pub(crate) fn resolve_login_action(op: &LoginActionOp, page: &Page) -> Action {
    match op {
        LoginActionOp::StartQr => Action::Run("auth.startQrLogin", login_generation_payload(page)),
        LoginActionOp::PollQr => Action::Run("auth.pollQrLogin", login_generation_payload(page)),
        LoginActionOp::Logout => Action::Confirm(
            LOGOUT_PROMPT.into(),
            Box::new(Action::Run("auth.logout", login_generation_payload(page))),
        ),
    }
}

// ---------------------------------------------------------------------------
// 3. Messages projection & action resolution
// ---------------------------------------------------------------------------

fn message_row_business_id(item: &Value) -> Option<String> {
    let raw = decimal_id(&item["id"]);
    if !raw.is_empty() {
        return Some(raw);
    }
    let rpid = decimal_id(&item["target"]["rpid"]);
    if !rpid.is_empty() {
        return Some(format!("rpid:{rpid}"));
    }
    None
}

pub(crate) fn messages_projection(
    route: &Route,
    auth: &Value,
    page: &Page,
    inbox_counts: &Value,
    loading: bool,
    pending: bool,
    appending: bool,
    coarse: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let authenticated = auth["status"] == "authenticated" && page.extra["authRequired"] != true;
    let tab = match s(&route.params["tab"]) {
        "at" => "at",
        "like" => "like",
        "system" => "system",
        _ => "reply",
    };
    let counts = json!({
        "reply": num(&inbox_counts["reply"]),
        "at": num(&inbox_counts["at"]),
        "like": num(&inbox_counts["like"]),
        "system": num(&inbox_counts["system"]),
    });
    let now = Local::now();
    let raw_items = list(&page.extra["items"]);
    let mut items = Vec::with_capacity(page.messages.len().min(raw_items.len()));
    for (index, (binding, item)) in page.messages.iter().zip(raw_items).enumerate() {
        let system = binding.system;
        let title = if system {
            let t = s(&item["title"]);
            if t.is_empty() {
                binding.title_fallback.as_str()
            } else {
                t
            }
        } else {
            s(&item["actorName"])
        };
        let avatar_asset = if system {
            String::new()
        } else {
            media_images.register_asset(s(&item["actorAvatarResourceId"]))
        };
        let avatar_fallback = if title.is_empty() { "B" } else { title };
        let thumb_asset = if system {
            String::new()
        } else {
            media_images.register_asset(cover(&item["target"]))
        };
        let controls: Vec<Value> = binding
            .controls(item)
            .enumerate()
            .map(|(control_index, (label, icon, active, _action))| {
                let is_like = matches!(icon, "like" | "liked" | "thumb-up");
                let kind = if is_like { "like" } else { "reply" };
                let icon_name = if is_like {
                    "thumb-up"
                } else {
                    "message-circle"
                };
                json!({
                    "controlIndex": control_index,
                    "kind": kind,
                    "label": label,
                    "icon": icon_name,
                    "active": active,
                })
            })
            .collect();
        let row_id = message_row_business_id(item).unwrap_or_else(|| format!("{tab}:{index}"));
        items.push(json!({
            "index": index,
            "id": row_id,
            "system": system,
            "title": title,
            "summary": if system { "" } else { binding.summary.as_str() },
            "avatarAsset": avatar_asset,
            "avatarFallback": avatar_fallback,
            "thumbAsset": thumb_asset,
            "timeText": relative_time(&item["time"], &now),
            "content": s(&item["content"]),
            "quote": if system { "" } else { s(&item["sourceExcerpt"]) },
            "canOpenActor": !system && binding.actor(item) != Action::None,
            "canOpenBody": binding.body(item) != Action::None,
            "canOpenCover": !system && binding.cover(item) != Action::None,
            "controls": controls,
        }));
    }

    json!({
        "authenticated": authenticated,
        "tab": tab,
        "counts": counts,
        "unsupportedNotice": false,
        "loading": loading,
        "pending": pending,
        "appending": appending,
        "hasMore": page.next.is_some(),
        "coarse": coarse,
        "items": items,
    })
}

pub(crate) fn resolve_message_action(op: &MessageActionOp, page: &Page) -> Action {
    match op {
        MessageActionOp::DismissNotice => {
            Action::Run("ui.control", json!({"kind": "messageNotice", "value": ""}))
        }
        MessageActionOp::Body { index } => {
            let Some(binding) = page.messages.get(*index) else {
                return Action::None;
            };
            let Some(item) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            binding.body(item)
        }
        MessageActionOp::Actor { index } => {
            let Some(binding) = page.messages.get(*index) else {
                return Action::None;
            };
            let Some(item) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            binding.actor(item)
        }
        MessageActionOp::Cover { index } => {
            let Some(binding) = page.messages.get(*index) else {
                return Action::None;
            };
            let Some(item) = list(&page.extra["items"]).get(*index) else {
                return Action::None;
            };
            binding.cover(item)
        }
        MessageActionOp::Control {
            index,
            control_index,
            item_id,
        } => {
            let items = list(&page.extra["items"]);
            let resolved_index = if let Some(target_id) = item_id.as_deref().filter(|v| !v.is_empty())
            {
                if let Some(pos) = items
                    .iter()
                    .position(|item| message_row_business_id(item).as_deref() == Some(target_id))
                {
                    pos
                } else if let Some((_, suffix)) = target_id.split_once(':')
                    && let Ok(fallback_idx) = suffix.parse::<usize>()
                    && fallback_idx == *index
                    && items
                        .get(*index)
                        .is_some_and(|item| message_row_business_id(item).is_none())
                {
                    *index
                } else {
                    return Action::None;
                }
            } else {
                *index
            };
            let Some(binding) = page.messages.get(resolved_index) else {
                return Action::None;
            };
            let Some(item) = items.get(resolved_index) else {
                return Action::None;
            };
            binding
                .controls(item)
                .nth(*control_index)
                .map_or(Action::None, |(_, _, _, action)| action)
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Downloads projection & action resolution
// ---------------------------------------------------------------------------

pub(crate) fn download_meta(item: &Value) -> (String, f32) {
    let size = num(&item["totalBytes"]);
    let used = num(&item["downloadedBytes"]);
    let percent = if size > 0 {
        (used as f64 / size as f64 * 100.).round().min(100.) as u64
    } else {
        0
    };
    let audio = item["mode"] == "audio";
    let quality = if audio {
        "仅音频".to_string()
    } else if !s(&item["qualityLabel"]).is_empty() {
        s(&item["qualityLabel"]).to_string()
    } else {
        match num(&item["quality"]) {
            120.. => "4K".into(),
            116.. => "1080P60".into(),
            80.. => "1080P".into(),
            64.. => "720P".into(),
            32.. => "480P".into(),
            0 => "视频".into(),
            q => format!("{q}P"),
        }
    };
    let text = match s(&item["status"]) {
        "completed" => {
            let size = binary_bytes(size.max(used));
            if audio {
                format!("离线音频 · {size}")
            } else {
                format!("离线可用 · {quality} · {size}")
            }
        }
        "paused" => format!("已暂停 · {percent}% · {quality}"),
        "queued" => format!("等待下载 · {quality}"),
        "downloading" => {
            let speed = num(&item["speedBytesPerSec"]);
            let label = if speed > 0 {
                format!("{}/s", binary_bytes(speed))
            } else {
                "准备中".to_owned()
            };
            format!("{percent}% · {label} · {quality}")
        }
        _ => {
            let error = s(&item["error"]);
            let raw = error.to_ascii_lowercase();
            let compact = raw.split_whitespace().collect::<String>();
            if compact.contains("code-101") || compact.contains("code-401") {
                "请先登录 B 站账号".into()
            } else if ["code-352", "code-412", "code-799", "http412", "http429"]
                .iter()
                .any(|key| compact.contains(key))
            {
                "请求过于频繁或触发安全校验，请稍后再试".into()
            } else if error.contains("啥都木有") || compact.contains("code-404") {
                "内容已不存在或已被删除".into()
            } else if error
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
                && ![
                    "://",
                    "bilibili returned api code",
                    "error:",
                    "network error",
                    "bilibili transport failed",
                    "failed to fetch",
                    "load failed",
                    "econnrefused",
                    "etimedout",
                    "aborterror",
                    "hls_",
                    "media_",
                    "unexpected_error",
                    "bootstrap_failed",
                ]
                .iter()
                .any(|key| raw.contains(key))
            {
                error.to_string()
            } else {
                "下载中断".into()
            }
        }
    };
    (text, percent as f32 / 100.)
}

fn task_title(item: &Value) -> String {
    let title = s(&item["title"]);
    let part = s(&item["partTitle"]);
    if part.is_empty() || title.contains(part) {
        title.into()
    } else if title.is_empty() {
        part.into()
    } else {
        format!("{title} · {part}")
    }
}

fn download_item_policy(item: &Value, tab: &str) -> (&'static str, &'static str, &'static str, bool) {
    let status = match s(&item["status"]) {
        "completed" => "completed",
        "downloading" => "downloading",
        "paused" => "paused",
        "queued" => "queued",
        _ => "failed",
    };
    let operation = match s(&item["_library"]["operation"]) {
        "play" => "play",
        "pause" => "pause",
        "resume" => "resume",
        "queued" => "queued",
        "retry" => "retry",
        _ => match status {
            "completed" => "play",
            "downloading" => "pause",
            "queued" => "queued",
            "paused" => "resume",
            _ => "retry",
        },
    };
    let remove = match s(&item["_library"]["remove"]) {
        "delete" => "delete",
        "cancel" => "cancel",
        _ => if status == "completed" {
            "delete"
        } else {
            "cancel"
        },
    };
    let visible = match tab {
        "completed" => status == "completed",
        "active" => status != "completed",
        _ => true,
    };
    (status, operation, remove, visible)
}

pub(crate) fn downloads_projection(
    route: &Route,
    page: &Page,
    loading: bool,
    queue_visible: bool,
    coarse: bool,
    media_images: &mut MediaImageStore,
) -> Value {
    let tab = match s(&route.params["tab"]) {
        "completed" => "completed",
        "active" => "active",
        _ => "all",
    };
    let raw_items = list(&page.extra["items"]);
    let known = page.extra["items"].is_array() || page.extra["quotaBytes"].is_u64();
    let total_bytes = num(&page.extra["totalBytes"]);
    let quota_bytes = page.extra["quotaBytes"]
        .as_u64()
        .filter(|v| *v > 0)
        .unwrap_or(2 * GB);
    let usage_ratio = (total_bytes as f64 / quota_bytes as f64).min(1.0);
    let used_label = binary_bytes(total_bytes);
    let quota_label = if quota_bytes.is_multiple_of(GB) {
        format!("{} GB", quota_bytes / GB)
    } else {
        binary_bytes(quota_bytes)
    };
    let mut done_count = 0usize;
    let mut items = Vec::with_capacity(raw_items.len());
    for item in raw_items {
        let (status, operation, remove_kind, visible) = download_item_policy(item, tab);
        if status == "completed" {
            done_count += 1;
        }
        let (meta_text, progress) = download_meta(item);
        let display_title = if s(&item["title"]).is_empty() {
            s(&item["partTitle"])
        } else {
            s(&item["title"])
        };
        let cover_asset = media_images.register_asset(cover(item));
        items.push(json!({
            "id": decimal_id(&item["id"]),
            "title": display_title,
            "coverAsset": cover_asset,
            "status": status,
            "operation": operation,
            "removeKind": remove_kind,
            "metaText": meta_text,
            "progress": progress,
            "visible": visible,
        }));
    }
    let total_count = raw_items.len();
    let active_count = total_count.saturating_sub(done_count);

    json!({
        "known": known,
        "loading": loading && !known,
        "tab": tab,
        "totalBytes": total_bytes,
        "quotaBytes": quota_bytes,
        "usedLabel": used_label,
        "quotaLabel": quota_label,
        "usageRatio": usage_ratio,
        "warning": usage_ratio >= 0.9,
        "totalCount": total_count,
        "doneCount": done_count,
        "activeCount": active_count,
        "queueVisible": queue_visible,
        "coarse": coarse,
        "items": items,
    })
}

pub(crate) fn resolve_download_action(op: &DownloadActionOp, page: &Page) -> Action {
    let find_item = |id: &str| {
        list(&page.extra["items"])
            .iter()
            .find(|item| decimal_id(&item["id"]) == id)
    };
    match op {
        DownloadActionOp::Play { id } => {
            let Some(item) = find_item(id) else {
                return Action::None;
            };
            Action::Play {
                video_id: video_id(item).into(),
                part_id: s(&item["partId"]).into(),
                title: task_title(item),
                cover: cover(item).into(),
                start_ms: 0,
            }
        }
        DownloadActionOp::Detail { id } => {
            let Some(item) = find_item(id) else {
                return Action::None;
            };
            Action::Go(Route::new(
                "detail",
                json!({"videoId": video_id(item), "partId": item["partId"]}),
            ))
        }
        DownloadActionOp::Pause { id } => Action::Run("downloads.pause", json!({"id": id})),
        DownloadActionOp::Resume { id } => Action::Run("downloads.resume", json!({"id": id})),
        DownloadActionOp::Cancel { id } => Action::Confirm(
            "取消任务并移除已下载的部分？".into(),
            Box::new(Action::Run("downloads.cancel", json!({"id": id}))),
        ),
        DownloadActionOp::Remove { id } => Action::Confirm(
            "删除此分集的离线文件？".into(),
            Box::new(Action::Run("downloads.remove", json!({"id": id}))),
        ),
        DownloadActionOp::RemoveBatch { ids } => {
            let entries: Vec<Value> = ids
                .iter()
                .filter_map(|id| {
                    let item = find_item(id)?;
                    let method = if item["status"] == "completed" {
                        "downloads.remove"
                    } else {
                        "downloads.cancel"
                    };
                    Some(json!({"id": id, "method": method}))
                })
                .collect();
            if entries.is_empty() {
                return Action::None;
            }
            let prompt = format!("删除所选 {} 项离线任务及文件？", entries.len());
            Action::Confirm(
                prompt,
                Box::new(Action::Run("downloads.remove", json!({"batch": entries}))),
            )
        }
        DownloadActionOp::ClearAll => Action::Confirm(
            "清空全部下载任务及离线文件？".into(),
            Box::new(Action::Run("downloads.clearAll", json!({}))),
        ),
        DownloadActionOp::SetQuota { quota_gb } => Action::Run(
            "downloads.setQuota",
            json!({"quotaBytes": quota_gb.saturating_mul(GB)}),
        ),
        DownloadActionOp::PlayAll => {
            let queue: Vec<Value> = list(&page.extra["items"])
                .iter()
                .filter(|item| item["status"] == "completed")
                .map(|item| {
                    let video = video_id(item);
                    let part = s(&item["partId"]);
                    json!({
                        "videoId": video,
                        "partId": if part.is_empty() { format!("{video}-part-1") } else { part.to_owned() },
                        "title": task_title(item),
                        "authorName": first(item, &["authorName", "creator"]),
                        "authorId": item["authorId"],
                        "coverId": cover(item),
                        "durationMs": num(&item["durationMs"]),
                    })
                })
                .collect();
            if queue.is_empty() {
                Action::None
            } else {
                Action::Run("ui.playAll", json!({"items": queue}))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_bytes_and_download_meta_match_expected_rounding_and_error_messages() {
        assert_eq!(binary_bytes(0), "0 B");
        assert_eq!(binary_bytes(1536), "2 KB");
        assert_eq!(binary_bytes(GB + GB / 4), "1.25 GB");
        let job = json!({
            "status": "downloading",
            "downloadedBytes": 1,
            "totalBytes": 8,
            "quality": 116,
            "speedBytesPerSec": 1_048_576
        });
        assert_eq!(
            download_meta(&job),
            ("13% · 1.0 MB/s · 1080P60".into(), 0.13)
        );
        let audio = json!({"status": "completed", "mode": "audio", "downloadedBytes": 1_048_576});
        assert_eq!(download_meta(&audio).0, "离线音频 · 1.0 MB");
        assert_eq!(
            download_meta(&json!({"status": "failed", "error": "Bilibili returned API code -101"}))
                .0,
            "请先登录 B 站账号"
        );
    }

    #[test]
    fn stale_qr_blocks_are_ignored_when_login_expires() {
        let mut page = Page {
            account: crate::model::AccountResources {
                qr: Some("qr1".into()),
                generation: Some(42),
            },
            extra: json!({"auth": {"status": "waiting"}}),
            ..Page::default()
        };
        assert!(login_qr(&page).is_some());
        page.extra["auth"]["status"] = json!("expired");
        assert!(login_qr(&page).is_none());
        page.extra["auth"]["status"] = json!("waiting");
        page.account.qr = Some(String::new());
        assert!(login_qr(&page).is_none());
    }

    #[test]
    fn settings_projection_never_leaks_raw_urls_or_private_paths() {
        let mut media = MediaImageStore::new();
        let auth = json!({
            "status": "authenticated",
            "user": {
                "id": 42,
                "name": "喵春",
                "avatarResourceId": "http://127.0.0.1:9999/media/secret-avatar",
                "cookie": "SESSDATA=secret"
            }
        });
        let settings = json!({
            "themeMode": "dark",
            "glassMode": "liquid",
            "showDanmaku": true,
            "secretPath": "/home/user/.config/token"
        });
        let page = Page::default();
        let projected = settings_projection(
            &Route::root("settings"),
            &auth,
            &settings,
            &page,
            false,
            false,
            false,
            &[],
            &mut media,
        );
        let serialized = projected.to_string();
        assert!(!serialized.contains("127.0.0.1"));
        assert!(!serialized.contains("SESSDATA"));
        assert!(!serialized.contains("secretPath"));
        assert!(projected["avatarAsset"].as_str().unwrap().starts_with("m:"));
    }

    #[test]
    fn message_control_resolves_by_stable_item_id_after_list_prepend() {
        let binding: crate::library::MessageBinding = serde_json::from_value(json!({
            "system": false,
            "titleFallback": "",
            "summary": "回复了你的评论",
            "actor": "actor",
            "body": "detail",
            "cover": "detail",
            "controls": [{
                "action": "like",
                "label": "赞",
                "icon": "like",
                "selectedLabel": "已赞",
                "selectedIcon": "liked"
            }],
            "post": null,
            "parent": true,
            "root": true,
            "includeOid": false,
            "includeType": false
        }))
        .unwrap();

        let mut page = Page::default();
        page.messages = vec![binding.clone(), binding];
        page.extra = json!({
            "items": [
                {
                    "id": 2002,
                    "actorName": "新评论者",
                    "content": "新来的回复",
                    "target": { "bvid": "BV1NEW", "aid": 22, "oidStr": "22", "replyType": 1, "rpid": 9002, "rootRpid": 9002, "liked": false }
                },
                {
                    "id": 1001,
                    "actorName": "原评论者",
                    "content": "原来的回复",
                    "target": { "bvid": "BV1OLD", "aid": 11, "oidStr": "11", "replyType": 1, "rpid": 9001, "rootRpid": 9001, "liked": false }
                }
            ]
        });

        let mut media = MediaImageStore::new();
        let proj = messages_projection(
            &Route::new("messages", json!({ "tab": "reply" })),
            &json!({ "status": "authenticated" }),
            &page,
            &json!({}),
            false,
            false,
            false,
            false,
            &mut media,
        );
        assert_eq!(proj["items"][0]["id"], "2002");
        assert_eq!(proj["items"][1]["id"], "1001");

        // Stale index=0 carrying item_id="1001" MUST like rpid 9001 (now at index 1), NOT 9002.
        let liked = resolve_message_action(
            &MessageActionOp::Control {
                index: 0,
                control_index: 0,
                item_id: Some("1001".into()),
            },
            &page,
        );
        assert!(matches!(
            liked,
            Action::Run("comments.like", ref payload)
                if payload["rpid"] == 9001 && payload["videoId"] == "BV1OLD" && payload["liked"] == true
        ));

        // Non-existent item_id returns Action::None instead of mutating row 0.
        let missing = resolve_message_action(
            &MessageActionOp::Control {
                index: 0,
                control_index: 0,
                item_id: Some("9999".into()),
            },
            &page,
        );
        assert_eq!(missing, Action::None);
    }
}
