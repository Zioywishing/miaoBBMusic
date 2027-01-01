//! Pure non-drawing data projections and host-authoritative action resolvers
//! organized by business domain.
//!
//! Zero Skia/UiEngine drawing occurs here. No filesystem paths, raw media proxy
//! URLs, cookies, tokens, or credentials ever cross into QuickJS.

#![forbid(unsafe_code)]

use serde_json::{Value, json};

use crate::model::Page;

pub(crate) mod account;
pub(crate) mod card_facts;
pub(crate) mod collection;
pub(crate) mod community;
pub(crate) mod discussion;
pub(crate) mod downloads;
pub(crate) mod drawer;
pub(crate) mod dynamic;
pub(crate) mod favorites;
pub(crate) mod feed;
pub(crate) mod following;
pub(crate) mod groups;
pub(crate) mod history;
pub(crate) mod image_viewer;
pub(crate) mod library;
pub(crate) mod live;
pub(crate) mod me;
pub(crate) mod messages;
pub(crate) mod player;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod space;
pub(crate) mod watch;
pub(crate) mod watch_later;

pub(super) fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

pub(super) fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(super) fn num(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_i64().and_then(|v| u64::try_from(v).ok()))
        .or_else(|| s(value).parse::<u64>().ok())
        .unwrap_or(0)
}

pub(super) fn first<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    for &key in keys {
        let val = s(&value[key]);
        if !val.is_empty() {
            return val;
        }
    }
    ""
}

pub(super) fn cover(item: &Value) -> &str {
    first(item, &["coverResourceId", "coverUrl", "coverId"])
}

pub(super) fn video_id(item: &Value) -> &str {
    first(item, &["videoId", "id", "bvid"])
}

pub(super) fn decimal_id(value: &Value) -> String {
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

pub(super) fn normalize_timestamp_ms(value: &Value) -> u64 {
    let stamp = num(value);
    if stamp == 0 {
        0
    } else if stamp < 1_000_000_000_000 {
        stamp.saturating_mul(1000)
    } else {
        stamp
    }
}

pub(super) fn project_issues(page: &Page) -> Vec<Value> {
    page.issues
        .iter()
        .map(|issue| json!({ "label": issue.label, "detail": issue.detail }))
        .collect()
}
