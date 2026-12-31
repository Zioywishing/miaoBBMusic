//! Pure non-drawing data projections and host-authoritative action resolution
//! for the 6 M2 pure TS Signals pages (`Settings`, `Login`, `Messages`,
//! `Downloads`, `Plugins`, and `Plugin`).
//!
//! Zero Skia/UiEngine drawing occurs here. No filesystem paths, raw media proxy
//! URLs, cookies, tokens, or credentials ever cross into QuickJS.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{
        media_image::MediaImageStore,
        ui_intents::{DownloadActionOp, LoginActionOp, MessageActionOp, SettingsActionOp},
    },
    model::{Action, Page, Route},
};

const GB: u64 = 1024 * 1024 * 1024;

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

fn normalize_timestamp_ms(value: &Value) -> u64 {
    let stamp = num(value);
    if stamp == 0 {
        0
    } else if stamp < 1_000_000_000_000 {
        stamp.saturating_mul(1000)
    } else {
        stamp
    }
}

// ---------------------------------------------------------------------------
// 1. Settings projection & action resolution
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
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
    let media_cache_bytes = page.extra["storage"]["mediaCacheBytes"].as_u64();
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
        let counts: [u64; 6] = [
            data["counts"]["folders"].as_u64().unwrap_or_default(),
            data["counts"]["favoriteVideos"].as_u64().unwrap_or_default(),
            data["counts"]["watchHistory"].as_u64().unwrap_or_default(),
            data["counts"]["bookmarks"].as_u64().unwrap_or_default(),
            data["counts"]["audioScenes"].as_u64().unwrap_or_default(),
            data["counts"]["localLyrics"].as_u64().unwrap_or_default(),
        ];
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
            "storageBytes": storage_bytes,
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
        "forceDark": force_dark,
        "mediaCacheBytes": media_cache_bytes,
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

pub(crate) fn resolve_settings_action(op: &SettingsActionOp, page: &Page) -> Action {
    match op {
        SettingsActionOp::Logout => Action::Run("auth.logout", login_generation_payload(page)),
        SettingsActionOp::ClearCache => Action::Run("cache.clear", json!({})),
        SettingsActionOp::ImportBackup => Action::Input {
            label: String::new(),
            initial: String::new(),
            submit: Box::new(Action::Run("library.importJson", json!({"path": "$input"}))),
        },
        SettingsActionOp::ExportBackup => Action::Input {
            label: String::new(),
            initial: String::new(),
            submit: Box::new(Action::Run("library.exportJson", json!({"path": "$input"}))),
        },
        SettingsActionOp::CopyDiagnostics { text } => {
            Action::Run("ui.copy", json!({"text": text}))
        }
        SettingsActionOp::AddBlockUp { mid } => {
            Action::Run("blocklist.addUp", json!({"mid": mid}))
        }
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
        LoginActionOp::Logout => Action::Run("auth.logout", login_generation_payload(page)),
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

#[allow(clippy::too_many_arguments)]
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
        let body_action = match binding.body(item) {
            Action::None => "none",
            Action::Run("ui.control", ref v) if v["kind"] == "messageNotice" => "unsupported",
            _ => "open",
        };
        let controls: Vec<Value> = binding
            .controls(item)
            .enumerate()
            .map(|(control_index, (_label, icon, active, _action))| {
                let kind = if matches!(icon, "like" | "liked" | "thumb-up") {
                    "like"
                } else {
                    "reply"
                };
                json!({
                    "controlIndex": control_index,
                    "kind": kind,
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
            "timeMs": normalize_timestamp_ms(&item["time"]),
            "content": s(&item["content"]),
            "quote": if system { "" } else { s(&item["sourceExcerpt"]) },
            "canOpenActor": !system && binding.actor(item) != Action::None,
            "bodyAction": body_action,
            "canOpenCover": !system && binding.cover(item) != Action::None,
            "controls": controls,
        }));
    }

    json!({
        "authenticated": authenticated,
        "tab": tab,
        "counts": counts,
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
            item_id,
            control_index,
        } => {
            let target_id = item_id.trim();
            if target_id.is_empty() {
                return Action::None;
            }
            let items = list(&page.extra["items"]);
            let resolved_index = if let Some(pos) = items
                .iter()
                .position(|item| message_row_business_id(item).as_deref() == Some(target_id))
            {
                pos
            } else if let Some((prefix, suffix)) = target_id.split_once(':')
                && matches!(prefix, "reply" | "at" | "like" | "system")
                && let Ok(fallback_idx) = suffix.parse::<usize>()
                && suffix == fallback_idx.to_string()
                && items
                    .get(fallback_idx)
                    .is_some_and(|item| message_row_business_id(item).is_none())
            {
                fallback_idx
            } else {
                return Action::None;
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

fn task_title(item: &Value) -> String {
    let title = s(&item["title"]);
    let part = s(&item["partTitle"]);
    if part.is_empty() || title.contains(part) {
        title.into()
    } else if title.is_empty() {
        part.into()
    } else {
        format!("{title} \u{00b7} {part}")
    }
}

pub(crate) fn classify_download_error(error: &str) -> (&'static str, Option<String>) {
    let trimmed = error.trim();
    let raw = trimmed.to_ascii_lowercase();
    let compact = raw.split_whitespace().collect::<String>();
    if compact.contains("code-101") || compact.contains("code-401") {
        ("auth", None)
    } else if ["code-352", "code-412", "code-799", "http412", "http429"]
        .iter()
        .any(|key| compact.contains(key))
    {
        ("rateLimit", None)
    } else if trimmed.contains("\u{5565}\u{90fd}\u{6728}\u{6709}") || compact.contains("code-404") {
        ("notFound", None)
    } else if trimmed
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
            "sessdata",
            "cookie",
            "authorization",
        ]
        .iter()
        .any(|key| raw.contains(key))
    {
        ("message", Some(trimmed.to_owned()))
    } else {
        ("interrupted", None)
    }
}

pub(crate) fn downloads_projection(
    route: &Route,
    page: &Page,
    loading: bool,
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

    let mut items = Vec::with_capacity(raw_items.len());
    for item in raw_items {
        let status = match s(&item["status"]) {
            "completed" => "completed",
            "downloading" => "downloading",
            "paused" => "paused",
            "queued" => "queued",
            _ => "failed",
        };
        let mode = if item["mode"] == "audio" {
            "audio"
        } else {
            "video"
        };
        let (error_kind, safe_error_message) = if status == "failed" {
            let (kind, msg) = classify_download_error(s(&item["error"]));
            (Some(kind), msg)
        } else {
            (None, None)
        };
        let cover_asset = media_images.register_asset(cover(item));
        items.push(json!({
            "id": decimal_id(&item["id"]),
            "videoId": video_id(item),
            "partId": s(&item["partId"]),
            "title": s(&item["title"]),
            "partTitle": s(&item["partTitle"]),
            "coverAsset": cover_asset,
            "status": status,
            "mode": mode,
            "quality": num(&item["quality"]),
            "qualityLabel": s(&item["qualityLabel"]),
            "totalBytes": num(&item["totalBytes"]),
            "downloadedBytes": num(&item["downloadedBytes"]),
            "speedBytesPerSec": num(&item["speedBytesPerSec"]),
            "errorKind": error_kind,
            "safeErrorMessage": safe_error_message,
        }));
    }

    json!({
        "known": known,
        "loading": loading && !known,
        "tab": tab,
        "totalBytes": total_bytes,
        "quotaBytes": quota_bytes,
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
        DownloadActionOp::Cancel { id } => Action::Run("downloads.cancel", json!({"id": id})),
        DownloadActionOp::Remove { id } => Action::Run("downloads.remove", json!({"id": id})),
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
            Action::Run("downloads.remove", json!({"batch": entries}))
        }
        DownloadActionOp::ClearAll => Action::Run("downloads.clearAll", json!({})),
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
    fn classify_download_error_redacts_technical_and_sensitive_errors() {
        assert_eq!(
            classify_download_error("Bilibili returned API code -101"),
            ("auth", None)
        );
        assert_eq!(classify_download_error("HTTP 429 Too Many Requests"), ("rateLimit", None));
        assert_eq!(
            classify_download_error("code -404 missing"),
            ("notFound", None)
        );
        assert_eq!(
            classify_download_error("\u{5565}\u{90fd}\u{6728}\u{6709}"),
            ("notFound", None)
        );
        let benign = "\u{5206}\u{533a}\u{6682}\u{4e0d}\u{53ef}\u{7528}";
        assert_eq!(
            classify_download_error(benign),
            ("message", Some(benign.to_owned()))
        );
        let leaky = "\u{5931}\u{8d25} https://127.0.0.1:9999/secret?token=abc";
        assert_eq!(classify_download_error(leaky), ("interrupted", None));
        let cookie_leak = "\u{5931}\u{8d25} SESSDATA=secret";
        assert_eq!(classify_download_error(cookie_leak), ("interrupted", None));
        assert_eq!(classify_download_error("network error: econnrefused"), ("interrupted", None));
    }

    #[test]
    fn downloads_projection_and_actions_emit_raw_fields_and_direct_runs() {
        let mut media = MediaImageStore::new();
        let mut page = Page::default();
        page.extra = json!({
            "totalBytes": 1_048_576,
            "quotaBytes": 5 * GB,
            "items": [
                {
                    "id": "dl-1",
                    "videoId": "BV1TEST0001",
                    "partId": "p1",
                    "title": "Concert Live",
                    "partTitle": "Part 1",
                    "coverUrl": "http://127.0.0.1:18080/media/cover1",
                    "status": "downloading",
                    "mode": "video",
                    "quality": 116,
                    "qualityLabel": "1080P60",
                    "totalBytes": 800,
                    "downloadedBytes": 100,
                    "speedBytesPerSec": 1024
                },
                {
                    "id": "dl-2",
                    "videoId": "BV1TEST0002",
                    "partId": "p2",
                    "title": "Failed Clip",
                    "partTitle": "",
                    "status": "failed",
                    "mode": "audio",
                    "error": "Bilibili returned API code -401"
                }
            ]
        });

        let proj = downloads_projection(
            &Route::new("downloads", json!({ "tab": "active" })),
            &page,
            false,
            true,
            &mut media,
        );
        assert_eq!(proj["known"], true);
        assert_eq!(proj["loading"], false);
        assert_eq!(proj["tab"], "active");
        assert_eq!(proj["totalBytes"], 1_048_576);
        assert_eq!(proj["quotaBytes"], 5 * GB);
        assert_eq!(proj["coarse"], true);
        assert!(proj.get("queueVisible").is_none());
        assert!(!proj.to_string().contains("127.0.0.1"));
        assert_eq!(proj["items"][0]["id"], "dl-1");
        assert_eq!(proj["items"][0]["mode"], "video");
        assert!(proj["items"][0]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(proj["items"][0]["errorKind"].is_null());
        assert_eq!(proj["items"][1]["mode"], "audio");
        assert_eq!(proj["items"][1]["errorKind"], "auth");
        assert!(proj["items"][1]["safeErrorMessage"].is_null());

        assert_eq!(
            resolve_download_action(&DownloadActionOp::Cancel { id: "dl-1".into() }, &page),
            Action::Run("downloads.cancel", json!({ "id": "dl-1" }))
        );
        assert_eq!(
            resolve_download_action(&DownloadActionOp::Remove { id: "dl-2".into() }, &page),
            Action::Run("downloads.remove", json!({ "id": "dl-2" }))
        );
        assert_eq!(
            resolve_download_action(&DownloadActionOp::ClearAll, &page),
            Action::Run("downloads.clearAll", json!({}))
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
        assert_eq!(
            resolve_login_action(&LoginActionOp::Logout, &page),
            Action::Run("auth.logout", json!({ "loginGeneration": "42" }))
        );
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
                "name": "Tester",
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
        let mut page = Page::default();
        page.account.generation = Some(7);
        page.extra = json!({
            "storage": { "mediaCacheBytes": 2048 },
            "diagnostics": {
                "appName": "MiaoBili",
                "appVersion": "0.4.1",
                "platform": "linux",
                "arch": "x86_64",
                "storageBytes": 4096,
                "counts": {
                    "folders": 2,
                    "favoriteVideos": 5,
                    "watchHistory": 10,
                    "bookmarks": 1,
                    "audioScenes": 0,
                    "localLyrics": 3
                }
            }
        });
        let projected = settings_projection(
            &Route::new("settings", json!({ "section": "diagnostics" })),
            &auth,
            &settings,
            &page,
            false,
            false,
            true,
            &[],
            &mut media,
        );
        let serialized = projected.to_string();
        assert!(!serialized.contains("127.0.0.1"));
        assert!(!serialized.contains("SESSDATA"));
        assert!(!serialized.contains("secretPath"));
        assert!(projected.get("values").is_none());
        assert!(projected.get("cacheLabel").is_none());
        assert_eq!(projected["forceDark"], true);
        assert_eq!(projected["mediaCacheBytes"], 2048);
        assert_eq!(projected["diagnostics"]["counts"], json!([2, 5, 10, 1, 0, 3]));
        assert_eq!(projected["diagnostics"]["storageBytes"], 4096);
        assert!(projected["diagnostics"].get("cacheLabel").is_none());
        assert!(projected["avatarAsset"].as_str().unwrap().starts_with("m:"));

        assert_eq!(
            resolve_settings_action(&SettingsActionOp::Logout, &page),
            Action::Run("auth.logout", json!({ "loginGeneration": "7" }))
        );
        assert_eq!(
            resolve_settings_action(&SettingsActionOp::ClearCache, &page),
            Action::Run("cache.clear", json!({}))
        );
        assert_eq!(
            resolve_settings_action(
                &SettingsActionOp::CopyDiagnostics {
                    text: "MiaoBili v0.4.1".into(),
                },
                &page,
            ),
            Action::Run("ui.copy", json!({ "text": "MiaoBili v0.4.1" }))
        );
        assert_eq!(
            resolve_settings_action(&SettingsActionOp::ImportBackup, &page),
            Action::Input {
                label: String::new(),
                initial: String::new(),
                submit: Box::new(Action::Run("library.importJson", json!({"path": "$input"}))),
            }
        );
    }

    #[test]
    fn message_control_resolves_by_stable_item_id_after_list_prepend() {
        let binding: crate::library::MessageBinding = serde_json::from_value(json!({
            "system": false,
            "titleFallback": "",
            "summary": "replied",
            "actor": "actor",
            "body": "detail",
            "cover": "detail",
            "controls": [{
                "action": "like",
                "label": "like",
                "icon": "like",
                "selectedLabel": "liked",
                "selectedIcon": "liked"
            }],
            "post": null,
            "parent": true,
            "root": true,
            "includeOid": false,
            "includeType": false
        }))
        .unwrap();

        let notice_binding: crate::library::MessageBinding = serde_json::from_value(json!({
            "system": false,
            "titleFallback": "",
            "summary": "unsupported",
            "actor": "none",
            "body": "notice",
            "cover": "none",
            "controls": [],
            "post": null,
            "parent": false,
            "root": false,
            "includeOid": false,
            "includeType": false
        }))
        .unwrap();

        let mut page = Page::default();
        page.messages = vec![binding.clone(), binding, notice_binding];
        page.extra = json!({
            "items": [
                {
                    "id": 2002,
                    "time": 1_700_000_100,
                    "actorName": "ActorNew",
                    "content": "New reply",
                    "target": { "bvid": "BV1NEW", "aid": 22, "oidStr": "22", "replyType": 1, "rpid": 9002, "rootRpid": 9002, "liked": false }
                },
                {
                    "id": 1001,
                    "time": 1_700_000_000_000_u64,
                    "actorName": "ActorOld",
                    "content": "Old reply",
                    "target": { "bvid": "BV1OLD", "aid": 11, "oidStr": "11", "replyType": 1, "rpid": 9001, "rootRpid": 9001, "liked": false }
                },
                {
                    "actorName": "NoticeActor",
                    "content": "Unsupported item",
                    "target": {}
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
        assert!(proj.get("unsupportedNotice").is_none());
        assert_eq!(proj["items"][0]["id"], "2002");
        assert_eq!(proj["items"][0]["timeMs"], 1_700_000_100_000_u64);
        assert_eq!(proj["items"][0]["bodyAction"], "open");
        assert_eq!(
            proj["items"][0]["controls"][0],
            json!({ "controlIndex": 0, "kind": "like", "active": false })
        );
        assert_eq!(proj["items"][1]["id"], "1001");
        assert_eq!(proj["items"][1]["timeMs"], 1_700_000_000_000_u64);
        assert_eq!(proj["items"][2]["id"], "reply:2");
        assert_eq!(proj["items"][2]["timeMs"], 0);
        assert_eq!(proj["items"][2]["bodyAction"], "unsupported");

        // Exact stable item_id="1001" targets rpid 9001 (index 1), not 9002.
        let liked = resolve_message_action(
            &MessageActionOp::Control {
                item_id: "1001".into(),
                control_index: 0,
            },
            &page,
        );
        assert!(matches!(
            liked,
            Action::Run("comments.like", ref payload)
                if payload["rpid"] == 9001 && payload["videoId"] == "BV1OLD" && payload["liked"] == true
        ));

        // Fallback syntax cannot target rows that have a business ID.
        let spoofed = resolve_message_action(
            &MessageActionOp::Control {
                item_id: "reply:0".into(),
                control_index: 0,
            },
            &page,
        );
        assert_eq!(spoofed, Action::None);

        // Non-existent item_id returns Action::None.
        let missing = resolve_message_action(
            &MessageActionOp::Control {
                item_id: "9999".into(),
                control_index: 0,
            },
            &page,
        );
        assert_eq!(missing, Action::None);
    }
}
