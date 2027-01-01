//! Pure non-drawing leaf projection helpers shared across community domains
//! (`Following`, `Space`, `Dynamic`, `Article`, `Comments`, `ImageViewer`).
//!
//! Zero Skia/UiEngine drawing, zero Chinese UI copy, zero raw media URLs or
//! credentials exposed to QuickJS.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::{
    bindings::{media_image::MediaImageStore, view::PostLink},
    model::{Action, Page, Route},
};

use super::{decimal_id, first, list, num, s};

/// Validates a public `http://` or `https://` URL safe for clipboard copy or
/// external browser launch. Rejects loopback, unspecified, credentials, and
/// control characters so local media proxy URLs can never leak.
pub(crate) fn public_link(raw: &str) -> Option<reqwest::Url> {
    if raw.contains('\\') || raw.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    let host = url.host_str()?.trim_end_matches('.');
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.to_canonical())
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    {
        return None;
    }
    Some(url)
}

/// Returns `true` when `raw` is a trusted `https://*.bilibili.com` or `b23.tv`
/// URL permitted for external browser launch without extra confirmation.
pub(crate) fn is_trusted_bilibili_url(raw: &str) -> bool {
    let Some(url) = public_link(raw) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    url.scheme() == "https"
        && url.port().is_none()
        && (matches!(host, "bilibili.com" | "b23.tv" | "www.b23.tv")
            || host.ends_with(".bilibili.com"))
}

pub(crate) fn image_url(image: &Value) -> &str {
    if image.is_string() {
        s(image)
    } else {
        s(&image["url"])
    }
}

pub(crate) fn project_image_items(
    raw_images: &Value,
    raw_meta: Option<&Value>,
    media_images: &mut MediaImageStore,
) -> Vec<Value> {
    let pics = list(raw_images);
    pics.iter()
        .enumerate()
        .filter_map(|(i, pic)| {
            let url = image_url(pic);
            if url.is_empty() {
                return None;
            }
            let meta = if pic.is_object() {
                pic
            } else if let Some(arr) = raw_meta {
                &arr[i]
            } else {
                &Value::Null
            };
            let asset_key = media_images.register_asset(url);
            Some(json!({
                "assetKey": asset_key,
                "width": num(&meta["width"]),
                "height": num(&meta["height"]),
                "caption": s(&meta["caption"]),
            }))
        })
        .collect()
}

pub(crate) fn project_emotes(raw: &Value, media_images: &mut MediaImageStore) -> Vec<Value> {
    if let Some(arr) = raw.as_array() {
        arr.iter()
            .filter_map(|item| {
                let text = s(&item["text"]);
                let url = s(&item["url"]);
                if text.is_empty() || url.is_empty() {
                    return None;
                }
                Some(json!({
                    "text": text,
                    "assetKey": media_images.register_asset(url),
                    "size": num(&item["size"]).max(1),
                    "isText": item["isText"] == true,
                }))
            })
            .collect()
    } else if let Some(map) = raw.as_object() {
        map.iter()
            .filter_map(|(key, item)| {
                let text = if !s(&item["text"]).is_empty() {
                    s(&item["text"])
                } else {
                    key.as_str()
                };
                let url = s(&item["url"]);
                if text.is_empty() || url.is_empty() {
                    return None;
                }
                Some(json!({
                    "text": text,
                    "assetKey": media_images.register_asset(url),
                    "size": num(&item["size"]).max(1),
                    "isText": item["isText"] == true,
                }))
            })
            .collect()
    } else {
        Vec::new()
    }
}

pub(crate) fn project_mentions(raw: &Value) -> Value {
    let Some(map) = raw.as_object() else {
        return json!({});
    };
    let mut out = serde_json::Map::new();
    for (name, mid) in map {
        let id = decimal_id(mid);
        if !name.is_empty() && !id.is_empty() && id != "0" {
            out.insert(name.clone(), Value::String(id));
        }
    }
    Value::Object(out)
}

pub(crate) fn project_attachments(v: &Value, media_images: &mut MediaImageStore) -> Vec<Value> {
    let mut out = Vec::new();
    if v["video"].is_object() {
        let video = &v["video"];
        let vid = first(video, &["bvid", "id", "videoId"]);
        if !vid.is_empty() {
            let cover = first(video, &["coverResourceId", "coverUrl", "coverId"]);
            let danmaku_count = [
                num(&video["danmakuCount"]),
                num(&video["danmaku"]),
                num(&video["stat"]["danmaku"]),
            ]
            .into_iter()
            .find(|&n| n > 0)
            .unwrap_or(0);
            out.push(json!({
                "kind": "video",
                "videoId": vid,
                "aid": video["aid"].as_u64().or_else(|| s(&video["aid"]).parse().ok()).filter(|&n| n > 0),
                "title": s(&video["title"]),
                "coverAsset": media_images.register_asset(cover),
                "durationMs": num(&video["durationMs"]),
                "playCount": num(&video["playCount"]),
                "danmakuCount": danmaku_count,
                "authorName": first(video, &["creator", "authorName"]),
                "authorId": decimal_id(&video["authorId"]),
            }));
        }
    }
    if v["live"].is_object() && num(&v["live"]["roomId"]) > 0 {
        let live = &v["live"];
        let cover = first(live, &["coverResourceId", "coverUrl", "coverId"]);
        out.push(json!({
            "kind": "live",
            "roomId": decimal_id(&live["roomId"]),
            "title": s(&live["title"]),
            "coverAsset": media_images.register_asset(cover),
            "uname": s(&live["uname"]),
            "areaName": first(live, &["areaName", "cateName"]),
            "online": num(&live["online"]),
            "liveStatus": num(&live["liveStatus"]),
        }));
    }
    if v["pgc"].is_object() && (num(&v["pgc"]["epId"]) > 0 || num(&v["pgc"]["seasonId"]) > 0) {
        let pgc = &v["pgc"];
        let cover = first(pgc, &["coverResourceId", "coverUrl", "coverId"]);
        out.push(json!({
            "kind": "pgc",
            "epId": decimal_id(&pgc["epId"]),
            "seasonId": decimal_id(&pgc["seasonId"]),
            "title": s(&pgc["title"]),
            "coverAsset": media_images.register_asset(cover),
            "badge": s(&pgc["badge"]),
            "subTitle": first(pgc, &["subTitle", "subtitle"]),
        }));
    }
    out
}

pub(crate) fn project_orig(orig: &Value, media_images: &mut MediaImageStore) -> Option<Value> {
    if !orig.is_object() {
        return None;
    }
    let deleted = orig["deleted"] == true;
    Some(json!({
        "deleted": deleted,
        "deletedReason": s(&orig["deletedReason"]),
        "id": decimal_id(&orig["id"]),
        "authorMid": decimal_id(&orig["authorMid"]),
        "authorName": s(&orig["authorName"]),
        "text": orig["text"].as_str().unwrap_or_default(),
        "emotes": project_emotes(&orig["emotes"], media_images),
        "mentions": project_mentions(&orig["mentions"]),
        "images": project_image_items(&orig["images"], None, media_images),
        "attachments": project_attachments(orig, media_images),
    }))
}

pub(crate) fn project_dynamic_post(
    v: &Value,
    binding: Option<crate::bindings::view::PostBinding>,
    media_images: &mut MediaImageStore,
) -> Value {
    let id = decimal_id(&v["id"]);
    let avatar = first(v, &["authorAvatarUrl", "authorAvatarResourceId"]);
    let can_open_card = binding.map_or(!id.is_empty(), |b| !matches!(b.card, PostLink::None));
    let can_open_comments = binding.map_or(
        !id.is_empty() || (!s(&v["commentIdStr"]).is_empty() && num(&v["commentType"]) > 0),
        |b| !matches!(b.discussion, PostLink::None),
    );
    let can_like = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    let show_orig = v["kind"] == "forward" && v["orig"].is_object();
    json!({
        "id": id,
        "kind": s(&v["kind"]),
        "title": s(&v["title"]),
        "authorMid": decimal_id(&v["authorMid"]),
        "authorName": s(&v["authorName"]),
        "authorAvatarAsset": media_images.register_asset(avatar),
        "pubTimeLabel": s(&v["pubTimeLabel"]),
        "pubTs": num(&v["pubTs"]),
        "text": v["text"].as_str().unwrap_or_default(),
        "emotes": project_emotes(&v["emotes"], media_images),
        "mentions": project_mentions(&v["mentions"]),
        "hasFullArticle": v["hasFullArticle"] == true,
        "images": project_image_items(&v["images"], None, media_images),
        "attachments": project_attachments(v, media_images),
        "orig": if show_orig { project_orig(&v["orig"], media_images) } else { None },
        "liked": v["liked"] == true,
        "likeCount": num(&v["likeCount"]),
        "commentCount": num(&v["commentCount"]),
        "forwardCount": num(&v["forwardCount"]),
        "canOpenCard": can_open_card,
        "canOpenComments": can_open_comments,
        "canLike": can_like,
    })
}

/// Constructs an authoritative `Route("image", ...)` action from native host
/// image objects without exposing raw URLs across the TS intent channel.
pub(crate) fn image_route_action(
    images: &[Value],
    selected: usize,
    dynamic_id: &Value,
    default_caption: &str,
) -> Action {
    let Some(item) = images.get(selected) else {
        return Action::None;
    };
    let url = image_url(item);
    if url.is_empty() {
        return Action::None;
    }
    let mut urls = Vec::new();
    let mut meta = Vec::new();
    let mut index = 0;
    for (i, v) in images.iter().enumerate() {
        let src = image_url(v);
        if src.is_empty() {
            continue;
        }
        if i == selected {
            index = urls.len();
        }
        urls.push(src);
        if v.is_object() {
            let cap = if !s(&v["caption"]).is_empty() {
                s(&v["caption"])
            } else {
                default_caption
            };
            meta.push(json!({
                "caption": cap,
                "width": v["width"],
                "height": v["height"],
                "originalUrl": v["originalUrl"],
            }));
        } else if !default_caption.is_empty() {
            meta.push(json!({ "caption": default_caption }));
        } else {
            meta.push(Value::Null);
        }
    }
    let mut params = json!({
        "url": url,
        "caption": if !s(&item["caption"]).is_empty() { s(&item["caption"]) } else { default_caption },
        "images": urls,
        "index": index,
    });
    if meta.iter().any(Value::is_object) {
        params["imageMeta"] = Value::Array(meta);
    }
    if num(dynamic_id) > 0 {
        params["dynamicId"] = dynamic_id.clone();
    }
    Action::Go(Route::new("image", params))
}

pub(crate) fn dynamic_detail_action(v: &Value) -> Action {
    let id = decimal_id(&v["id"]);
    if id.is_empty() {
        return Action::None;
    }
    let title = s(&v["title"]);
    let mut params = json!({
        "dynamicId": id,
        "title": title,
        "authorName": v["authorName"],
        "authorMid": v["authorMid"],
        "authorAvatarUrl": v["authorAvatarUrl"],
        "commentCount": v["commentCount"],
        "likeCount": v["likeCount"],
        "liked": v["liked"],
        "forwardCount": v["forwardCount"],
        "pubTimeLabel": v["pubTimeLabel"],
        "commentIdStr": v["commentIdStr"],
        "commentType": v["commentType"],
        "kind": v["kind"],
    });
    if !s(&v["text"]).is_empty() {
        params["previewText"] = v["text"].clone();
    }
    if v["video"].is_object() {
        params["aid"] = v["video"]["aid"].clone();
        params["videoId"] = v["video"]["bvid"].clone();
    }
    let route_name = if v["hasFullArticle"] == true && !title.is_empty() {
        "article"
    } else {
        "dynamic"
    };
    Action::Go(Route::new(route_name, params))
}

pub(crate) fn resolve_post_link(v: &Value, link: PostLink) -> Action {
    match link {
        PostLink::None => Action::None,
        PostLink::Video => {
            let vid = first(&v["video"], &["bvid", "id", "videoId"]);
            if vid.is_empty() {
                Action::None
            } else {
                Action::Go(Route::new(
                    "detail",
                    json!({ "videoId": vid, "authorId": v["video"]["authorId"] }),
                ))
            }
        }
        PostLink::Dynamic => dynamic_detail_action(v),
        PostLink::VideoComments => {
            let vid = first(&v["video"], &["bvid", "id", "videoId"]);
            if vid.is_empty() {
                Action::None
            } else {
                Action::Go(Route::new(
                    "detail",
                    json!({
                        "videoId": vid,
                        "authorId": v["video"]["authorId"],
                        "watchSide": "comments",
                        "watchMobile": "comments",
                    }),
                ))
            }
        }
        PostLink::TypedComments => {
            let oid = s(&v["commentIdStr"]);
            let kind = num(&v["commentType"]);
            if oid.is_empty() || kind == 0 {
                return Action::None;
            }
            Action::Go(Route::new(
                "comments",
                json!({
                    "oidStr": oid,
                    "replyType": kind,
                    "authorMid": v["authorMid"],
                    "commentCount": v["commentCount"],
                }),
            ))
        }
        PostLink::AidComments => {
            let aid = num(&v["video"]["aid"]);
            if aid == 0 {
                return Action::None;
            }
            Action::Go(Route::new(
                "comments",
                json!({
                    "oidStr": aid.to_string(),
                    "replyType": 1,
                    "authorMid": v["authorMid"],
                    "commentCount": v["commentCount"],
                }),
            ))
        }
    }
}

pub(crate) fn find_dynamic_in_page<'a>(
    page: &'a Page,
    key: &str,
    dynamic_id: &str,
) -> Option<(usize, &'a Value, Option<crate::bindings::view::PostBinding>)> {
    let target = dynamic_id.trim();
    if target.is_empty() {
        return None;
    }
    list(&page.extra[key])
        .iter()
        .enumerate()
        .find(|(_, item)| decimal_id(&item["id"]) == target)
        .map(|(idx, item)| (idx, item, page.posts.get(idx).copied()))
}

fn trim_url_trailing_punctuation(raw: &str) -> &str {
    let mut trimmed = raw.trim_end_matches(['.', ',', ';', ':', '!', '?', '[', ']']);
    let mut open = 0usize;
    let mut close = 0usize;
    for ch in trimmed.chars() {
        if ch == '(' {
            open += 1;
        } else if ch == ')' {
            close += 1;
        }
    }
    let mut surplus = close.saturating_sub(open);
    while surplus > 0 && trimmed.ends_with(')') {
        trimmed = &trimmed[..trimmed.len() - 1];
        surplus -= 1;
    }
    trimmed
}

fn is_ascii_word_byte(b: Option<u8>) -> bool {
    b.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

/// Extracts the `url_index`-th non-video public HTTP(S) URL from `text` using the
/// exact tokenization rules mirrored in `app/utils/richTextParse.ts`, and maps it
/// to an authoritative `Action` (trusted Bilibili URLs open externally; untrusted
/// public links copy to clipboard). Zero raw URLs ever cross TS -> Rust.
pub(crate) fn resolve_rich_url_at_index(text: &str, url_index: usize) -> Action {
    use std::sync::OnceLock;
    static TOKEN_RE: OnceLock<regex::Regex> = OnceLock::new();
    static BILI_VIDEO_RE: OnceLock<regex::Regex> = OnceLock::new();

    let token_re = TOKEN_RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i:https?)://[^\s\x{3000}-\x{303F}\x{4E00}-\x{9FFF}\x{FF00}-\x{FFEF}<>"'\x{201C}\x{201D}\x{2018}\x{2019}]+|\[[^\[\]\r\n]+\]|BV1[0-9A-Za-z]{9}|(?i:av)[1-9][0-9]{3,11}|@[^\s@:\x{FF1A},\x{FF0C}.\x{3002}!\x{FF01}?\x{FF1F};\x{FF1B}()\x{FF08}\x{FF09}\[\]\x{3010}\x{3011}<>"']+"#,
        )
        .expect("valid rich text regex")
    });
    let bili_video_re = BILI_VIDEO_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)^https://(?:(?:www|m)\.)?bilibili\.com/(?:video/(BV1[0-9a-z]{9}|av[1-9][0-9]{3,11})|bangumi/play/((?:ep|ss)[1-9][0-9]*))(?:[/#?]|$)",
        )
        .expect("valid bili video url regex")
    });

    let bytes = text.as_bytes();
    let mut cursor = 0usize;
    let mut seen_urls = 0usize;
    for m in token_re.find_iter(text) {
        let start = m.start();
        if start < cursor {
            continue;
        }
        let raw = m.as_str();
        let left = start.checked_sub(1).and_then(|i| bytes.get(i).copied());
        if !raw.starts_with('[') && is_ascii_word_byte(left) {
            continue;
        }
        if raw
            .as_bytes()
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"http"))
        {
            let cleaned = trim_url_trailing_punctuation(raw);
            let end = start + cleaned.len();
            if bili_video_re.is_match(cleaned) {
                cursor = end;
                continue;
            }
            if public_link(cleaned).is_none() {
                continue;
            }
            if seen_urls == url_index {
                if is_trusted_bilibili_url(cleaned) {
                    return Action::Run("ui.openUrl", json!({ "url": cleaned }));
                }
                return Action::Run("ui.copy", json!({ "text": cleaned }));
            }
            seen_urls += 1;
            cursor = end;
        } else {
            cursor = m.end();
        }
    }
    Action::None
}

/// Resolves an attachment click (`video`, `live`, `pgc`) on an authoritative
/// host dynamic object (`v` or `v["orig"]`) by its projected `attachment_index`.
pub(crate) fn resolve_attachment_action(v: &Value, attachment_index: usize) -> Action {
    let mut idx = 0usize;
    if v["video"].is_object() {
        let video = &v["video"];
        let vid = first(video, &["bvid", "id", "videoId"]);
        if !vid.is_empty() {
            if idx == attachment_index {
                return Action::Go(Route::new(
                    "detail",
                    json!({
                        "videoId": vid,
                        "authorId": video["authorId"],
                        "tile": video,
                    }),
                ));
            }
            idx += 1;
        }
    }
    if v["live"].is_object() && num(&v["live"]["roomId"]) > 0 {
        if idx == attachment_index {
            return Action::Go(Route::new("live", json!({ "roomId": v["live"]["roomId"] })));
        }
        idx += 1;
    }
    if v["pgc"].is_object()
        && (num(&v["pgc"]["epId"]) > 0 || num(&v["pgc"]["seasonId"]) > 0)
        && idx == attachment_index
    {
        let pgc = &v["pgc"];
        let mut params = json!({});
        if num(&pgc["epId"]) > 0 {
            params["videoId"] = json!(format!("ep{}", num(&pgc["epId"])));
        } else if num(&pgc["seasonId"]) > 0 {
            params["videoId"] = json!(format!("ss{}", num(&pgc["seasonId"])));
        }
        return Action::Go(Route::new("detail", params));
    }
    Action::None
}

/// Resolves a dynamic's authoritative public link (`https://t.bilibili.com/{id}`)
/// to a host clipboard copy action.
pub(crate) fn copy_dynamic_link_action(dynamic_id: &str) -> Action {
    let id = dynamic_id.trim();
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Action::None;
    }
    Action::Run(
        "ui.copy",
        json!({ "text": format!("https://t.bilibili.com/{id}") }),
    )
}

#[cfg(test)]
mod tests {
    use super::resolve_rich_url_at_index;
    use crate::model::Action;

    #[test]
    fn w4fix_b01_resolve_rich_url_with_chinese_mention_does_not_panic() {
        let resolved = resolve_rich_url_at_index("@UP主 https://b23.tv/abc", 0);
        match resolved {
            Action::Run("ui.openUrl", payload) => {
                assert_eq!(payload["url"], "https://b23.tv/abc");
            }
            other => panic!("expected ui.openUrl action, got {other:?}"),
        }
    }
}
