//! Shared media-library projection primitives reused by `Favorites`, `History`,
//! and `WatchLater`.
//!
//! Security & architectural invariants:
//! - Zero Skia drawing, zero manual pixel coordinates.
//! - All covers/posters pass through `MediaImageStore` as opaque `"m:N"` keys.
//! - All 64-bit entity IDs are serialized as strings and matched strictly on the host.

#![forbid(unsafe_code)]

use std::borrow::Cow;

use serde_json::{Value, json};

use crate::{
    bindings::{Program, media_image::MediaImageStore},
    library::{FolderHit, Picker},
    model::{Action, Button, Page, Route},
};

use super::{cover, first, list, normalize_timestamp_ms, num, s, video_id};

pub(super) fn unwrap_action(action: &Action) -> &Action {
    match action {
        Action::Confirm(_, inner) | Action::Input { submit: inner, .. } => unwrap_action(inner),
        other => other,
    }
}

pub(super) fn action_runs(action: &Action, method: &str) -> bool {
    matches!(unwrap_action(action), Action::Run(m, _) if *m == method)
}

pub(super) fn action_contains_method(action: &Action, method: &str) -> bool {
    match action {
        Action::Run(m, _) => *m == method,
        Action::Confirm(_, inner) | Action::Input { submit: inner, .. } => {
            action_contains_method(inner, method)
        }
        Action::Menu(buttons) => buttons
            .iter()
            .any(|b| action_contains_method(&b.action, method)),
        _ => false,
    }
}

pub(super) fn gate_required(page: &Page) -> bool {
    page.extra["authRequired"] == true
}

#[derive(Clone, Copy)]
pub(super) struct RowRef<'a> {
    pub(super) title: &'a str,
    pub(super) image: &'a str,
    pub(super) open: &'a Action,
    pub(super) buttons: &'a [Button],
}

impl<'a> RowRef<'a> {
    pub(super) fn from_folder(hit: &'a FolderHit) -> Self {
        Self {
            title: &hit.title,
            image: &hit.image,
            open: &hit.open,
            buttons: &hit.buttons,
        }
    }

    pub(super) fn route(&self) -> Option<&'a Route> {
        match self.open {
            Action::Go(route) | Action::Replace(route) => Some(route),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Local,
    Cloud,
    Later,
    History,
}

#[derive(Clone, Copy)]
pub(super) struct Video<'a> {
    pub(super) unavailable: bool,
    pub(super) row: RowRef<'a>,
    pub(super) item: &'a Value,
}

impl Video<'_> {
    pub(super) fn author(&self) -> &str {
        first(self.item, &["authorName", "creator"])
    }

    pub(super) fn queue(&self) -> Value {
        let id = self.row.route().map_or("", |r| s(&r.params["videoId"]));
        json!({
            "videoId": if id.is_empty() { video_id(self.item) } else { id },
            "partId": s(&self.item["partId"]),
            "title": self.row.title,
            "authorName": self.author(),
            "authorId": self.item["authorId"],
            "coverId": self.row.image,
            "durationMs": num(&self.item["durationMs"]),
        })
    }
}

pub(super) fn queue_action(start: bool, items: &[Value]) -> Action {
    if items.is_empty() {
        Action::None
    } else {
        Action::Run(
            if start { "ui.playAll" } else { "ui.enqueueAll" },
            json!({ "items": items }),
        )
    }
}

fn is_removal(action: &Action) -> bool {
    matches!(
        unwrap_action(action),
        Action::Run(
            "favorite.removeVideo"
                | "cloudFavorites.deal"
                | "history.remove"
                | "history.cloudRemove"
                | "watchLater.remove",
            _
        )
    )
}

pub(super) fn transfer(action: &Action) -> Option<&Route> {
    match action {
        Action::Go(r) if r.name == "favorites" && num(&r.params["srcFolderId"]) > 0 => Some(r),
        _ => None,
    }
}

/// Ensures cached or fixture-constructed library pages have hydrated `activity`,
/// `folders`, and `calendar` tables matching the active route predicate.
pub(crate) fn hydrate_library_page<'a>(
    vm: &Program,
    route: &Route,
    page: &'a Page,
    loading: bool,
) -> Cow<'a, Page> {
    if gate_required(page) {
        return Cow::Borrowed(page);
    }
    let changed = route.params["tab"] != "cloud"
        && page.extra["_library"]["count"]
            .as_u64()
            .is_some_and(|count| count != list(&page.extra["items"]).len() as u64);
    let incomplete = matches!(route.name, "later" | "history")
        && page.activity.len() != list(&page.extra["items"]).len();
    let needs_restore = ((!page.extra["folders"].is_array()
        && page.folders.nodes.is_empty()
        && page.activity.is_empty()
        && !page.extra["_library"]["count"].is_number()
        && !page.extra["_library"]["index"].is_number()
        && route.params["tab"] != "pgc")
        || changed
        || incomplete)
        && !loading
        && (page.extra["items"].is_array() || page.extra["days"].is_array());
    if needs_restore
        && let Ok(Some((restored, _))) = crate::library::local_view(vm, route, route, page)
    {
        return Cow::Owned(restored);
    }
    Cow::Borrowed(page)
}

pub(super) fn activity_entries(page: &Page) -> Vec<Video<'_>> {
    crate::library::activity_rows(page)
        .map(|(item, hit)| Video {
            unavailable: item["_library"]["unavailable"] == true,
            row: RowRef {
                title: s(&item["title"]),
                image: cover(item),
                open: &hit.open,
                buttons: &hit.remove,
            },
            item,
        })
        .collect()
}

pub(super) fn all_activity_entries(page: &Page) -> Vec<Video<'_>> {
    list(&page.extra["items"])
        .iter()
        .zip(&page.activity)
        .map(|(item, hit)| Video {
            unavailable: item["_library"]["unavailable"] == true,
            row: RowRef {
                title: s(&item["title"]),
                image: cover(item),
                open: &hit.open,
                buttons: &hit.remove,
            },
            item,
        })
        .collect()
}

pub(super) fn video_business_id(v: &Video<'_>) -> Option<String> {
    let route_vid = v.row.route().map_or("", |r| s(&r.params["videoId"]));
    if !route_vid.is_empty() {
        return Some(route_vid.to_owned());
    }
    let vid = video_id(v.item);
    if !vid.is_empty() {
        return Some(vid.to_owned());
    }
    let kid = s(&v.item["kid"]);
    if !kid.is_empty() {
        return Some(kid.to_owned());
    }
    let aid = num(&v.item["aid"]);
    if aid > 0 {
        return Some(format!("av{aid}"));
    }
    let room = v
        .row
        .route()
        .filter(|r| r.name == "live")
        .map(|r| num(&r.params["roomId"]))
        .filter(|id| *id > 0)
        .or_else(|| {
            let r = num(&v.item["roomId"]);
            (r > 0).then_some(r)
        });
    room.map(|room_id| format!("live:{room_id}"))
}

pub(super) fn find_video_by_id<'a>(entries: &[Video<'a>], id: &str) -> Option<Video<'a>> {
    let target_id = id.trim();
    if target_id.is_empty() {
        return None;
    }
    entries
        .iter()
        .copied()
        .find(|v| video_business_id(v).as_deref() == Some(target_id))
}

pub(super) fn project_library_video_item(
    index: usize,
    v: Video<'_>,
    source: Source,
    media_images: &mut MediaImageStore,
) -> Value {
    let item = v.item;
    let invalid = v.unavailable;
    let business = match s(&item["business"]) {
        "pgc" => "pgc",
        "live" => "live",
        "article" => "article",
        _ => "archive",
    };
    let is_live = source == Source::History && business == "live";
    let live_online = is_live && item["liveStatus"] == 1;
    let author_num = num(&item["authorId"]);
    let can_open_author = !is_live
        && !invalid
        && author_num > 0
        && business != "pgc"
        && source != Source::Local;

    let cover_asset = if invalid || v.row.image.is_empty() {
        String::new()
    } else {
        media_images.register_asset(v.row.image)
    };

    let route_vid = v.row.route().map_or("", |r| s(&r.params["videoId"]));
    let item_id = video_business_id(&v).unwrap_or_else(|| format!("row-{index}"));
    let can_play = !invalid && v.row.route().is_some_and(|r| r.name == "detail");
    let transfer_route = v.row.buttons.iter().find_map(|b| transfer(&b.action));
    let media_key = if can_play {
        route_vid.to_owned()
    } else {
        String::new()
    };
    let can_remove = v.row.buttons.iter().any(|b| is_removal(&b.action));
    let has_menu = if invalid {
        can_remove
    } else {
        !v.row.buttons.is_empty()
            || v.row.route().is_some_and(|r| r.name == "detail")
            || author_num > 0
    };

    json!({
        "index": index,
        "id": item_id,
        "mediaKey": media_key,
        "coverAsset": cover_asset,
        "title": v.row.title,
        "author": v.author(),
        "authorId": if author_num > 0 { author_num.to_string() } else { String::new() },
        "canOpenAuthor": can_open_author,
        "durationMs": num(&item["durationMs"]),
        "positionMs": num(&item["positionMs"]).max(num(&item["progressMs"])),
        "playCount": num(&item["playCount"]),
        "watchedAtMs": normalize_timestamp_ms(&item["watchedAt"]),
        "order": num(&item["_library"]["order"]),
        "business": business,
        "badge": s(&item["badge"]),
        "showTitle": s(&item["showTitle"]),
        "watched": item["watched"] == true || item["finished"] == true,
        "unavailable": invalid,
        "liveOnline": live_online,
        "canOpen": !invalid && v.row.open != &Action::None,
        "canPlay": can_play,
        "canOrganize": transfer_route.is_some(),
        "hasMenu": has_menu,
        "canRemove": can_remove,
    })
}

pub(super) fn resolve_video_queue_next(v: Video<'_>) -> Action {
    if v.unavailable || !v.row.route().is_some_and(|r| r.name == "detail") {
        return Action::None;
    }
    Action::Run("queue.insertNext", v.queue())
}

pub(super) fn resolve_video_enqueue(v: Video<'_>) -> Action {
    if v.unavailable || !v.row.route().is_some_and(|r| r.name == "detail") {
        return Action::None;
    }
    queue_action(false, &[v.queue()])
}

pub(super) fn resolve_video_add_watch_later(v: Video<'_>) -> Action {
    if v.unavailable || !v.row.route().is_some_and(|r| r.name == "detail") {
        return Action::None;
    }
    Action::Run(
        "watchLater.add",
        json!({ "videoId": video_id(v.item), "aid": v.item["aid"] }),
    )
}

pub(super) fn resolve_video_block_author(v: Video<'_>) -> Action {
    if v.unavailable || num(&v.item["authorId"]) == 0 {
        return Action::None;
    }
    Action::Run(
        "blocklist.addUp",
        json!({ "mid": v.item["authorId"], "name": v.author() }),
    )
}

pub(super) fn resolve_video_organize(v: Video<'_>, mode: &str) -> Action {
    if v.unavailable || !matches!(mode, "move" | "copy") {
        return Action::None;
    }
    let Some(mut route) = v.row.buttons.iter().find_map(|b| transfer(&b.action)).cloned() else {
        return Action::None;
    };
    route.params["mode"] = json!(mode);
    route.params["sourceTitle"] = json!(v.row.title);
    Action::Go(route)
}

pub(super) fn resolve_video_remove(v: Video<'_>) -> Action {
    v.row
        .buttons
        .iter()
        .find(|b| is_removal(&b.action))
        .map_or(Action::None, |b| unwrap_action(&b.action).clone())
}

pub(super) fn switch_library_top_tab(
    tab: &str,
    picker: bool,
    pending: bool,
    draft: &Picker,
) -> Action {
    if picker {
        return if pending { Action::None } else { draft.tab(tab) };
    }
    let route = match tab {
        "cloud" => Route::new("favorites", json!({ "tab": "cloud" })),
        "later" => Route::root("later"),
        "pgc" => Route::new("favorites", json!({ "tab": "pgc" })),
        _ => Route::new("favorites", json!({ "tab": "local" })),
    };
    Action::Replace(route)
}
