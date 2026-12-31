//! Pure non-drawing Rust read-only projections and closed-enum action resolvers
//! for M4 pure TS Signals pages (`Favorites`, `History`, `WatchLater`).
//!
//! Security & architectural invariants:
//! - Zero Skia drawing, zero manual pixel coordinates, zero legacy `Row::Shelf`.
//! - All covers/posters pass through `MediaImageStore` as opaque `"m:N"` keys.
//! - All 64-bit entity IDs are serialized as strings and matched strictly on the host.
//! - `CardMenus` caches finite VM menu templates without retaining row or action payloads.

#![forbid(unsafe_code)]

use std::{borrow::Cow, collections::HashMap};

use serde_json::{Value, json};

use crate::{
    bindings::{
        Program,
        media_image::MediaImageStore,
        ui_intents::{FavoritesActionOp, HistoryActionOp, WatchLaterActionOp},
    },
    library::{FolderHit, MenuSlot, Picker},
    model::{Action, Button, Page, Route},
};

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn n(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| s(value).parse().ok())
        .unwrap_or(0)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn first<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|key| s(&value[*key]))
        .find(|v| !v.is_empty())
        .unwrap_or("")
}

fn cover(item: &Value) -> &str {
    first(item, &["coverResourceId", "coverUrl", "coverId"])
}

fn video_id(item: &Value) -> &str {
    first(item, &["videoId", "id", "bvid"])
}

fn normalize_timestamp_ms(value: &Value) -> u64 {
    let stamp = n(value);
    if stamp == 0 {
        0
    } else if stamp < 1_000_000_000_000 {
        stamp.saturating_mul(1000)
    } else {
        stamp
    }
}

fn leading_count(text: &str) -> u64 {
    text.split(|c: char| !c.is_ascii_digit())
        .find(|part| !part.is_empty())
        .and_then(|part| part.parse::<u64>().ok())
        .unwrap_or(0)
}

fn unwrap_action(action: &Action) -> &Action {
    match action {
        Action::Confirm(_, inner) | Action::Input { submit: inner, .. } => unwrap_action(inner),
        other => other,
    }
}

fn action_runs(action: &Action, method: &str) -> bool {
    matches!(unwrap_action(action), Action::Run(m, _) if *m == method)
}

fn action_contains_method(action: &Action, method: &str) -> bool {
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

fn button_has_cloud_edit(btn: &Button, field: &str) -> bool {
    match &btn.action {
        Action::Input { submit, .. } => {
            matches!(&**submit, Action::Run("cloudFavorites.edit", body) if body[field] == "$input")
        }
        Action::Confirm(_, inner) if field == "isPrivate" => {
            matches!(&**inner, Action::Run("cloudFavorites.edit", body) if body["isPrivate"].is_boolean())
        }
        _ => false,
    }
}

fn gate_required(page: &Page) -> bool {
    page.extra["authRequired"] == true
}

fn history_query(route: &Route) -> &str {
    first(&route.params, &["keyword", "query"])
}

fn reset_history(route: &Route) -> Action {
    let mut params = json!({
        "tab": route.params["tab"],
        "business": route.params["business"],
    });
    if !history_query(route).is_empty() {
        params["keyword"] = Value::Null;
    }
    Action::Replace(Route::new("history", params))
}

#[derive(Clone, Copy)]
struct RowRef<'a> {
    title: &'a str,
    image: &'a str,
    open: &'a Action,
    buttons: &'a [Button],
}

impl<'a> RowRef<'a> {
    fn from_folder(hit: &'a FolderHit) -> Self {
        Self {
            title: &hit.title,
            image: &hit.image,
            open: &hit.open,
            buttons: &hit.buttons,
        }
    }

    fn route(&self) -> Option<&'a Route> {
        match self.open {
            Action::Go(route) | Action::Replace(route) => Some(route),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum Source {
    Local,
    Cloud,
    Later,
    History,
}

#[derive(Clone, Copy)]
struct Video<'a> {
    unavailable: bool,
    row: RowRef<'a>,
    item: &'a Value,
}

impl Video<'_> {
    fn author(&self) -> &str {
        first(self.item, &["authorName", "creator"])
    }

    fn queue(&self) -> Value {
        let id = self.row.route().map_or("", |r| s(&r.params["videoId"]));
        json!({
            "videoId": if id.is_empty() { video_id(self.item) } else { id },
            "partId": s(&self.item["partId"]),
            "title": self.row.title,
            "authorName": self.author(),
            "authorId": self.item["authorId"],
            "coverId": self.row.image,
            "durationMs": n(&self.item["durationMs"]),
        })
    }
}

fn queue_action(start: bool, items: &[Value]) -> Action {
    if items.is_empty() {
        Action::None
    } else {
        Action::Run(
            if start { "ui.playAll" } else { "ui.enqueueAll" },
            json!({ "items": items }),
        )
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum Removal {
    None,
    Folder,
    LocalHistory,
    CloudHistory,
    Later,
}

fn removal(action: &Action) -> Removal {
    match action {
        Action::Confirm(_, inner) => removal(inner),
        Action::Run("favorite.removeVideo" | "cloudFavorites.deal", _) => Removal::Folder,
        Action::Run("history.remove", _) => Removal::LocalHistory,
        Action::Run("history.cloudRemove", _) => Removal::CloudHistory,
        Action::Run("watchLater.remove", _) => Removal::Later,
        _ => Removal::None,
    }
}

fn transfer(action: &Action) -> Option<&Route> {
    match action {
        Action::Go(r) if r.name == "favorites" && n(&r.params["srcFolderId"]) > 0 => Some(r),
        _ => None,
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq, serde::Serialize)]
struct Capabilities {
    source: Source,
    playable: bool,
    author: bool,
    queue: bool,
    organize: bool,
    remove: Removal,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum CardIntent {
    Next,
    Enqueue,
    Add,
    Space,
    Block,
    Move,
    Copy,
    Delete,
}

#[derive(serde::Deserialize)]
struct Choice {
    label: String,
    action: CardIntent,
    #[serde(default, rename = "confirmPrefix")]
    confirm_prefix: String,
    #[serde(default, rename = "confirmSuffix")]
    confirm_suffix: String,
}

#[derive(serde::Deserialize)]
struct CardMenu {
    items: Vec<Choice>,
}

/// Finite presentation templates per VM. Never retains a row, author, address or action payload.
#[derive(Default)]
pub(crate) struct CardMenus(HashMap<Capabilities, CardMenu>);

impl CardMenus {
    fn bind(
        &mut self,
        vm: &Program,
        v: Video<'_>,
        source: Source,
        queue: bool,
    ) -> anyhow::Result<Action> {
        let organize = v.row.buttons.iter().find_map(|b| transfer(&b.action));
        let delete = v
            .row
            .buttons
            .iter()
            .find(|b| !matches!(removal(&b.action), Removal::None));
        let caps = Capabilities {
            source,
            playable: v.row.route().is_some_and(|r| r.name == "detail"),
            author: n(&v.item["authorId"]) > 0,
            queue,
            organize: organize.is_some(),
            remove: delete.map_or(Removal::None, |b| removal(&b.action)),
        };
        let menu = match self.0.entry(caps) {
            std::collections::hash_map::Entry::Occupied(hit) => hit.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let mut event = json!(caps);
                event["op"] = "library".into();
                slot.insert(vm.tile_menu(&event)?)
            }
        };
        let mut options = Vec::with_capacity(menu.items.len());
        for choice in &menu.items {
            use CardIntent::*;
            let action = match choice.action {
                Next if caps.playable && queue => Action::Run("queue.insertNext", v.queue()),
                Enqueue if caps.playable && queue => queue_action(false, &[v.queue()]),
                Add if caps.playable => Action::Run(
                    "watchLater.add",
                    json!({ "videoId": video_id(v.item), "aid": v.item["aid"] }),
                ),
                Space if caps.author => {
                    Action::Go(Route::new("space", json!({ "mid": v.item["authorId"] })))
                }
                Block if caps.author => Action::Confirm(
                    format!(
                        "{}{}{}",
                        choice.confirm_prefix,
                        v.author(),
                        choice.confirm_suffix
                    ),
                    Box::new(Action::Run(
                        "blocklist.addUp",
                        json!({ "mid": v.item["authorId"], "name": v.author() }),
                    )),
                ),
                Move | Copy => {
                    let Some(mut route) = organize.cloned() else {
                        anyhow::bail!("missing folder target");
                    };
                    route.params["mode"] = if matches!(choice.action, Move) {
                        "move"
                    } else {
                        "copy"
                    }
                    .into();
                    route.params["sourceTitle"] = json!(v.row.title);
                    Action::Go(route)
                }
                Delete if delete.is_some() => delete.unwrap().action.clone(),
                _ => anyhow::bail!("invalid card binding"),
            };
            options.push(Button::new(&choice.label, action));
        }
        options.extend(
            v.row
                .buttons
                .iter()
                .filter(|b| {
                    matches!(removal(&b.action), Removal::None) && transfer(&b.action).is_none()
                })
                .cloned(),
        );
        Ok(if options.is_empty() {
            Action::None
        } else {
            Action::Menu(options)
        })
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

fn activity_entries(page: &Page) -> Vec<Video<'_>> {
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

fn folder_paths<'a>(node: &'a Value, prefix: &str, out: &mut Vec<(&'a Value, String)>) {
    if !node.is_object() {
        return;
    }
    let name = s(&node["name"]);
    let path = if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix} / {name}")
    };
    out.push((node, path.clone()));
    for child in list(&node["children"]) {
        folder_paths(child, &path, out);
    }
}

fn active_local_folder_id<'a>(route: &'a Route, page: &'a Page) -> &'a str {
    page.extra["folderId"]
        .as_str()
        .unwrap_or_else(|| s(&route.params["folderId"]))
}

fn local_entries(page: &Page) -> Vec<Video<'_>> {
    let lookup: HashMap<_, _> = list(&page.extra["favoriteVideos"])
        .iter()
        .map(|item| (video_id(item), item))
        .collect();
    page.folders
        .videos
        .iter()
        .filter_map(|hit| {
            let row = RowRef::from_folder(hit);
            let item = *lookup.get(s(&row.route()?.params["videoId"]))?;
            Some(Video {
                row,
                item,
                unavailable: item["invalid"] == true,
            })
        })
        .collect()
}

fn cloud_entries(page: &Page) -> Vec<Video<'_>> {
    page.folders
        .videos
        .iter()
        .zip(list(&page.extra["items"]))
        .map(|(hit, item)| Video {
            unavailable: hit.open == Action::None,
            row: RowRef::from_folder(hit),
            item,
        })
        .collect()
}

fn video_business_id(v: &Video<'_>) -> Option<String> {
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
    let aid = n(&v.item["aid"]);
    if aid > 0 {
        return Some(format!("av{aid}"));
    }
    let room = v
        .row
        .route()
        .filter(|r| r.name == "live")
        .map(|r| n(&r.params["roomId"]))
        .filter(|id| *id > 0)
        .or_else(|| {
            let r = n(&v.item["roomId"]);
            (r > 0).then_some(r)
        });
    room.map(|room_id| format!("live:{room_id}"))
}

fn find_video_by_id<'a>(entries: &[Video<'a>], id: &str) -> Option<Video<'a>> {
    let target_id = id.trim();
    if target_id.is_empty() {
        return None;
    }
    entries
        .iter()
        .copied()
        .find(|v| video_business_id(v).as_deref() == Some(target_id))
}

fn picker_row_business_id(row: &FolderHit, page: &Page) -> Option<String> {
    if let Some(fid) = RowRef::from_folder(row)
        .route()
        .map(|r| s(&r.params["folderId"]))
        .filter(|v| !v.is_empty())
    {
        return Some(fid.to_owned());
    }
    for btn in &row.buttons {
        let inner = match &btn.action {
            Action::Confirm(_, inner) => inner.as_ref(),
            other => other,
        };
        match inner {
            Action::Run("favorite.addVideo" | "favorite.removeVideo", body) => {
                let fid = s(&body["folderId"]);
                if !fid.is_empty() {
                    return Some(fid.to_owned());
                }
            }
            Action::Run("cloudFavorites.deal", body) => {
                let fid = list(&body["addFolderIds"])
                    .first()
                    .or_else(|| list(&body["delFolderIds"]).first())
                    .map(n)
                    .unwrap_or(0);
                if fid > 0 {
                    return Some(fid.to_string());
                }
            }
            Action::Run(
                "cloudFavorites.copyResources" | "cloudFavorites.moveResources",
                body,
            ) => {
                let fid = n(&body["targetFolderId"]);
                if fid > 0 {
                    return Some(fid.to_string());
                }
            }
            _ => {}
        }
    }
    if let Some(folder) = list(&page.extra["folders"]).get(row.source) {
        let fid_str = s(&folder["id"]);
        if !fid_str.is_empty() {
            return Some(fid_str.to_owned());
        }
        let fid_num = n(&folder["id"]);
        if fid_num > 0 {
            return Some(fid_num.to_string());
        }
    }
    None
}

fn project_video_item(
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
    let author_num = n(&item["authorId"]);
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
    let media_key = if !invalid && v.row.route().is_some_and(|r| r.name == "detail") {
        route_vid.to_owned()
    } else {
        String::new()
    };
    let can_remove = v
        .row
        .buttons
        .iter()
        .any(|b| !matches!(removal(&b.action), Removal::None));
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
        "durationMs": n(&item["durationMs"]),
        "positionMs": n(&item["positionMs"]),
        "playCount": n(&item["playCount"]),
        "watchedAtMs": normalize_timestamp_ms(&item["watchedAt"]),
        "order": n(&item["_library"]["order"]),
        "business": business,
        "badge": s(&item["badge"]),
        "showTitle": s(&item["showTitle"]),
        "watched": item["watched"] == true,
        "unavailable": invalid,
        "liveOnline": live_online,
        "canOpen": !invalid && v.row.open != &Action::None,
        "hasMenu": has_menu,
        "canRemove": can_remove,
    })
}

fn is_external_cloud(route: &Route, page: &Page) -> bool {
    if page.extra["_access"]["external"] == true {
        return true;
    }
    route.name == "favorites"
        && s(&route.params["tab"]) == "cloud"
        && route.params["readOnly"] == true
        && route.params["subscribed"] != true
        && n(&route.params["folderId"]) > 0
}

fn is_organize_mode(route: &Route) -> bool {
    n(&route.params["srcFolderId"]) > 0
}

fn is_picker_mode(route: &Route, page: &Page) -> bool {
    (!s(&route.params["pick"]).is_empty() || is_organize_mode(route)) && !gate_required(page)
}

fn read_picker(vm: &Program, route: &Route, page: &Page, pending: bool, loading: bool) -> Picker {
    Picker::read(
        vm,
        &route.params,
        page.folders.nodes.iter().map(|r| r.buttons.first()),
        pending,
        loading,
    )
    .unwrap_or_default()
}

fn cloud_folder_capabilities(
    folder: &Value,
    node: Option<&FolderHit>,
    page: Option<&Page>,
    external: bool,
) -> Value {
    let buttons = node.map_or(&[][..], |hit| hit.buttons.as_slice());
    let collected = folder["ownership"] == "collected";
    let is_default = folder["isDefault"] == true;
    let has_folder = folder.is_object();
    let menu_has_edits = page.is_none_or(|p| {
        p.folders.menu.is_empty()
            || p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Edits(_)))
    });
    let menu_has_delete = page.is_none_or(|p| {
        p.folders.menu.is_empty()
            || p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Delete(_)))
    });
    let menu_has_detach = page.is_none_or(|p| {
        p.folders.menu.is_empty()
            || p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Detach))
    });
    let can_edit_title = menu_has_edits
        && (buttons.iter().any(|b| button_has_cloud_edit(b, "title"))
            || (!external && !collected && !is_default && has_folder && buttons.is_empty()));
    let can_edit_intro = menu_has_edits
        && (buttons.iter().any(|b| button_has_cloud_edit(b, "intro"))
            || (!external && !collected && has_folder && buttons.is_empty()));
    let can_toggle_privacy = menu_has_edits
        && (buttons.iter().any(|b| button_has_cloud_edit(b, "isPrivate"))
            || (!external && !collected && has_folder && buttons.is_empty()));
    let can_delete = menu_has_delete
        && (buttons
            .iter()
            .any(|b| action_runs(&b.action, "cloudFavorites.delete"))
            || (!external && !collected && !is_default && has_folder && buttons.is_empty()));
    let menu_bound_unsub = page.is_some_and(|p| {
        p.folders.menu.iter().any(|slot| {
            matches!(slot, MenuSlot::Bound(b) if action_runs(&b.action, "cloudFavorites.unsubscribe"))
        })
    });
    let can_unsubscribe = menu_bound_unsub
        || (menu_has_detach
            && (buttons
                .iter()
                .any(|b| action_runs(&b.action, "cloudFavorites.unsubscribe"))
                || (collected && buttons.is_empty())));
    let can_import_local = match page {
        Some(p) => {
            p.folders.menu.iter().any(|slot| {
                matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "cloudFavorites.importLocal"))
            }) || (p.folders.menu.is_empty()
                && (n(&folder["mediaCount"]) > 0 || n(&p.extra["mediaCount"]) > 0))
        }
        None => n(&folder["mediaCount"]) > 0,
    };
    let can_export_m3u8 = page.is_some_and(|p| {
        p.folders.menu.iter().any(|slot| {
            matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "library.exportM3u8"))
        })
    });
    let can_refresh = match page {
        Some(p) => {
            p.folders
                .menu
                .iter()
                .any(|slot| matches!(slot, MenuSlot::Bound(b) if b.action == Action::Refresh))
                || (p.folders.menu.is_empty() && (has_folder || n(&p.extra["folderId"]) > 0))
        }
        None => true,
    };

    json!({
        "canEditTitle": can_edit_title,
        "canEditIntro": can_edit_intro,
        "canTogglePrivacy": can_toggle_privacy,
        "canDelete": can_delete,
        "canUnsubscribe": can_unsubscribe,
        "canImportLocal": can_import_local,
        "canExportM3u8": can_export_m3u8,
        "canRefresh": can_refresh,
    })
}

/// Builds the read-only `FavoritesProjection` JSON for M4 `Favorites` (all 5 modes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn favorites_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let hydrated = hydrate_library_page(vm, route, page, loading);
    let page = hydrated.as_ref();
    let tab = s(&route.params["tab"]);
    let gate = gate_required(page);
    let organize = is_organize_mode(route);
    let picker = is_picker_mode(route, page);
    let mode = if picker {
        "picker"
    } else if tab == "cloud" {
        "cloud"
    } else if tab == "pgc" {
        "pgc"
    } else if tab == "timeline" {
        "timeline"
    } else {
        "local"
    };

    let mut local_payload = Value::Null;
    let mut cloud_payload = Value::Null;
    let mut picker_payload = Value::Null;
    let mut pgc_payload = Value::Null;
    let mut timeline_payload = Value::Null;

    match mode {
        "picker" => {
            let cloud = tab == "cloud";
            let kind = if !organize {
                "pick"
            } else {
                match s(&route.params["mode"]) {
                    "move" => "move",
                    "copy" => "copy",
                    _ => "transfer",
                }
            };
            let draft = if !organize {
                read_picker(vm, route, page, pending, loading)
            } else {
                Picker::default()
            };
            let mut local_nodes = Vec::new();
            if !cloud {
                folder_paths(&page.extra["favorites"], "", &mut local_nodes);
            }
            let entries = &page.folders.nodes;
            let picker_loading = entries.is_empty() && loading;
            let rows: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let fid =
                        picker_row_business_id(row, page).unwrap_or_else(|| index.to_string());
                    let media_count = if cloud {
                        list(&page.extra["folders"])
                            .get(row.source)
                            .and_then(|f| f["mediaCount"].as_u64())
                            .unwrap_or_else(|| {
                                leading_count(row.meta.rsplit(" \u{00b7} ").next().unwrap_or(&row.meta))
                            })
                    } else {
                        local_nodes
                            .iter()
                            .find(|(node, _)| s(&node["id"]) == fid)
                            .filter(|(node, _)| node["videoIds"].is_array())
                            .map(|(node, _)| list(&node["videoIds"]).len() as u64)
                            .unwrap_or_else(|| leading_count(&row.meta))
                    };
                    let (checked, can_click) = if organize {
                        let has_action = match kind {
                            "move" => row.buttons.iter().any(|b| {
                                action_runs(&b.action, "cloudFavorites.moveResources")
                            }),
                            "copy" => row.buttons.iter().any(|b| {
                                action_runs(&b.action, "cloudFavorites.copyResources")
                            }),
                            _ => !row.buttons.is_empty(),
                        };
                        (false, has_action)
                    } else {
                        let (sel, act) = draft
                            .choices
                            .get(index)
                            .cloned()
                            .unwrap_or((false, Action::None));
                        (sel, act != Action::None)
                    };
                    json!({
                        "index": index,
                        "id": fid,
                        "title": row.title,
                        "mediaCount": media_count,
                        "checked": checked,
                        "isPrivate": row.private,
                        "disabled": pending || !can_click,
                    })
                })
                .collect();
            let (can_cancel, can_submit) = draft
                .buttons
                .as_ref()
                .map_or((false, false), |(cancel, submit)| {
                    (*cancel != Action::None, *submit != Action::None)
                });
            picker_payload = json!({
                "cloud": cloud,
                "kind": kind,
                "organize": organize,
                "sourceTitle": s(&route.params["sourceTitle"]),
                "canSubmit": !pending && can_submit,
                "canCancel": !pending && can_cancel,
                "canCreate": organize && !page.folders.create.is_empty(),
                "error": !picker_loading && entries.is_empty() && page.extra["pickerError"] == true,
                "loading": picker_loading,
                "pending": pending,
                "rows": rows,
            });
        }
        "cloud" => {
            if !gate {
                let external = is_external_cloud(route, page);
                let raw_folders = list(&page.extra["folders"]);
                let folder_rows: Vec<_> = page
                    .folders
                    .nodes
                    .iter()
                    .filter_map(|node| Some((raw_folders.get(node.source)?, node)))
                    .collect();
                let param_fid = n(&route.params["folderId"]);
                let selected = page.extra["folderId"]
                    .as_u64()
                    .or_else(|| s(&page.extra["folderId"]).parse().ok())
                    .unwrap_or(param_fid);
                let current = folder_rows
                    .iter()
                    .find(|(f, _)| n(&f["id"]) == selected)
                    .copied();
                let created_count = folder_rows
                    .iter()
                    .filter(|(f, _)| f["ownership"] != "collected")
                    .count();
                let subscribed_count = folder_rows.len().saturating_sub(created_count);
                let mut ordered_folders = Vec::with_capacity(folder_rows.len());
                for collected in [false, true] {
                    for &(folder, node) in folder_rows
                        .iter()
                        .filter(|(f, _)| (f["ownership"] == "collected") == collected)
                    {
                        let fid = n(&folder["id"]);
                        let cover_asset = if node.image.is_empty() {
                            String::new()
                        } else {
                            media_images.register_asset(&node.image)
                        };
                        let capabilities =
                            cloud_folder_capabilities(folder, Some(node), None, external);
                        ordered_folders.push(json!({
                            "id": fid.to_string(),
                            "title": node.title,
                            "intro": s(&folder["intro"]),
                            "ownerName": s(&folder["ownerName"]),
                            "mediaCount": n(&folder["mediaCount"]),
                            "coverAsset": cover_asset,
                            "active": fid == selected,
                            "isPrivate": folder["isPrivate"] == true,
                            "subscribed": collected,
                            "capabilities": capabilities,
                        }));
                    }
                }
                let current_folder = current.map_or(&Value::Null, |(f, _)| f);
                let detail_title = if !s(&current_folder["title"]).is_empty() {
                    s(&current_folder["title"])
                } else {
                    s(&page.extra["title"])
                };
                let detail_owner_name = if !s(&current_folder["ownerName"]).is_empty() {
                    s(&current_folder["ownerName"])
                } else {
                    s(&page.extra["ownerName"])
                };
                let detail_subscribed = current_folder["ownership"] == "collected"
                    || page.extra["isSubscribed"] == true
                    || route.params["subscribed"] == true;
                let media_count = current_folder["mediaCount"]
                    .as_u64()
                    .unwrap_or_else(|| n(&page.extra["mediaCount"]));
                let detail_intro = if !s(&current_folder["intro"]).is_empty() {
                    s(&current_folder["intro"])
                } else {
                    s(&page.extra["intro"])
                };
                let detail_capabilities = cloud_folder_capabilities(
                    current_folder,
                    current.map(|(_, node)| node),
                    Some(page),
                    external,
                );
                let keyword = s(&route.params["keyword"]);
                let active_order = match s(&route.params["order"]) {
                    "view" => "view",
                    "pubtime" => "pubtime",
                    _ => "mtime",
                };
                let entries = cloud_entries(page);
                let videos: Vec<Value> = entries
                    .iter()
                    .enumerate()
                    .map(|(idx, &v)| project_video_item(idx, v, Source::Cloud, media_images))
                    .collect();
                cloud_payload = json!({
                    "external": external,
                    "folders": ordered_folders,
                    "createdCount": created_count,
                    "subscribedCount": subscribed_count,
                    "activeFolderId": if selected > 0 { selected.to_string() } else { String::new() },
                    "hasFolderParam": param_fid > 0,
                    "detailTitle": detail_title,
                    "detailOwnerName": detail_owner_name,
                    "detailSubscribed": detail_subscribed,
                    "detailIntro": detail_intro,
                    "detailPrivate": current_folder["isPrivate"] == true,
                    "mediaCount": media_count,
                    "canCreate": !page.folders.create.is_empty(),
                    "detailCapabilities": detail_capabilities,
                    "keyword": keyword,
                    "activeOrder": active_order,
                    "videos": videos,
                    "resourcesError": page.extra["resourcesError"] == true,
                    "loading": loading && current.is_none() && entries.is_empty(),
                    "hasMore": page.next.is_some(),
                });
            }
        }
        "pgc" => {
            let follow_type = match n(&route.params["followType"]) {
                2 => 2u8,
                _ => 1u8,
            };
            let follow_status = (n(&route.params["followStatus"]) as u8).min(3);
            let entries = list(&page.extra["items"]);
            let records = entries.len();
            let pgc_loading = loading && records == 0;
            let total = page.extra["total"]
                .as_u64()
                .or_else(|| s(&page.extra["total"]).parse::<u64>().ok())
                .unwrap_or(records as u64);
            let items: Vec<Value> = if gate || pgc_loading {
                Vec::new()
            } else {
                entries
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let season_id = n(&item["seasonId"]);
                        let raw_cover = cover(item);
                        let cover_asset = if raw_cover.is_empty() {
                            String::new()
                        } else {
                            media_images.register_asset(raw_cover)
                        };
                        json!({
                            "index": index,
                            "seasonId": season_id.to_string(),
                            "mediaKey": if season_id > 0 { format!("ss{season_id}") } else { String::new() },
                            "title": s(&item["title"]),
                            "coverAsset": cover_asset,
                            "seasonTypeName": s(&item["seasonTypeName"]),
                            "indexShow": s(&item["indexShow"]),
                            "rawProgress": s(&item["progress"]),
                            "followStatus": n(&item["followStatus"]),
                        })
                    })
                    .collect()
            };
            pgc_payload = json!({
                "authRequired": gate,
                "followType": follow_type,
                "followStatus": follow_status,
                "total": total,
                "loading": !gate && pgc_loading,
                "hasMore": page.next.is_some(),
                "items": items,
            });
        }
        "timeline" => {
            let timeline_type = match n(&route.params["timelineType"]) {
                4 => 4u8,
                _ => 1u8,
            };
            let days = list(&page.extra["days"]);
            let req_date = s(&route.params["date"]);
            let selected_idx = page.extra["_library"]["index"]
                .as_u64()
                .map(|v| v as usize)
                .filter(|&i| i < days.len())
                .or_else(|| {
                    if req_date.is_empty() {
                        None
                    } else {
                        days.iter().position(|d| s(&d["date"]) == req_date)
                    }
                })
                .or_else(|| days.iter().position(|d| d["isToday"] == true))
                .unwrap_or(0);
            let selected_date = days
                .get(selected_idx)
                .map(|d| s(&d["date"]))
                .unwrap_or(req_date);
            let projected_days: Vec<Value> = days
                .iter()
                .map(|day| {
                    json!({
                        "date": s(&day["date"]),
                        "dayOfWeek": n(&day["dayOfWeek"]),
                        "isToday": day["isToday"] == true,
                        "episodeCount": list(&day["episodes"]).len(),
                    })
                })
                .collect();
            let episodes = days
                .get(selected_idx)
                .map_or(&[][..], |d| list(&d["episodes"]));
            let items: Vec<Value> = page
                .calendar
                .iter()
                .enumerate()
                .filter_map(|(index, slot)| {
                    let item = episodes.get(slot.index)?;
                    let raw_cover = cover(item);
                    let cover_asset = if raw_cover.is_empty() {
                        String::new()
                    } else {
                        media_images.register_asset(raw_cover)
                    };
                    let media_key = match &slot.action {
                        Action::Go(r) | Action::Replace(r) if r.name == "detail" => {
                            s(&r.params["videoId"]).to_owned()
                        }
                        _ => String::new(),
                    };
                    Some(json!({
                        "index": index,
                        "mediaKey": media_key,
                        "title": s(&item["title"]),
                        "coverAsset": cover_asset,
                        "pubTime": s(&item["pubTime"]),
                        "stateText": slot.state,
                        "published": slot.published,
                        "followsText": s(&item["follows"]),
                    }))
                })
                .collect();
            timeline_payload = json!({
                "timelineType": timeline_type,
                "selectedDate": selected_date,
                "days": projected_days,
                "loading": loading && days.is_empty(),
                "items": items,
            });
        }
        _ => {
            let folder_list = &page.folders.nodes;
            let active_id = active_local_folder_id(route, page);
            let has_folder_param = !s(&route.params["folderId"]).is_empty();
            let root_id = s(&page.extra["favorites"]["id"]);
            let mut paths = Vec::new();
            folder_paths(&page.extra["favorites"], "", &mut paths);
            let (selected_node, selected_path) = paths
                .iter()
                .find(|(node, _)| s(&node["id"]) == active_id)
                .map_or(
                    (&page.extra["favorites"], s(&page.extra["favorites"]["name"])),
                    |(node, p)| (*node, p.as_str()),
                );
            let can_create = page
                .folders
                .create
                .first()
                .is_some_and(|b| b.action != Action::None);
            let can_create_child = page
                .folders
                .create
                .get(1)
                .is_some_and(|b| b.action != Action::None);
            let can_export_json = page.folders.menu.iter().any(|slot| {
                matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "library.exportJson"))
            });
            let can_export_m3u8 = page.folders.menu.iter().any(|slot| {
                matches!(slot, MenuSlot::Bound(b) if action_contains_method(&b.action, "library.exportM3u8"))
            });
            let folders: Vec<Value> = folder_list
                .iter()
                .filter_map(|hit| {
                    let r = RowRef::from_folder(hit).route()?;
                    let fid = s(&r.params["folderId"]);
                    let cover_asset = if hit.image.is_empty() {
                        String::new()
                    } else {
                        media_images.register_asset(&hit.image)
                    };
                    let node_val = paths
                        .iter()
                        .find(|(node, _)| s(&node["id"]) == fid)
                        .map(|(node, _)| *node);
                    let media_count = node_val
                        .filter(|node| node["videoIds"].is_array())
                        .map(|node| list(&node["videoIds"]).len() as u64)
                        .unwrap_or_else(|| leading_count(&hit.meta));
                    let is_root = !root_id.is_empty() && fid == root_id;
                    let has_rename_btn = hit
                        .buttons
                        .iter()
                        .any(|b| action_runs(&b.action, "favorite.renameNode"));
                    let has_delete_btn = hit
                        .buttons
                        .iter()
                        .any(|b| action_runs(&b.action, "favorite.deleteNode"));
                    let can_rename = !is_root
                        && (has_rename_btn || (!root_id.is_empty() && hit.buttons.is_empty()));
                    let can_delete = !is_root
                        && (has_delete_btn || (!root_id.is_empty() && hit.buttons.is_empty()));
                    let can_folder_create_child = can_create
                        || can_create_child
                        || (!fid.is_empty() && page.folders.create.is_empty());
                    let can_folder_export_m3u8 =
                        if fid == active_id && !page.folders.menu.is_empty() {
                            can_export_m3u8
                        } else {
                            media_count > 0
                        };
                    Some(json!({
                        "id": fid,
                        "title": hit.title,
                        "mediaCount": media_count,
                        "coverAsset": cover_asset,
                        "active": fid == active_id,
                        "isPrivate": hit.private,
                        "canRename": can_rename,
                        "canDelete": can_delete,
                        "canCreateChild": can_folder_create_child,
                        "canExportM3u8": can_folder_export_m3u8,
                        "canExportJson": can_export_json,
                    }))
                })
                .collect();
            let child_folders: Vec<Value> = list(&selected_node["children"])
                .iter()
                .map(|node| {
                    json!({
                        "id": s(&node["id"]),
                        "name": s(&node["name"]),
                    })
                })
                .collect();
            let entries = local_entries(page);
            let videos: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(idx, &v)| project_video_item(idx, v, Source::Local, media_images))
                .collect();
            let detail_loading = loading && entries.is_empty() && !selected_node.is_object();
            let folder_loading = loading && folder_list.is_empty();
            local_payload = json!({
                "folders": folders,
                "activeFolderId": active_id,
                "hasFolderParam": has_folder_param,
                "selectedPath": selected_path,
                "canCreate": can_create,
                "canCreateChild": can_create_child,
                "canExportJson": can_export_json,
                "canExportM3u8": can_export_m3u8,
                "childFolders": child_folders,
                "videos": videos,
                "loading": detail_loading,
                "folderLoading": folder_loading,
            });
        }
    }

    json!({
        "mode": mode,
        "organize": organize,
        "authRequired": gate,
        "loading": loading,
        "pending": pending,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
        "local": local_payload,
        "cloud": cloud_payload,
        "picker": picker_payload,
        "pgc": pgc_payload,
        "timeline": timeline_payload,
    })
}

/// Builds the read-only `HistoryProjection` JSON for M4 `History` (local & cloud).
#[allow(clippy::too_many_arguments)]
pub(crate) fn history_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let hydrated = hydrate_library_page(vm, route, page, loading);
    let page = hydrated.as_ref();
    let cloud = s(&route.params["tab"]) == "cloud";
    let gate = gate_required(page);

    if gate {
        return json!({
            "cloud": cloud,
            "authRequired": true,
            "loading": false,
            "pending": pending,
            "hasMore": false,
            "query": "",
            "activeBusiness": "all",
            "totalRecords": 0,
            "paused": false,
            "shadowError": false,
            "hasPausedState": false,
            "items": [],
            "coarse": coarse,
            "initialScrollY": 0.0,
        });
    }

    let query = history_query(route);
    let total_records = list(&page.extra["items"]).len();
    let active_business = match s(&route.params["business"]) {
        "archive" => "archive",
        "pgc" => "pgc",
        "live" => "live",
        _ => "all",
    };
    let has_paused_state = page.extra["paused"].is_boolean();
    let paused = page.extra["paused"] == true;
    let shadow_error = page.extra["shadowError"] == true;
    let entries = activity_entries(page);
    let items: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(idx, &v)| project_video_item(idx, v, Source::History, media_images))
        .collect();

    json!({
        "cloud": cloud,
        "authRequired": false,
        "loading": loading && entries.is_empty(),
        "pending": pending,
        "hasMore": page.next.is_some(),
        "query": query,
        "activeBusiness": active_business,
        "totalRecords": total_records,
        "paused": paused,
        "shadowError": shadow_error,
        "hasPausedState": has_paused_state,
        "items": items,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

/// Builds the read-only `WatchLaterProjection` JSON for M4 `WatchLater`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn watch_later_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let hydrated = hydrate_library_page(vm, route, page, loading);
    let page = hydrated.as_ref();
    let gate = gate_required(page);

    if gate {
        return json!({
            "authRequired": true,
            "loading": false,
            "pending": pending,
            "filterPending": false,
            "totalCount": 0,
            "watchedCount": 0,
            "items": [],
            "coarse": coarse,
            "initialScrollY": 0.0,
        });
    }

    let raw_items = list(&page.extra["items"]);
    let total = raw_items.len();
    let watched = raw_items.iter().filter(|i| i["watched"] == true).count();
    let filter_pending = page.extra["_library"]["pending"] == true
        || route.params["pending"] == true
        || s(&route.params["filter"]) == "unwatched";
    let show_loading = loading && total == 0;
    let entries = activity_entries(page);
    let items: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(idx, &v)| project_video_item(idx, v, Source::Later, media_images))
        .collect();

    json!({
        "authRequired": false,
        "loading": show_loading,
        "pending": pending,
        "filterPending": filter_pending,
        "totalCount": total,
        "watchedCount": watched,
        "items": items,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

fn resolve_video_menu(
    vm: &Program,
    card_menus: &mut CardMenus,
    v: Video<'_>,
    source: Source,
    queue_visible: bool,
) -> Action {
    if v.unavailable {
        return v
            .row
            .buttons
            .iter()
            .find(|b| !matches!(removal(&b.action), Removal::None))
            .map_or(Action::None, |b| b.action.clone());
    }
    card_menus
        .bind(vm, v, source, queue_visible)
        .unwrap_or(Action::None)
}

fn resolve_video_remove(v: Video<'_>) -> Action {
    v.row
        .buttons
        .iter()
        .find(|b| !matches!(removal(&b.action), Removal::None))
        .map_or(Action::None, |b| b.action.clone())
}

fn switch_library_top_tab(tab: &str, picker: bool, pending: bool, draft: &Picker) -> Action {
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

/// Resolves a closed-enum `FavoritesActionOp` into a host-authoritative `Action`
/// and optional menu anchor rectangle.
pub(crate) fn resolve_favorites_action(
    op: &FavoritesActionOp,
    vm: &Program,
    card_menus: &mut CardMenus,
    route: &Route,
    page: &Page,
    pending: bool,
    queue_visible: bool,
) -> (Action, Option<[f32; 4]>) {
    let hydrated = hydrate_library_page(vm, route, page, false);
    let page = hydrated.as_ref();
    let tab = s(&route.params["tab"]);
    let organize = is_organize_mode(route);
    let picker = is_picker_mode(route, page);

    match op {
        FavoritesActionOp::SwitchTopTab { tab: next } => {
            let draft = if picker && !organize {
                read_picker(vm, route, page, pending, false)
            } else {
                Picker::default()
            };
            let mut action = switch_library_top_tab(next, picker && !organize, pending, &draft);
            if organize
                && let Action::Replace(ref mut r) = action
            {
                r.params["pick"] = json!("");
            }
            (action, None)
        }
        FavoritesActionOp::SelectFolder {
            scope,
            folder_id,
            replace,
        } => {
            if *scope == "cloud" {
                let target_fid = folder_id.parse::<u64>().unwrap_or(0);
                let found = page.folders.nodes.iter().find(|hit| {
                    RowRef::from_folder(hit)
                        .route()
                        .is_some_and(|r| n(&r.params["folderId"]) == target_fid)
                });
                let action = found.map_or_else(
                    || {
                        let r = Route::new(
                            "favorites",
                            json!({ "tab": "cloud", "folderId": folder_id }),
                        );
                        if *replace {
                            Action::Replace(r)
                        } else {
                            Action::Go(r)
                        }
                    },
                    |hit| match &hit.open {
                        Action::Go(r) if *replace => Action::Replace(r.clone()),
                        other => other.clone(),
                    },
                );
                (action, None)
            } else {
                let next = page
                    .folders
                    .nodes
                    .iter()
                    .find_map(|hit| {
                        let r = RowRef::from_folder(hit).route()?;
                        (r.name == "favorites" && s(&r.params["folderId"]) == folder_id)
                            .then(|| r.clone())
                    })
                    .unwrap_or_else(|| Route::new("favorites", json!({ "folderId": folder_id })));
                let action = if *replace {
                    Action::Replace(next)
                } else {
                    Action::Go(next)
                };
                (action, None)
            }
        }
        FavoritesActionOp::SetCloudOrder { order } => {
            let mut params = route.params.clone();
            let actual = page.extra["folderId"]
                .as_u64()
                .or_else(|| s(&page.extra["folderId"]).parse().ok())
                .unwrap_or_else(|| n(&route.params["folderId"]));
            if actual > 0 {
                params["folderId"] = json!(actual);
            }
            params["order"] = json!(order);
            (Action::Replace(Route::new("favorites", params)), None)
        }
        FavoritesActionOp::SetCloudKeyword { keyword } => {
            let mut params = route.params.clone();
            let actual = page.extra["folderId"]
                .as_u64()
                .or_else(|| s(&page.extra["folderId"]).parse().ok())
                .unwrap_or_else(|| n(&route.params["folderId"]));
            if actual > 0 {
                params["folderId"] = json!(actual);
            }
            if keyword.trim().is_empty() {
                params["keyword"] = Value::Null;
            } else {
                params["keyword"] = json!(keyword.trim());
            }
            (Action::Replace(Route::new("favorites", params)), None)
        }
        FavoritesActionOp::CreateLocalFolder { parent_id, name } => {
            let trimmed_name = name.trim();
            if trimmed_name.is_empty() {
                return (Action::None, None);
            }
            let root_id = s(&page.extra["favorites"]["id"]);
            let parent = parent_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or(if root_id.is_empty() { "root" } else { root_id });
            (
                Action::Run(
                    "favorite.createFolder",
                    json!({ "parentId": parent, "name": trimmed_name }),
                ),
                None,
            )
        }
        FavoritesActionOp::RenameLocalFolder { folder_id, name } => {
            let fid = folder_id.trim();
            let trimmed_name = name.trim();
            let root_id = s(&page.extra["favorites"]["id"]);
            if fid.is_empty() || trimmed_name.is_empty() || (!root_id.is_empty() && fid == root_id)
            {
                return (Action::None, None);
            }
            (
                Action::Run(
                    "favorite.renameNode",
                    json!({ "nodeId": fid, "name": trimmed_name }),
                ),
                None,
            )
        }
        FavoritesActionOp::DeleteLocalFolder { folder_id } => {
            let fid = folder_id.trim();
            let root_id = s(&page.extra["favorites"]["id"]);
            if fid.is_empty() || (!root_id.is_empty() && fid == root_id) {
                return (Action::None, None);
            }
            (
                Action::Run("favorite.deleteNode", json!({ "nodeId": fid })),
                None,
            )
        }
        FavoritesActionOp::CreateCloudFolder { title, is_private } => {
            let trimmed_title = title.trim();
            if trimmed_title.is_empty() {
                return (Action::None, None);
            }
            (
                Action::Run(
                    "cloudFavorites.create",
                    json!({ "title": trimmed_title, "isPrivate": is_private }),
                ),
                None,
            )
        }
        FavoritesActionOp::EditCloudFolder {
            folder_id,
            title,
            intro,
            is_private,
        } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return (Action::None, None);
            };
            let folder = list(&page.extra["folders"])
                .iter()
                .find(|f| n(&f["id"]) == fid);
            if folder.is_some_and(|f| f["ownership"] == "collected") {
                return (Action::None, None);
            }
            let is_default = folder.is_some_and(|f| f["isDefault"] == true);
            let existing_title = folder
                .map(|f| s(&f["title"]))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| s(&page.extra["title"]));
            let existing_intro = folder
                .map(|f| s(&f["intro"]))
                .unwrap_or_else(|| s(&page.extra["intro"]));
            let existing_private = folder.is_some_and(|f| f["isPrivate"] == true);
            if is_default
                && title
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|next| next != existing_title)
                && intro.is_none()
                && is_private.is_none()
            {
                return (Action::None, None);
            }
            let next_title = if is_default {
                existing_title
            } else {
                title.as_deref().map(str::trim).unwrap_or(existing_title)
            };
            if next_title.is_empty() {
                return (Action::None, None);
            }
            let next_intro = intro.as_deref().unwrap_or(existing_intro);
            let next_private = is_private.unwrap_or(existing_private);
            let ownership = folder
                .map(|f| s(&f["ownership"]))
                .filter(|v| !v.is_empty())
                .unwrap_or("created");
            (
                Action::Run(
                    "cloudFavorites.edit",
                    json!({
                        "folderId": fid,
                        "title": next_title,
                        "intro": next_intro,
                        "isPrivate": next_private,
                        "isDefault": is_default,
                        "ownership": ownership,
                    }),
                ),
                None,
            )
        }
        FavoritesActionOp::DeleteCloudFolder { folder_id } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return (Action::None, None);
            };
            let folder = list(&page.extra["folders"])
                .iter()
                .find(|f| n(&f["id"]) == fid);
            if folder.is_some_and(|f| f["ownership"] == "collected" || f["isDefault"] == true) {
                return (Action::None, None);
            }
            (
                Action::Run(
                    "cloudFavorites.delete",
                    json!({ "folderId": fid, "isDefault": false, "ownership": "created" }),
                ),
                None,
            )
        }
        FavoritesActionOp::UnsubscribeCloudFolder { folder_id } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return (Action::None, None);
            };
            (
                Action::Run("cloudFavorites.unsubscribe", json!({ "folderId": fid })),
                None,
            )
        }
        FavoritesActionOp::ImportCloudFolder {
            folder_id,
            target_folder_id,
            name,
        } => {
            let Some(fid) = folder_id.trim().parse::<u64>().ok().filter(|&v| v > 0) else {
                return (Action::None, None);
            };
            let trimmed_name = name.as_deref().map(str::trim).filter(|v| !v.is_empty());
            let trimmed_target = target_folder_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty());
            let root_id = s(&page.extra["favorites"]["id"]);
            let default_parent = if root_id.is_empty() { "root" } else { root_id };
            let payload = if let Some(new_name) = trimmed_name {
                json!({
                    "folderId": fid,
                    "parentId": trimmed_target.unwrap_or(default_parent),
                    "name": new_name,
                })
            } else if let Some(target_id) = trimmed_target {
                json!({
                    "folderId": fid,
                    "targetId": target_id,
                })
            } else {
                let fallback_name = list(&page.extra["folders"])
                    .iter()
                    .find(|f| n(&f["id"]) == fid)
                    .map(|f| s(&f["title"]))
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| s(&page.extra["title"]));
                if fallback_name.is_empty() {
                    return (Action::None, None);
                }
                json!({
                    "folderId": fid,
                    "parentId": default_parent,
                    "name": fallback_name,
                })
            };
            (Action::Run("cloudFavorites.importLocal", payload), None)
        }
        FavoritesActionOp::ExportFolderM3u8 { scope, folder_id } => {
            let fid = folder_id.trim();
            if *scope != "local" || fid.is_empty() {
                return (Action::None, None);
            }
            (
                Action::Input {
                    label: String::new(),
                    initial: String::new(),
                    submit: Box::new(Action::Run(
                        "library.exportM3u8",
                        json!({ "nodeId": fid, "path": "$input" }),
                    )),
                },
                None,
            )
        }
        FavoritesActionOp::OrganizeTransfer {
            target_folder_id,
            mode,
        } => {
            if pending || !organize {
                return (Action::None, None);
            }
            let Some(target_fid) = target_folder_id
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|&v| v > 0)
            else {
                return (Action::None, None);
            };
            let src_fid = n(&route.params["srcFolderId"]);
            let aid = n(&route.params["aid"]);
            if src_fid == 0 || src_fid == target_fid || aid == 0 {
                return (Action::None, None);
            }
            let target_is_collected = list(&page.extra["folders"])
                .iter()
                .find(|f| n(&f["id"]) == target_fid)
                .is_some_and(|f| f["ownership"] == "collected");
            if target_is_collected {
                return (Action::None, None);
            }
            let method = match *mode {
                "move" => "cloudFavorites.moveResources",
                "copy" => "cloudFavorites.copyResources",
                _ => return (Action::None, None),
            };
            (
                Action::Run(
                    method,
                    json!({
                        "srcFolderId": src_fid,
                        "targetFolderId": target_fid,
                        "aids": [aid],
                    }),
                ),
                None,
            )
        }
        FavoritesActionOp::PlayAll { ids } | FavoritesActionOp::EnqueueAll { ids } => {
            let start = matches!(op, FavoritesActionOp::PlayAll { .. });
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            let items: Vec<Value> = if let Some(ordered_ids) = ids {
                ordered_ids
                    .iter()
                    .filter_map(|id| find_video_by_id(&entries, id))
                    .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                    .map(|v| v.queue())
                    .collect()
            } else {
                entries
                    .iter()
                    .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                    .map(Video::queue)
                    .collect()
            };
            (queue_action(start, &items), None)
        }
        FavoritesActionOp::OpenVideo { id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            let action = find_video_by_id(&entries, id)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone());
            (action, None)
        }
        FavoritesActionOp::RemoveVideo { id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                local_entries(page)
            };
            let action = find_video_by_id(&entries, id).map_or(Action::None, resolve_video_remove);
            (action, None)
        }
        FavoritesActionOp::OpenVideoAuthor { mid } => {
            (Action::Go(Route::new("space", json!({ "mid": mid }))), None)
        }
        FavoritesActionOp::OpenVideoMenu { id, anchor } => {
            let (source, entries) = if tab == "cloud" {
                (Source::Cloud, cloud_entries(page))
            } else {
                (Source::Local, local_entries(page))
            };
            let action = find_video_by_id(&entries, id).map_or(Action::None, |v| {
                resolve_video_menu(vm, card_menus, v, source, queue_visible)
            });
            (action, *anchor)
        }
        FavoritesActionOp::PickerToggle { id } => {
            if pending {
                return (Action::None, None);
            }
            let target_id = id.trim();
            if target_id.is_empty() {
                return (Action::None, None);
            }
            let Some(resolved_index) = page.folders.nodes.iter().position(|row| {
                picker_row_business_id(row, page).as_deref() == Some(target_id)
            }) else {
                return (Action::None, None);
            };
            if organize {
                let kind = s(&route.params["mode"]);
                let action = page
                    .folders
                    .nodes
                    .get(resolved_index)
                    .map(|row| match kind {
                        "move" => row
                            .buttons
                            .iter()
                            .find_map(|btn| {
                                action_runs(&btn.action, "cloudFavorites.moveResources")
                                    .then(|| btn.action.clone())
                            })
                            .unwrap_or(Action::None),
                        "copy" => row
                            .buttons
                            .iter()
                            .find_map(|btn| {
                                action_runs(&btn.action, "cloudFavorites.copyResources")
                                    .then(|| btn.action.clone())
                            })
                            .unwrap_or(Action::None),
                        _ => {
                            if row.buttons.is_empty() {
                                Action::None
                            } else {
                                Action::Menu(row.buttons.clone())
                            }
                        }
                    })
                    .unwrap_or(Action::None);
                (action, None)
            } else {
                let draft = read_picker(vm, route, page, pending, false);
                let action = draft
                    .choices
                    .get(resolved_index)
                    .map_or(Action::None, |(_, act)| act.clone());
                (action, None)
            }
        }
        FavoritesActionOp::PickerSubmit => {
            if pending || organize {
                return (Action::None, None);
            }
            let draft = read_picker(vm, route, page, pending, false);
            let action = draft.buttons.map_or(Action::None, |(_, submit)| submit);
            (action, None)
        }
        FavoritesActionOp::PickerCancel => {
            if pending {
                return (Action::None, None);
            }
            if organize {
                return (Action::Back, None);
            }
            let draft = read_picker(vm, route, page, pending, false);
            let action = draft.buttons.map_or(Action::Back, |(cancel, _)| cancel);
            (action, None)
        }
        FavoritesActionOp::PickerRetry => (
            if pending {
                Action::None
            } else {
                Action::Refresh
            },
            None,
        ),
        FavoritesActionOp::SelectPgcTarget {
            tab: target_tab,
            follow_type,
            follow_status,
            timeline_type,
            date,
        } => {
            let mut params = json!({ "tab": target_tab });
            if let Some(ft) = follow_type {
                params["followType"] = json!(ft);
            }
            if let Some(fs) = follow_status {
                params["followStatus"] = json!(fs);
            }
            if let Some(tt) = timeline_type {
                params["timelineType"] = json!(tt);
            }
            if let Some(day) = date {
                params["date"] = json!(day);
            }
            (Action::Replace(Route::new("favorites", params)), None)
        }
        FavoritesActionOp::OpenSeason { index } => {
            let action = list(&page.extra["items"])
                .get(*index)
                .and_then(|item| {
                    let season = n(&item["seasonId"]);
                    (season > 0).then(|| {
                        Action::Go(Route::new("detail", json!({ "videoId": format!("ss{season}") })))
                    })
                })
                .unwrap_or(Action::None);
            (action, None)
        }
        FavoritesActionOp::SetPgcFollowStatus { season_id, status } => {
            if *season_id == 0 || !matches!(*status, 1..=3) {
                return (Action::None, None);
            }
            (
                Action::Run(
                    "pgc.followStatusUpdate",
                    json!({ "seasonId": season_id, "status": status }),
                ),
                None,
            )
        }
        FavoritesActionOp::UnfollowSeason { season_id } => {
            if *season_id == 0 {
                return (Action::None, None);
            }
            (
                Action::Run(
                    "pgc.follow",
                    json!({ "seasonId": season_id, "follow": false }),
                ),
                None,
            )
        }
        FavoritesActionOp::OpenEpisode { index } => {
            let action = page
                .calendar
                .get(*index)
                .map_or(Action::None, |slot| slot.action.clone());
            (action, None)
        }
        FavoritesActionOp::LoadMore => (Action::Run("ui.append", Value::Null), None),
        FavoritesActionOp::Refresh => (Action::Refresh, None),
        FavoritesActionOp::Back => (Action::Back, None),
        FavoritesActionOp::GoLogin => (Action::Go(Route::root("login")), None),
        FavoritesActionOp::GoSearch => (Action::Go(Route::root("search")), None),
    }
}

/// Resolves a closed-enum `HistoryActionOp` into a host-authoritative `Action`
/// and optional menu anchor rectangle.
pub(crate) fn resolve_history_action(
    op: &HistoryActionOp,
    vm: &Program,
    card_menus: &mut CardMenus,
    route: &Route,
    page: &Page,
    queue_visible: bool,
) -> (Action, Option<[f32; 4]>) {
    let hydrated = hydrate_library_page(vm, route, page, false);
    let page = hydrated.as_ref();

    match op {
        HistoryActionOp::SwitchTab { tab } => (
            Action::Replace(Route::new("history", json!({ "tab": tab }))),
            None,
        ),
        HistoryActionOp::SelectBusiness { business } => {
            let keyword = history_query(route);
            (
                Action::Replace(Route::new(
                    "history",
                    json!({ "tab": "cloud", "business": business, "keyword": keyword }),
                )),
                None,
            )
        }
        HistoryActionOp::SetQuery { query } => {
            let trimmed = query.trim();
            if trimmed.is_empty() {
                (reset_history(route), None)
            } else {
                (
                    Action::Replace(Route::new(
                        "history",
                        json!({
                            "tab": route.params["tab"],
                            "business": route.params["business"],
                            "keyword": trimmed,
                        }),
                    )),
                    None,
                )
            }
        }
        HistoryActionOp::SetCloudPaused { paused } => (
            Action::Run("history.cloudShadowSet", json!({ "paused": paused })),
            None,
        ),
        HistoryActionOp::ClearSearch => (reset_history(route), None),
        HistoryActionOp::ClearLocalHistory => (Action::Run("history.clear", json!({})), None),
        HistoryActionOp::ClearCloudHistory => (Action::Run("history.cloudClear", json!({})), None),
        HistoryActionOp::ResumeCloudHistory => (
            Action::Run("history.cloudShadowSet", json!({ "paused": false })),
            None,
        ),
        HistoryActionOp::RetryCloudShadow => (Action::Refresh, None),
        HistoryActionOp::OpenItem { id } => {
            let entries = activity_entries(page);
            let action = find_video_by_id(&entries, id)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone());
            (action, None)
        }
        HistoryActionOp::OpenAuthor { mid } => {
            (Action::Go(Route::new("space", json!({ "mid": mid }))), None)
        }
        HistoryActionOp::RemoveItem { id } => {
            let entries = activity_entries(page);
            let action = find_video_by_id(&entries, id).map_or(Action::None, resolve_video_remove);
            (action, None)
        }
        HistoryActionOp::OpenItemMenu { id, anchor } => {
            let entries = activity_entries(page);
            let action = find_video_by_id(&entries, id).map_or(Action::None, |v| {
                resolve_video_menu(vm, card_menus, v, Source::History, queue_visible)
            });
            (action, *anchor)
        }
        HistoryActionOp::LoadMore => (Action::Run("ui.append", Value::Null), None),
        HistoryActionOp::GoLogin => (Action::Go(Route::root("login")), None),
    }
}

/// Resolves a closed-enum `WatchLaterActionOp` into a host-authoritative `Action`
/// and optional menu anchor rectangle.
pub(crate) fn resolve_watch_later_action(
    op: &WatchLaterActionOp,
    vm: &Program,
    card_menus: &mut CardMenus,
    route: &Route,
    page: &Page,
    queue_visible: bool,
) -> (Action, Option<[f32; 4]>) {
    let hydrated = hydrate_library_page(vm, route, page, false);
    let page = hydrated.as_ref();

    match op {
        WatchLaterActionOp::SwitchTopTab { tab } => {
            (switch_library_top_tab(tab, false, false, &Picker::default()), None)
        }
        WatchLaterActionOp::SetFilter { pending } => {
            let next = if *pending {
                Route::new("later", json!({ "pending": true }))
            } else {
                Route::root("later")
            };
            (Action::Replace(next), None)
        }
        WatchLaterActionOp::PlayAll | WatchLaterActionOp::EnqueueAll => {
            let start = matches!(op, WatchLaterActionOp::PlayAll);
            let entries = activity_entries(page);
            let items: Vec<Value> = entries
                .iter()
                .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                .map(Video::queue)
                .collect();
            (queue_action(start, &items), None)
        }
        WatchLaterActionOp::ClearViewed => {
            (Action::Run("watchLater.clearViewed", json!({})), None)
        }
        WatchLaterActionOp::ClearAll => (Action::Run("watchLater.clearAll", json!({})), None),
        WatchLaterActionOp::OpenItem { id } => {
            let entries = activity_entries(page);
            let action = find_video_by_id(&entries, id)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone());
            (action, None)
        }
        WatchLaterActionOp::OpenAuthor { mid } => {
            (Action::Go(Route::new("space", json!({ "mid": mid }))), None)
        }
        WatchLaterActionOp::RemoveItem { id } => {
            let entries = activity_entries(page);
            let action = find_video_by_id(&entries, id).map_or(Action::None, resolve_video_remove);
            (action, None)
        }
        WatchLaterActionOp::OpenItemMenu { id, anchor } => {
            let entries = activity_entries(page);
            let action = find_video_by_id(&entries, id).map_or(Action::None, |v| {
                resolve_video_menu(vm, card_menus, v, Source::Later, queue_visible)
            });
            (action, *anchor)
        }
        WatchLaterActionOp::GoLogin => (Action::Go(Route::root("login")), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_program() -> Program {
        crate::script::Script::new().unwrap().program()
    }

    #[test]
    fn favorites_gate_and_pgc_follow_auth_state() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut page = Page::default();
        page.extra = json!({ "authRequired": true });

        let cloud = favorites_projection(
            &vm,
            &Route::new("favorites", json!({ "tab": "cloud" })),
            &page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(cloud["mode"], "cloud");
        assert_eq!(cloud["authRequired"], true);
        assert!(cloud["cloud"].is_null());
        assert!(cloud.get("gate").is_none());
        assert!(cloud.get("topTabs").is_none());

        let pgc = favorites_projection(
            &vm,
            &Route::new("favorites", json!({ "tab": "pgc" })),
            &page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(pgc["mode"], "pgc");
        assert_eq!(pgc["authRequired"], true);
        assert_eq!(pgc["pgc"]["authRequired"], true);
        assert_eq!(pgc["pgc"]["followType"], 1);
        assert_eq!(pgc["pgc"]["followStatus"], 0);
    }

    #[test]
    fn history_projection_and_actions_preserve_raw_fields_and_direct_runs() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();
        let now_sec = 1_700_000_000_u64;
        let mut page = Page::default();
        page.activity.push(crate::library::ActivityBinding {
            open: Action::Go(Route::new("detail", json!({ "videoId": "BV1HIST00001" }))),
            remove: [Button::new(
                "remove",
                Action::Run("history.cloudRemove", json!({ "kid": "1" })),
            )],
        });
        page.extra = json!({
            "paused": true,
            "shadowError": false,
            "items": [
                {
                    "bvid": "BV1HIST00001",
                    "videoId": "BV1HIST00001",
                    "title": "Live Replay",
                    "authorName": "Music Live",
                    "authorId": 10001,
                    "durationMs": 180000,
                    "positionMs": 60000,
                    "watchedAt": now_sec,
                    "_library": { "order": 42, "visible": true },
                    "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef"
                }
            ]
        });
        let route = Route::new("history", json!({ "tab": "cloud", "business": "archive" }));
        let proj = history_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["cloud"], true);
        assert_eq!(proj["authRequired"], false);
        assert_eq!(proj["paused"], true);
        assert_eq!(proj["shadowError"], false);
        assert_eq!(proj["hasPausedState"], true);
        assert_eq!(proj["totalRecords"], 1);
        assert_eq!(proj["activeBusiness"], "archive");
        let items = proj["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["order"], 42);
        assert_eq!(items[0]["watchedAtMs"], now_sec * 1000);
        assert_eq!(items[0]["durationMs"], 180000);
        assert_eq!(items[0]["positionMs"], 60000);
        assert_eq!(items[0]["mediaKey"], "BV1HIST00001");
        assert!(items[0]["coverAsset"].as_str().unwrap().starts_with("m:"));
        assert!(!proj.to_string().contains("127.0.0.1"));

        let (resume, _) = resolve_history_action(
            &HistoryActionOp::ResumeCloudHistory,
            &vm,
            &mut menus,
            &route,
            &page,
            true,
        );
        assert_eq!(
            resume,
            Action::Run("history.cloudShadowSet", json!({ "paused": false }))
        );
        let (pause_cmd, _) = resolve_history_action(
            &HistoryActionOp::SetCloudPaused { paused: true },
            &vm,
            &mut menus,
            &route,
            &page,
            true,
        );
        assert_eq!(
            pause_cmd,
            Action::Run("history.cloudShadowSet", json!({ "paused": true }))
        );
        let (clear_cloud, _) = resolve_history_action(
            &HistoryActionOp::ClearCloudHistory,
            &vm,
            &mut menus,
            &route,
            &page,
            true,
        );
        assert_eq!(clear_cloud, Action::Run("history.cloudClear", json!({})));
        let (clear_local, _) = resolve_history_action(
            &HistoryActionOp::ClearLocalHistory,
            &vm,
            &mut menus,
            &route,
            &page,
            true,
        );
        assert_eq!(clear_local, Action::Run("history.clear", json!({})));
    }

    #[test]
    fn watch_later_projection_handles_unavailable_items_and_direct_clean_actions() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();
        let mut page = Page::default();
        page.extra = json!({
            "items": [
                {
                    "bvid": "BV1LATER0001",
                    "videoId": "BV1LATER0001",
                    "title": "Valid Video",
                    "authorName": "Author",
                    "authorId": 42,
                    "durationMs": 90000,
                    "watched": true,
                    "playCount": 12000
                },
                {
                    "bvid": "BV1LATER0002",
                    "videoId": "BV1LATER0002",
                    "title": "Invalid Video",
                    "invalid": true,
                    "durationMs": 0
                }
            ]
        });
        let route = Route::root("later");
        let proj = watch_later_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["authRequired"], false);
        assert_eq!(proj["totalCount"], 2);
        assert_eq!(proj["watchedCount"], 1);
        assert!(proj.get("queueVisible").is_none());
        let items = proj["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["unavailable"], false);
        assert_eq!(items[0]["watched"], true);
        assert_eq!(items[0]["playCount"], 12000);
        assert_eq!(items[1]["unavailable"], true);
        assert_eq!(items[1]["canOpen"], false);

        let (play_all, _) = resolve_watch_later_action(
            &WatchLaterActionOp::PlayAll,
            &vm,
            &mut menus,
            &route,
            &page,
            true,
        );
        match play_all {
            Action::Run("ui.playAll", payload) => {
                assert_eq!(payload["items"].as_array().unwrap().len(), 1);
            }
            other => panic!("expected ui.playAll with 1 playable item, got {other:?}"),
        }
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::ClearViewed,
                &vm,
                &mut menus,
                &route,
                &page,
                true,
            )
            .0,
            Action::Run("watchLater.clearViewed", json!({}))
        );
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::ClearAll,
                &vm,
                &mut menus,
                &route,
                &page,
                true,
            )
            .0,
            Action::Run("watchLater.clearAll", json!({}))
        );
    }

    #[test]
    fn favorites_actions_resolve_strict_ids_ordered_play_all_and_direct_mutations() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();

        let mut page = Page::default();
        page.folders.nodes.push(FolderHit {
            title: "Root Folder".into(),
            meta: "3 videos".into(),
            image: String::new(),
            open: Action::Go(Route::new("favorites", json!({ "folderId": "root" }))),
            buttons: vec![],
            source: 0,
            private: false,
        });
        page.folders.nodes.push(FolderHit {
            title: "Sub Folder".into(),
            meta: "0 videos".into(),
            image: String::new(),
            open: Action::Go(Route::new("favorites", json!({ "folderId": "sub1" }))),
            buttons: vec![],
            source: 1,
            private: false,
        });
        for (source, vid) in ["BV1GAMMA", "BV1BETA", "BV1ALPHA"].into_iter().enumerate() {
            page.folders.videos.push(FolderHit {
                title: format!("Video {vid}"),
                meta: String::new(),
                image: String::new(),
                open: Action::Go(Route::new("detail", json!({ "videoId": vid }))),
                buttons: vec![Button::new(
                    "remove",
                    Action::Run(
                        "favorite.removeVideo",
                        json!({ "folderId": "root", "videoId": vid }),
                    ),
                )],
                source,
                private: false,
            });
        }
        page.extra = json!({
            "folderId": "root",
            "favorites": {
                "id": "root",
                "name": "Root Folder",
                "videoIds": ["BV1GAMMA", "BV1BETA", "BV1ALPHA"],
                "children": [{ "id": "sub1", "name": "Sub Folder", "videoIds": [], "children": [] }]
            },
            "favoriteVideos": [
                { "videoId": "BV1GAMMA", "title": "Video BV1GAMMA", "durationMs": 1000, "authorId": 77, "authorName": "Host" },
                { "videoId": "BV1BETA", "title": "Video BV1BETA", "durationMs": 2000 },
                { "videoId": "BV1ALPHA", "title": "Video BV1ALPHA", "durationMs": 3000 },
            ]
        });
        let local_route = Route::new("favorites", json!({ "folderId": "root" }));
        let local_proj = favorites_projection(
            &vm,
            &local_route,
            &page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(local_proj["local"]["folders"][0]["canRename"], false);
        assert_eq!(local_proj["local"]["folders"][0]["canDelete"], false);
        assert_eq!(local_proj["local"]["folders"][1]["canRename"], true);
        assert_eq!(local_proj["local"]["folders"][1]["canDelete"], true);

        // Ordered PlayAll respects caller-provided TS sorted/filtered order.
        let (play_ordered, _) = resolve_favorites_action(
            &FavoritesActionOp::PlayAll {
                ids: Some(vec!["BV1ALPHA".into(), "BV1GAMMA".into()]),
            },
            &vm,
            &mut menus,
            &local_route,
            &page,
            false,
            true,
        );
        match play_ordered {
            Action::Run("ui.playAll", payload) => {
                let vids: Vec<&str> = payload["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v["videoId"].as_str().unwrap())
                    .collect();
                assert_eq!(vids, vec!["BV1ALPHA", "BV1GAMMA"]);
            }
            other => panic!("expected ordered ui.playAll, got {other:?}"),
        }

        // Strict id lookup resolves BV1ALPHA and rejects missing IDs.
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RemoveVideo {
                    id: "BV1ALPHA".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::Run(
                "favorite.removeVideo",
                json!({ "folderId": "root", "videoId": "BV1ALPHA" }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RemoveVideo {
                    id: "BV1DELETED".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::None
        );

        // Local folder write intents.
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::CreateLocalFolder {
                    parent_id: None,
                    name: "New Folder".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::Run(
                "favorite.createFolder",
                json!({ "parentId": "root", "name": "New Folder" }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RenameLocalFolder {
                    folder_id: "root".into(),
                    name: "Blocked".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::None
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::RenameLocalFolder {
                    folder_id: "sub1".into(),
                    name: "Renamed".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::Run(
                "favorite.renameNode",
                json!({ "nodeId": "sub1", "name": "Renamed" }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::DeleteLocalFolder {
                    folder_id: "sub1".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::Run("favorite.deleteNode", json!({ "nodeId": "sub1" }))
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::ExportFolderM3u8 {
                    scope: "local",
                    folder_id: "root".into(),
                },
                &vm,
                &mut menus,
                &local_route,
                &page,
                false,
                true,
            )
            .0,
            Action::Input {
                label: String::new(),
                initial: String::new(),
                submit: Box::new(Action::Run(
                    "library.exportM3u8",
                    json!({ "nodeId": "root", "path": "$input" }),
                )),
            }
        );

        // CardMenus::bind builds Block confirm prompt from TS confirmPrefix/confirmSuffix.
        let (menu_act, _) = resolve_favorites_action(
            &FavoritesActionOp::OpenVideoMenu {
                id: "BV1GAMMA".into(),
                anchor: None,
            },
            &vm,
            &mut menus,
            &local_route,
            &page,
            false,
            true,
        );
        if let Action::Menu(buttons) = menu_act {
            let block_confirm = buttons.iter().find_map(|b| match &b.action {
                Action::Confirm(prompt, inner)
                    if matches!(&**inner, Action::Run("blocklist.addUp", _)) =>
                {
                    Some(prompt.as_str())
                }
                _ => None,
            });
            let prompt = block_confirm.expect("block confirm option present");
            assert!(prompt.contains("Host"));
            assert!(prompt.len() > "Host".len());
        } else {
            panic!("expected Action::Menu for OpenVideoMenu");
        }
    }

    #[test]
    fn picker_toggle_and_cloud_mutations_match_stable_ids() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();

        let mut picker_page = Page::default();
        picker_page.folders.nodes = vec![
            FolderHit {
                title: "Folder A".into(),
                meta: "1 video".into(),
                image: String::new(),
                open: Action::None,
                buttons: vec![Button::new(
                    "copy",
                    Action::Run(
                        "cloudFavorites.copyResources",
                        json!({ "srcFolderId": 1000, "targetFolderId": 2001, "aids": [77] }),
                    ),
                )],
                source: 0,
                private: false,
            },
            FolderHit {
                title: "Folder B".into(),
                meta: "5 videos".into(),
                image: String::new(),
                open: Action::None,
                buttons: vec![Button::new(
                    "copy",
                    Action::Run(
                        "cloudFavorites.copyResources",
                        json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
                    ),
                )],
                source: 1,
                private: true,
            },
        ];
        picker_page.extra = json!({
            "folders": [
                { "id": 2001, "title": "Folder A", "mediaCount": 1, "ownership": "created", "intro": "A", "isPrivate": false },
                { "id": 2002, "title": "Folder B", "mediaCount": 5, "ownership": "created", "intro": "B", "isPrivate": true },
            ]
        });
        let picker_route = Route::new(
            "favorites",
            json!({ "tab": "cloud", "srcFolderId": 1000, "mode": "copy", "aid": 77 }),
        );
        let proj = favorites_projection(
            &vm,
            &picker_route,
            &picker_page,
            false,
            false,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(proj["picker"]["rows"][0]["id"], "2001");
        assert_eq!(proj["picker"]["rows"][0]["mediaCount"], 1);
        assert_eq!(proj["picker"]["rows"][1]["id"], "2002");
        assert_eq!(proj["picker"]["rows"][1]["mediaCount"], 5);

        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::PickerToggle { id: "2002".into() },
                &vm,
                &mut menus,
                &picker_route,
                &picker_page,
                false,
                true,
            )
            .0,
            Action::Run(
                "cloudFavorites.copyResources",
                json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::PickerToggle { id: "9999".into() },
                &vm,
                &mut menus,
                &picker_route,
                &picker_page,
                false,
                true,
            )
            .0,
            Action::None
        );

        // EditCloudFolder merges existing folder title/privacy when editing only intro.
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::EditCloudFolder {
                    folder_id: "2002".into(),
                    title: None,
                    intro: Some("Updated Intro".into()),
                    is_private: None,
                },
                &vm,
                &mut menus,
                &picker_route,
                &picker_page,
                false,
                true,
            )
            .0,
            Action::Run(
                "cloudFavorites.edit",
                json!({
                    "folderId": 2002,
                    "title": "Folder B",
                    "intro": "Updated Intro",
                    "isPrivate": true,
                    "isDefault": false,
                    "ownership": "created",
                }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::OrganizeTransfer {
                    target_folder_id: "2002".into(),
                    mode: "move",
                },
                &vm,
                &mut menus,
                &picker_route,
                &picker_page,
                false,
                true,
            )
            .0,
            Action::Run(
                "cloudFavorites.moveResources",
                json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
            )
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::SetPgcFollowStatus {
                    season_id: 99,
                    status: 2,
                },
                &vm,
                &mut menus,
                &picker_route,
                &picker_page,
                false,
                true,
            )
            .0,
            Action::Run("pgc.followStatusUpdate", json!({ "seasonId": 99, "status": 2 }))
        );
        assert_eq!(
            resolve_favorites_action(
                &FavoritesActionOp::UnfollowSeason { season_id: 99 },
                &vm,
                &mut menus,
                &picker_route,
                &picker_page,
                false,
                true,
            )
            .0,
            Action::Run("pgc.follow", json!({ "seasonId": 99, "follow": false }))
        );
    }

    #[test]
    fn history_and_watch_later_strict_id_matching_rejects_missing_ids() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();
        let now_sec = 1_700_000_000_u64;

        let mut hist_page = Page::default();
        hist_page.activity = vec![
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1NEW0001" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("history.cloudRemove", json!({ "kid": "archive_new" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("live", json!({ "roomId": 8842 }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("history.cloudRemove", json!({ "kid": "live_8842" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1OLD0002" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("history.cloudRemove", json!({ "kid": "archive_old" })),
                )],
            },
        ];
        hist_page.extra = json!({
            "items": [
                {
                    "bvid": "BV1NEW0001",
                    "videoId": "BV1NEW0001",
                    "title": "New History",
                    "watchedAt": now_sec,
                    "_library": { "order": 30, "visible": true }
                },
                {
                    "business": "live",
                    "kid": "live_8842",
                    "roomId": 8842,
                    "title": "Live History",
                    "watchedAt": now_sec - 10,
                    "_library": { "order": 20, "visible": true }
                },
                {
                    "bvid": "BV1OLD0002",
                    "videoId": "BV1OLD0002",
                    "title": "Old History",
                    "watchedAt": now_sec - 20,
                    "_library": { "order": 10, "visible": true }
                }
            ]
        });
        let hist_route = Route::new("history", json!({ "tab": "cloud" }));
        let hist_proj =
            history_projection(&vm, &hist_route, &hist_page, false, false, false, 0.0, &mut media);
        let projected_ids: Vec<&str> = hist_proj["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["id"].as_str().unwrap())
            .collect();
        assert_eq!(projected_ids, vec!["BV1NEW0001", "live_8842", "BV1OLD0002"]);

        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "BV1OLD0002".into(),
                },
                &vm,
                &mut menus,
                &hist_route,
                &hist_page,
                true,
            )
            .0,
            Action::Run("history.cloudRemove", json!({ "kid": "archive_old" }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "live_8842".into(),
                },
                &vm,
                &mut menus,
                &hist_route,
                &hist_page,
                true,
            )
            .0,
            Action::Run("history.cloudRemove", json!({ "kid": "live_8842" }))
        );
        assert_eq!(
            resolve_history_action(
                &HistoryActionOp::RemoveItem {
                    id: "BV1GONE".into(),
                },
                &vm,
                &mut menus,
                &hist_route,
                &hist_page,
                true,
            )
            .0,
            Action::None
        );

        let mut later_page = Page::default();
        later_page.activity = vec![
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1LATER_A" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_A" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1LATER_B" }))),
                remove: [Button::new(
                    "remove",
                    Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_B" })),
                )],
            },
        ];
        later_page.extra = json!({
            "_library": { "count": 2 },
            "items": [
                { "videoId": "BV1LATER_A", "bvid": "BV1LATER_A", "title": "A", "_library": { "visible": true } },
                { "videoId": "BV1LATER_B", "bvid": "BV1LATER_B", "title": "B", "_library": { "visible": true } },
            ]
        });
        let later_route = Route::root("later");
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::RemoveItem {
                    id: "BV1LATER_B".into(),
                },
                &vm,
                &mut menus,
                &later_route,
                &later_page,
                true,
            )
            .0,
            Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_B" }))
        );
        assert_eq!(
            resolve_watch_later_action(
                &WatchLaterActionOp::RemoveItem {
                    id: "BV1LATER_MISSING".into(),
                },
                &vm,
                &mut menus,
                &later_route,
                &later_page,
                true,
            )
            .0,
            Action::None
        );
    }

    #[test]
    fn timeline_projection_preserves_all_raw_days_without_window_slicing() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut days = Vec::new();
        for idx in 1..=10 {
            days.push(json!({
                "date": format!("05-{idx:02}"),
                "dayOfWeek": ((idx - 1) % 7) + 1,
                "isToday": idx == 5,
                "episodes": [{ "title": format!("Ep {idx}"), "pubTime": "18:00" }]
            }));
        }
        let mut page = Page::default();
        page.extra = json!({
            "days": days,
            "_library": { "index": 4 }
        });
        let route = Route::new("favorites", json!({ "tab": "timeline", "timelineType": 4 }));
        let proj = favorites_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["mode"], "timeline");
        assert_eq!(proj["timeline"]["timelineType"], 4);
        assert_eq!(proj["timeline"]["selectedDate"], "05-05");
        let out_days = proj["timeline"]["days"].as_array().unwrap();
        assert_eq!(out_days.len(), 10);
        assert_eq!(out_days[4]["isToday"], true);
        assert_eq!(out_days[4]["episodeCount"], 1);
    }
}
