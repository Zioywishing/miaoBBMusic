//! Read-only data projection and host-authoritative action resolution for `Downloads`.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, ui_intents::DownloadActionOp},
    model::{Action, Page, Route},
};

use super::{cover, decimal_id, first, list, num, s, video_id};

const GB: u64 = 1024 * 1024 * 1024;

fn extract_api_code(lower: &str) -> Option<i64> {
    let bytes = lower.as_bytes();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("code") {
        let start = pos + rel;
        let boundary_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let mut i = start + 4;
        if boundary_ok {
            while i < bytes.len() && matches!(bytes[i], b' ' | b':' | b'=') {
                i += 1;
            }
            let num_start = i;
            if i < bytes.len() && bytes[i] == b'-' {
                i += 1;
            }
            let digits_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > digits_start
                && let Ok(code) = lower[num_start..i].parse::<i64>()
            {
                return Some(code);
            }
        }
        pos = start + 4;
    }
    None
}

fn extract_http_status(lower: &str) -> Option<u16> {
    let bytes = lower.as_bytes();
    let mut pos = 0;
    while let Some(rel) = lower[pos..].find("http") {
        let start = pos + rel;
        let boundary_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let mut i = start + 4;
        if boundary_ok && !lower[i..].starts_with("://") && !lower[i..].starts_with("s://") {
            if i < bytes.len() && bytes[i] == b'/' {
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
            }
            while i < bytes.len() && matches!(bytes[i], b' ' | b':' | b'=') {
                i += 1;
            }
            let digits_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i - digits_start == 3
                && let Ok(status) = lower[digits_start..i].parse::<u16>()
                && (100..=599).contains(&status)
            {
                return Some(status);
            }
        }
        pos = start + 4;
    }
    None
}

pub(crate) fn sanitize_download_error(raw: &str) -> (Option<i64>, Option<u16>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None, None);
    }
    let lower = trimmed.to_ascii_lowercase();
    let error_code = extract_api_code(&lower);
    let http_status = extract_http_status(&lower);
    let sensitive = [
        "://",
        "cookie",
        "sessdata",
        "authorization",
        "/home/",
        "/data/",
        "/users/",
    ]
    .iter()
    .any(|key| lower.contains(key))
        || trimmed.contains('\\');
    let error_message = (!sensitive).then(|| trimmed.to_owned());
    (error_code, http_status, error_message)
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
        let (error_code, http_status, error_message) = if status == "failed" {
            sanitize_download_error(s(&item["error"]))
        } else {
            (None, None, None)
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
            "errorCode": error_code,
            "httpStatus": http_status,
            "errorMessage": error_message,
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
        DownloadActionOp::Play { id, title } => {
            let Some(item) = find_item(id).filter(|item| item["status"] == "completed") else {
                return Action::None;
            };
            Action::Play {
                video_id: video_id(item).into(),
                part_id: s(&item["partId"]).into(),
                title: title.clone(),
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
        DownloadActionOp::PlayAll { titles } => {
            // Labels cannot add, omit or reorder items, or supply media identifiers.
            let labels: std::collections::HashMap<_, _> = titles
                .iter()
                .map(|(id, title)| (id.as_str(), title.as_str()))
                .collect();
            let queue: Vec<Value> = list(&page.extra["items"])
                .iter()
                .filter(|item| item["status"] == "completed")
                .map(|item| {
                    let video = video_id(item);
                    let part = s(&item["partId"]);
                    json!({
                        "videoId": video,
                        "partId": if part.is_empty() { format!("{video}-part-1") } else { part.to_owned() },
                        "title": labels.get(decimal_id(&item["id"]).as_str())
                            .copied().unwrap_or_else(|| s(&item["title"])),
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
    fn sanitize_download_error_extracts_raw_codes_and_redacts_sensitive_strings() {
        assert_eq!(
            sanitize_download_error("Bilibili returned API code -101"),
            (
                Some(-101),
                None,
                Some("Bilibili returned API code -101".to_owned())
            )
        );
        assert_eq!(
            sanitize_download_error("HTTP 429 Too Many Requests"),
            (None, Some(429), Some("HTTP 429 Too Many Requests".to_owned()))
        );
        assert_eq!(
            sanitize_download_error("HTTP/1.1 412 Precondition Failed"),
            (
                None,
                Some(412),
                Some("HTTP/1.1 412 Precondition Failed".to_owned())
            )
        );
        assert_eq!(
            sanitize_download_error("code -404 missing"),
            (Some(-404), None, Some("code -404 missing".to_owned()))
        );
        let benign = "分区暂不可用";
        assert_eq!(
            sanitize_download_error(benign),
            (None, None, Some(benign.to_owned()))
        );
        assert_eq!(
            sanitize_download_error("失败 https://127.0.0.1:9999/secret?token=abc"),
            (None, None, None)
        );
        assert_eq!(
            sanitize_download_error("失败 SESSDATA=secret"),
            (None, None, None)
        );
        assert_eq!(
            sanitize_download_error("Cookie: foo=bar code -401"),
            (Some(-401), None, None)
        );
        assert_eq!(
            sanitize_download_error("Authorization: Bearer secret"),
            (None, None, None)
        );
        assert_eq!(
            sanitize_download_error("open /home/user/cache/a.mp4 failed"),
            (None, None, None)
        );
        assert_eq!(
            sanitize_download_error("open /data/user/0/app/a.mp4 failed"),
            (None, None, None)
        );
        assert_eq!(
            sanitize_download_error("open /Users/alice/a.mp4 failed"),
            (None, None, None)
        );
        assert_eq!(
            sanitize_download_error("open C:\\Users\\alice\\a.mp4 failed"),
            (None, None, None)
        );
    }

    #[test]
    fn playback_labels_do_not_authorize_or_reorder_tasks() {
        let mut page = Page::default();
        page.extra = json!({"items":[
            {"id":"a","status":"completed","videoId":"BV1A","partId":"p1"},
            {"id":"b","status":"failed","videoId":"BV1B"},
            {"id":"c","status":"completed","videoId":"BV1C"}
        ]});
        let play = |id: &str| {
            resolve_download_action(
                &DownloadActionOp::Play {
                    id: id.into(),
                    title: "part".into(),
                },
                &page,
            )
        };
        assert_eq!(play("b"), Action::None);
        assert_eq!(play("missing"), Action::None);
        assert!(
            matches!(play("a"), Action::Play { video_id, part_id, title, .. }
            if video_id == "BV1A" && part_id == "p1" && title == "part")
        );
        let op = DownloadActionOp::PlayAll {
            titles: vec![
                ("c".into(), "third".into()),
                ("b".into(), "second".into()),
                ("a".into(), "first".into()),
            ],
        };
        let Action::Run("ui.playAll", queue) = resolve_download_action(&op, &page) else {
            panic!("missing playback queue");
        };
        assert_eq!(list(&queue["items"]).len(), 2);
        assert_eq!(queue["items"][0]["title"], "first");
        assert_eq!(queue["items"][1]["title"], "third");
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
                    "speedBytesPerSec": 1024,
                    "error": "ignored on non-failed item"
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
        assert!(
            proj["items"][0]["coverAsset"]
                .as_str()
                .unwrap()
                .starts_with("m:")
        );
        assert!(proj["items"][0].get("errorKind").is_none());
        assert!(proj["items"][0]["errorCode"].is_null());
        assert!(proj["items"][0]["httpStatus"].is_null());
        assert!(proj["items"][0]["errorMessage"].is_null());
        assert_eq!(proj["items"][1]["mode"], "audio");
        assert_eq!(proj["items"][1]["errorCode"], -401);
        assert!(proj["items"][1]["httpStatus"].is_null());
        assert_eq!(
            proj["items"][1]["errorMessage"],
            "Bilibili returned API code -401"
        );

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
}
