//! Pure non-drawing Rust read-only projections and closed-enum action resolvers
//! for M4 pure TS Signals pages (`Favorites`, `History`, `WatchLater`).
//!
//! Security & architectural invariants:
//! - Zero Skia drawing, zero manual pixel coordinates, zero legacy `Row::Shelf`.
//! - All covers/posters pass through `MediaImageStore` as opaque `"m:N"` keys.
//! - All 64-bit entity IDs are serialized as strings or resolved on the host by index.
//! - `CardMenus` caches finite VM menu templates without retaining row or action payloads.

use std::{borrow::Cow, collections::HashMap};

use chrono::{DateTime, Local};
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

const SEP: &str = " · ";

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

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(SEP)
}

fn cover(item: &Value) -> &str {
    first(item, &["coverResourceId", "coverUrl", "coverId"])
}

fn video_id(item: &Value) -> &str {
    first(item, &["videoId", "id", "bvid"])
}

fn param(key: &str, value: &str) -> Action {
    Action::Run("ui.control", json!({ "kind": key, "value": value }))
}

fn input_action(label: &str, value: &str, action: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: value.into(),
        submit: Box::new(action),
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

fn duration_label(ms: u64) -> String {
    let seconds = ms / 1000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    }
}

fn date_local(value: &Value) -> Option<DateTime<Local>> {
    let stamp = n(value);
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

fn play_count(count: u64, later: bool) -> String {
    if later && count == 0 {
        return String::new();
    }
    let (divisor, unit) = if count >= 100_000_000 {
        (100_000_000., "亿")
    } else if count >= 10_000 {
        (10_000., "万")
    } else {
        return format!("{count}播放");
    };
    let value = count as f64 / divisor;
    let tenths = (value * 10.).floor();
    let rounded = tenths as u64 + u64::from(value.mul_add(10., -tenths) >= 0.5);
    let number = format!("{}.{}", rounded / 10, rounded % 10);
    let number = if later {
        number.trim_end_matches(".0")
    } else {
        &number
    };
    format!("{number}{unit}播放")
}

fn history_bucket(stamp: &Value, today: chrono::NaiveDate) -> u8 {
    match date_local(stamp).map(|d| (today - d.date_naive()).num_days()) {
        Some(..=0) => 0,
        Some(1) => 1,
        Some(2..=6) => 2,
        _ => 3,
    }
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
                    format!("屏蔽「{}」？", v.author()),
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

fn sorted_history_entries(page: &Page) -> Vec<Video<'_>> {
    let mut entries = activity_entries(page);
    entries.sort_by_key(|v| std::cmp::Reverse(n(&v.item["_library"]["order"])));
    entries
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

fn local_sort_id(route: &Route) -> &'static str {
    match s(&route.params["localSort"]) {
        "title" => "title",
        "author" => "author",
        "duration" => "duration",
        _ => "added",
    }
}

fn local_sort_label(sort_id: &str) -> &'static str {
    match sort_id {
        "title" => "标题",
        "author" => "UP 主",
        "duration" => "时长",
        _ => "默认顺序",
    }
}

fn filtered_local_entries<'a>(route: &Route, page: &'a Page) -> Vec<Video<'a>> {
    let lookup: HashMap<_, _> = list(&page.extra["favoriteVideos"])
        .iter()
        .map(|item| (video_id(item), item))
        .collect();
    let mut entries: Vec<Video<'a>> = page
        .folders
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
        .collect();

    let term = s(&route.params["localQuery"]).to_lowercase();
    if !term.is_empty() {
        entries.retain(|v| {
            v.row.title.to_lowercase().contains(term.as_str())
                || v.author().to_lowercase().contains(term.as_str())
        });
    }

    match local_sort_id(route) {
        "title" => entries.sort_by(|a, b| a.row.title.cmp(b.row.title)),
        "author" => {
            entries.sort_by(|a, b| a.author().cmp(b.author()).then_with(|| a.row.title.cmp(b.row.title)));
        }
        "duration" => {
            entries.sort_by(|a, b| n(&b.item["durationMs"]).cmp(&n(&a.item["durationMs"])));
        }
        _ => {}
    }

    entries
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

fn find_video_by_id_or_index<'a>(
    entries: &[Video<'a>],
    index: usize,
    id: Option<&str>,
) -> Option<Video<'a>> {
    if let Some(target_id) = id.filter(|v| !v.is_empty()) {
        entries
            .iter()
            .copied()
            .find(|v| video_business_id(v).as_deref() == Some(target_id))
    } else {
        entries.get(index).copied()
    }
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
    route: &Route,
    today: chrono::NaiveDate,
    media_images: &mut MediaImageStore,
) -> Value {
    let item = v.item;
    let invalid = v.unavailable;
    let ms = n(&item["durationMs"]);
    let pos = n(&item["positionMs"]);
    let watched = item["watched"] == true;
    let is_live = source == Source::History && item["business"] == "live";
    let live_online = is_live && item["liveStatus"] == 1;
    let is_article = source == Source::History && item["business"] == "article";

    let progress: Option<f64> = if !invalid && !is_live && !is_article && ms > 0 {
        if watched || pos.saturating_add(1500) >= ms {
            Some(1.0)
        } else if pos > 0 {
            Some((pos as f64 / ms as f64).clamp(0.0, 1.0))
        } else {
            None
        }
    } else {
        None
    };

    let duration_text = if !invalid && !is_live && !is_article && ms > 0 {
        duration_label(ms)
    } else {
        String::new()
    };

    let mut author = v.author().to_owned();
    if item["business"] == "pgc" {
        let subtitle = join(&[s(&item["badge"]), s(&item["showTitle"])]);
        if !subtitle.is_empty() {
            author = subtitle;
        }
    }
    if source == Source::Cloud && author.is_empty() {
        author = "未知 UP 主".into();
    }
    if invalid && author.is_empty() && source == Source::Later {
        author = "视频已失效".into();
    }

    let mut play_count_text = String::new();
    let mut status_text = String::new();
    if !invalid {
        match source {
            Source::Later => {
                if watched {
                    status_text = "已看完".into();
                } else if pos > 0 {
                    status_text = format!("看到 {}", duration_label(pos));
                } else {
                    play_count_text = play_count(n(&item["playCount"]), true);
                }
            }
            Source::Cloud => {
                play_count_text = play_count(n(&item["playCount"]), false);
            }
            Source::History => {
                status_text = if is_live {
                    String::new()
                } else if is_article {
                    "专栏文章".into()
                } else if watched || (ms > 0 && pos.saturating_add(1500) >= ms) {
                    "已看完".into()
                } else if pos == 0 {
                    "刚刚开始".into()
                } else {
                    format!("看到 {}", duration_label(pos))
                };
            }
            Source::Local => {}
        }
    }

    let time_text = if source == Source::History {
        date_local(&item["watchedAt"]).map_or_else(String::new, |d| {
            let searching =
                route.params["tab"] == "cloud" && !s(&route.params["keyword"]).is_empty();
            let fmt = if searching {
                "%m-%d"
            } else {
                match (today - d.date_naive()).num_days() {
                    ..=0 => "%H:%M",
                    1 => "昨天 %H:%M",
                    _ => "%m-%d",
                }
            };
            d.format(fmt).to_string()
        })
    } else {
        String::new()
    };

    let author_num = n(&item["authorId"]);
    let can_open_author = !is_live
        && !invalid
        && author_num > 0
        && item["business"] != "pgc"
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
    let date_bucket = if source == Source::History {
        history_bucket(&item["watchedAt"], today)
    } else {
        0
    };

    json!({
        "index": index,
        "id": item_id,
        "mediaKey": media_key,
        "coverAsset": cover_asset,
        "title": v.row.title,
        "author": author,
        "authorId": if author_num > 0 { author_num.to_string() } else { String::new() },
        "canOpenAuthor": can_open_author,
        "durationText": duration_text,
        "playCountText": play_count_text,
        "statusText": status_text,
        "timeText": time_text,
        "progress": progress,
        "watched": watched,
        "unavailable": invalid,
        "isLive": is_live,
        "liveOnline": live_online,
        "isArticle": is_article,
        "canOpen": !invalid && v.row.open != &Action::None,
        "hasMenu": has_menu,
        "canRemove": can_remove,
        "dateBucket": date_bucket,
    })
}

fn library_top_tabs(active: &str, picker_only: bool) -> Value {
    let all = [
        ("local", "本地收藏"),
        ("cloud", "B 站收藏"),
        ("later", "稍后再看"),
        ("pgc", "追番追剧"),
    ];
    let slice = if picker_only { &all[..2] } else { &all[..] };
    Value::Array(
        slice
            .iter()
            .map(|&(id, label)| {
                json!({
                    "id": id,
                    "label": label,
                    "active": id == active,
                })
            })
            .collect(),
    )
}

fn create_cloud_action(page: &Page) -> Action {
    if page.folders.create.is_empty() {
        Action::None
    } else {
        Action::Menu(page.folders.create.clone())
    }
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

fn day_window(days: &[Value], date: &str) -> (usize, usize, usize) {
    let today = days
        .iter()
        .position(|d| d["isToday"] == true)
        .map(|i| i as isize)
        .unwrap_or(-1);
    let selected = if date.is_empty() {
        None
    } else {
        days.iter().position(|d| s(&d["date"]) == date)
    };
    let len = days.len() as isize;
    let start = (today - 3).min(len - 7).max(0) as usize;
    let index = selected.unwrap_or_else(|| today.max(0) as usize);
    let end = (start + 7).min(days.len());
    (index, start, end)
}

fn weekday_label(day_of_week: u64, is_today: bool) -> &'static str {
    if is_today {
        return "今天";
    }
    match day_of_week {
        1 => "周一",
        2 => "周二",
        3 => "周三",
        4 => "周四",
        5 => "周五",
        6 => "周六",
        7 => "周日",
        _ => "",
    }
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

/// Builds the read-only `FavoritesProjection` JSON for M4 `Favorites` (all 5 modes).
#[allow(clippy::too_many_arguments)]
pub(crate) fn favorites_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    queue_visible: bool,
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
    let top_active = match mode {
        "cloud" => "cloud",
        "pgc" | "timeline" => "pgc",
        "picker" => {
            if tab == "cloud" {
                "cloud"
            } else {
                "local"
            }
        }
        _ => "local",
    };
    let top_tabs = library_top_tabs(top_active, picker && !organize);
    let today = Local::now().date_naive();

    let mut gate_payload = Value::Null;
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
            let title = match kind {
                "move" => "移动至收藏夹",
                "copy" => "复制至收藏夹",
                "transfer" => "选择目标收藏夹",
                _ => "收藏到",
            };
            let draft = if !organize {
                read_picker(vm, route, page, pending, loading)
            } else {
                Picker::default()
            };
            let entries = &page.folders.nodes;
            let picker_loading = entries.is_empty() && loading;
            let rows: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(index, row)| {
                    let count_text = row.meta.rsplit(SEP).next().unwrap_or_default();
                    let (checked, can_click) = if organize {
                        let has_action = match kind {
                            "move" => row.buttons.iter().any(|b| {
                                matches!(
                                    &b.action,
                                    Action::Confirm(_, inner)
                                        if matches!(&**inner, Action::Run("cloudFavorites.moveResources", _))
                                )
                            }),
                            "copy" => row.buttons.iter().any(|b| {
                                matches!(&b.action, Action::Run("cloudFavorites.copyResources", _))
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
                    let fid =
                        picker_row_business_id(row, page).unwrap_or_else(|| index.to_string());
                    json!({
                        "index": index,
                        "id": fid,
                        "title": row.title,
                        "countText": count_text,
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
                "title": title,
                "sourceTitle": s(&route.params["sourceTitle"]),
                "submitLabel": if pending { "保存中…" } else { "完成" },
                "canSubmit": !pending && can_submit,
                "canCancel": !pending && can_cancel,
                "canCreate": organize && !page.folders.create.is_empty(),
                "emptyText": if organize { "暂无其他自建收藏夹" } else { "暂无可用的收藏夹" },
                "error": !picker_loading && entries.is_empty() && page.extra["pickerError"] == true,
                "loading": picker_loading,
                "pending": pending,
                "rows": rows,
            });
        }
        "cloud" => {
            if gate {
                gate_payload = json!({
                    "icon": "cloud",
                    "title": "未登录 B 站账号",
                    "hint": "登录后可同步浏览 B 站云端收藏夹、一键播放或导入本地",
                    "buttonLabel": "去登录",
                });
            } else {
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
                        let count_text = format!("{} 个视频", n(&folder["mediaCount"]));
                        ordered_folders.push(json!({
                            "id": fid.to_string(),
                            "title": node.title,
                            "meta": node.meta,
                            "countText": count_text,
                            "coverAsset": cover_asset,
                            "active": fid == selected,
                            "isPrivate": folder["isPrivate"] == true,
                            "subscribed": collected,
                            "hasMenu": !node.buttons.is_empty(),
                        }));
                    }
                }
                let current_folder = current.map_or(&Value::Null, |(f, _)| f);
                let detail_title = if !s(&current_folder["title"]).is_empty() {
                    s(&current_folder["title"])
                } else {
                    s(&page.extra["title"])
                };
                let media_count = current_folder["mediaCount"]
                    .as_u64()
                    .unwrap_or_else(|| n(&page.extra["mediaCount"]));
                let mut detail_subtitle = format!("共 {media_count} 个视频");
                if current_folder["ownership"] == "collected" {
                    detail_subtitle =
                        join(&[&detail_subtitle, "订阅", s(&current_folder["ownerName"])]);
                }
                let detail_intro = if !s(&current_folder["intro"]).is_empty() {
                    s(&current_folder["intro"])
                } else {
                    s(&page.extra["intro"])
                };
                let detail_menu = build_cloud_detail_menu(page, current.map(|(_, n)| n));
                let keyword = s(&route.params["keyword"]);
                let active_order = match s(&route.params["order"]) {
                    "view" => "view",
                    "pubtime" => "pubtime",
                    _ => "mtime",
                };
                let orders = [
                    ("mtime", "最近收藏"),
                    ("view", "最多播放"),
                    ("pubtime", "最新投稿"),
                ]
                .into_iter()
                .map(|(id, label)| {
                    json!({
                        "id": id,
                        "label": label,
                        "active": id == active_order,
                    })
                })
                .collect::<Vec<_>>();
                let entries = cloud_entries(page);
                let videos: Vec<Value> = entries
                    .iter()
                    .enumerate()
                    .map(|(idx, &v)| {
                        project_video_item(idx, v, Source::Cloud, route, today, media_images)
                    })
                    .collect();
                let empty_text = if keyword.is_empty() {
                    "这个收藏夹还是空的".to_owned()
                } else {
                    format!("未找到包含「{keyword}」的收藏视频")
                };
                let footer_text = format!("已加载全部 {} 个条目", videos.len());
                cloud_payload = json!({
                    "external": external,
                    "folders": ordered_folders,
                    "createdCount": created_count,
                    "subscribedCount": subscribed_count,
                    "activeFolderId": if selected > 0 { selected.to_string() } else { String::new() },
                    "hasFolderParam": param_fid > 0,
                    "detailTitle": detail_title,
                    "detailSubtitle": detail_subtitle,
                    "detailIntro": detail_intro,
                    "detailPrivate": current_folder["isPrivate"] == true,
                    "mediaCount": media_count,
                    "canCreate": !page.folders.create.is_empty(),
                    "hasDetailMenu": !detail_menu.is_empty(),
                    "showSearch": media_count >= 12 || !keyword.is_empty(),
                    "keyword": keyword,
                    "orders": orders,
                    "videos": videos,
                    "resourcesError": page.extra["resourcesError"] == true,
                    "loading": loading && current.is_none() && entries.is_empty(),
                    "hasMore": page.next.is_some(),
                    "emptyText": empty_text,
                    "footerText": footer_text,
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
            let total_str = page.extra["total"]
                .as_u64()
                .map(|x| x.to_string())
                .or_else(|| {
                    let t = s(&page.extra["total"]);
                    (!t.is_empty()).then(|| t.to_owned())
                })
                .unwrap_or_else(|| records.to_string());
            let kind_tabs = vec![
                json!({
                    "label": "追番",
                    "active": follow_type == 1,
                    "tab": "pgc",
                    "followType": 1,
                    "followStatus": if gate || pgc_loading { Value::Null } else { json!(follow_status) },
                }),
                json!({
                    "label": "追剧",
                    "active": follow_type == 2,
                    "tab": "pgc",
                    "followType": 2,
                    "followStatus": if gate || pgc_loading { Value::Null } else { json!(follow_status) },
                }),
                json!({
                    "label": "时间表",
                    "active": false,
                    "tab": "timeline",
                }),
            ];
            let marks = ["想看", "在看", "看过"];
            let status_labels = ["全部", "想看", "在看", "看过"];
            let status_tabs: Vec<Value> = if gate {
                Vec::new()
            } else {
                status_labels
                    .iter()
                    .enumerate()
                    .map(|(i, &label)| {
                        json!({
                            "label": label,
                            "active": follow_status as usize == i,
                            "tab": "pgc",
                            "followType": follow_type,
                            "followStatus": i,
                        })
                    })
                    .collect()
            };
            let notice = if gate {
                json!({
                    "title": "未登录 B 站账号",
                    "hint": "登录后同步查看你的追番与追剧清单及续看进度，也可切至上方「时间表」免登录浏览本周新番排期",
                    "buttonLabel": "去登录",
                    "actionKind": "login",
                })
            } else if !pgc_loading && records == 0 {
                if follow_status == 0 {
                    json!({
                        "title": if follow_type == 2 { "还没有追剧记录" } else { "还没有追番记录" },
                        "hint": "可在搜索页「番剧 / 影视」或播放页一键加入",
                        "buttonLabel": "去搜索发现",
                        "actionKind": "search",
                    })
                } else {
                    json!({
                        "title": format!(
                            "暂无「{}」的{}",
                            status_labels[follow_status as usize],
                            if follow_type == 2 { "影视" } else { "番剧" }
                        ),
                        "hint": "可在卡片更多菜单或播放页调整观影状态",
                        "buttonLabel": "查看全部",
                        "actionKind": "resetStatus",
                        "followType": follow_type,
                    })
                }
            } else {
                Value::Null
            };
            let with_status = follow_status == 0;
            let items: Vec<Value> = if gate || pgc_loading {
                Vec::new()
            } else {
                entries
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        let season_id = n(&item["seasonId"]);
                        let status = n(&item["followStatus"]);
                        let selected_mark = marks
                            .get(status.saturating_sub(1) as usize)
                            .copied()
                            .unwrap_or("");
                        let meta_text = join(&[
                            s(&item["seasonTypeName"]),
                            s(&item["indexShow"]),
                            if with_status { selected_mark } else { "" },
                        ]);
                        let raw_progress = s(&item["progress"]);
                        let watched = !raw_progress.is_empty() && raw_progress != "尚未观看";
                        let progress_text = if watched {
                            raw_progress.to_owned()
                        } else {
                            "尚未观看".to_owned()
                        };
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
                            "metaText": meta_text,
                            "progressText": progress_text,
                            "watched": watched,
                            "followStatus": status,
                        })
                    })
                    .collect()
            };
            pgc_payload = json!({
                "kindTabs": kind_tabs,
                "statusTabs": status_tabs,
                "countText": if gate || pgc_loading { String::new() } else { format!("共 {total_str} 部") },
                "loading": !gate && pgc_loading,
                "hasMore": page.next.is_some(),
                "notice": notice,
                "items": items,
                "footerText": format!("已显示全部 {total_str} 部"),
            });
        }
        "timeline" => {
            let timeline_type = match n(&route.params["timelineType"]) {
                4 => 4u8,
                _ => 1u8,
            };
            let days = list(&page.extra["days"]);
            let req_date = s(&route.params["date"]);
            let (selected_idx, start, end) = day_window(days, req_date);
            let selected_day = days.get(selected_idx);
            let calendar_loading = loading && days.is_empty();
            let kind_tabs = vec![
                json!({ "label": "追番", "active": false, "tab": "pgc", "followType": 1 }),
                json!({ "label": "追剧", "active": false, "tab": "pgc", "followType": 2 }),
                json!({ "label": "时间表", "active": true, "tab": "timeline" }),
            ];
            let type_tabs = [("番剧", 1u8), ("国创", 4u8)]
                .into_iter()
                .map(|(label, value)| {
                    json!({
                        "label": label,
                        "active": timeline_type == value,
                        "tab": "timeline",
                        "timelineType": value,
                    })
                })
                .collect::<Vec<_>>();
            let selected_date = selected_day.map(|d| s(&d["date"])).unwrap_or("");
            let day_tabs: Vec<Value> = days
                .get(start..end)
                .unwrap_or(&[])
                .iter()
                .map(|day| {
                    let date_str = s(&day["date"]);
                    let week = weekday_label(n(&day["dayOfWeek"]), day["isToday"] == true);
                    let label = if date_str.is_empty() {
                        week.to_owned()
                    } else {
                        format!("{week} {date_str}")
                    };
                    json!({
                        "label": label,
                        "active": date_str == selected_date,
                        "tab": "timeline",
                        "timelineType": timeline_type,
                        "date": date_str,
                    })
                })
                .collect();
            let day_idx = page.extra["_library"]["index"]
                .as_u64()
                .map(|v| v as usize)
                .unwrap_or(selected_idx);
            let episodes = days
                .get(day_idx)
                .map_or(&[][..], |d| list(&d["episodes"]));
            let items: Vec<Value> = page
                .calendar
                .iter()
                .enumerate()
                .filter_map(|(index, slot)| {
                    let item = episodes.get(slot.index)?;
                    let title = s(&item["title"]);
                    let title_text = if title.is_empty() { "未命名番剧" } else { title };
                    let pub_time = s(&item["pubTime"]);
                    let pub_time_text = if pub_time.is_empty() { "--:--" } else { pub_time };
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
                        "title": title_text,
                        "coverAsset": cover_asset,
                        "pubTime": pub_time_text,
                        "stateText": slot.state,
                        "published": slot.published,
                        "followsText": s(&item["follows"]),
                    }))
                })
                .collect();
            let count_text = selected_day
                .map(|d| format!("当日 {} 部", list(&d["episodes"]).len()))
                .unwrap_or_default();
            timeline_payload = json!({
                "kindTabs": kind_tabs,
                "typeTabs": type_tabs,
                "dayTabs": day_tabs,
                "countText": count_text,
                "loading": calendar_loading,
                "emptyText": "当天暂无排期更新",
                "items": items,
            });
        }
        _ => {
            let folder_list = &page.folders.nodes;
            let active_id = active_local_folder_id(route, page);
            let has_folder_param = !s(&route.params["folderId"]).is_empty();
            let mut paths = Vec::new();
            folder_paths(&page.extra["favorites"], "", &mut paths);
            let (selected_node, selected_path) = paths
                .iter()
                .find(|(node, _)| s(&node["id"]) == active_id)
                .map_or(
                    (&page.extra["favorites"], s(&page.extra["favorites"]["name"])),
                    |(node, p)| (*node, p.as_str()),
                );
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
                    let count_text = hit.meta.split('·').next().unwrap_or("").trim();
                    Some(json!({
                        "id": fid,
                        "title": hit.title,
                        "meta": hit.meta,
                        "countText": count_text,
                        "coverAsset": cover_asset,
                        "active": fid == active_id,
                        "isPrivate": hit.private,
                        "subscribed": false,
                        "hasMenu": !hit.buttons.is_empty(),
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
            let query = s(&route.params["localQuery"]);
            let sort_id = local_sort_id(route);
            let sort_label = local_sort_label(sort_id);
            let sort_choices: Vec<Value> = [
                ("added", "默认顺序"),
                ("title", "标题"),
                ("author", "UP 主"),
                ("duration", "时长"),
            ]
            .into_iter()
            .map(|(id, label)| {
                json!({
                    "id": id,
                    "label": label,
                    "active": id == sort_id,
                })
            })
            .collect();
            let entries = filtered_local_entries(route, page);
            let videos: Vec<Value> = entries
                .iter()
                .enumerate()
                .map(|(idx, &v)| {
                    project_video_item(idx, v, Source::Local, route, today, media_images)
                })
                .collect();
            let detail_loading = loading && entries.is_empty() && !selected_node.is_object();
            let folder_loading = loading && folder_list.is_empty();
            let detail_menu = build_local_detail_menu(page, active_id);
            let empty_text = if !query.is_empty() {
                format!("当前收藏夹中没有匹配「{query}」的视频")
            } else {
                "这个收藏夹还是空的".to_owned()
            };
            local_payload = json!({
                "folders": folders,
                "activeFolderId": active_id,
                "hasFolderParam": has_folder_param,
                "selectedPath": selected_path,
                "canCreate": page.folders.create.first().is_some_and(|b| b.action != Action::None),
                "canCreateChild": page.folders.create.get(1).is_some_and(|b| b.action != Action::None),
                "hasDetailMenu": !detail_menu.is_empty(),
                "query": query,
                "sortId": sort_id,
                "sortLabel": sort_label,
                "sortChoices": sort_choices,
                "childFolders": child_folders,
                "videos": videos,
                "loading": detail_loading,
                "folderLoading": folder_loading,
                "emptyText": empty_text,
                "canClearQuery": !query.is_empty(),
            });
        }
    }

    json!({
        "mode": mode,
        "organize": organize,
        "topTabs": top_tabs,
        "gate": gate_payload,
        "queueVisible": queue_visible,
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

fn build_local_detail_menu(page: &Page, active_id: &str) -> Vec<Button> {
    let mut menu = page
        .folders
        .nodes
        .iter()
        .find_map(|hit| {
            let r = RowRef::from_folder(hit).route()?;
            (r.name == "favorites" && s(&r.params["folderId"]) == active_id)
                .then(|| hit.buttons.clone())
        })
        .unwrap_or_default();
    menu.extend(page.folders.menu.iter().filter_map(|slot| match slot {
        MenuSlot::Bound(b) => Some(b.clone()),
        _ => None,
    }));
    menu
}

fn build_cloud_detail_menu(page: &Page, selected: Option<&FolderHit>) -> Vec<Button> {
    let bound = selected.map_or(&[][..], |hit| hit.buttons.as_slice());
    page.folders
        .menu
        .iter()
        .filter_map(|slot| match slot {
            MenuSlot::Bound(b) => Some(b.clone()),
            MenuSlot::Edits(label) => {
                let edits: Vec<_> = bound
                    .iter()
                    .filter(|b| match &b.action {
                        Action::Confirm(_, a) | Action::Input { submit: a, .. } => {
                            matches!(&**a, Action::Run("cloudFavorites.edit", _))
                        }
                        _ => false,
                    })
                    .cloned()
                    .collect();
                (!edits.is_empty()).then(|| Button::new(label, Action::Menu(edits)))
            }
            MenuSlot::Delete(label) => bound.iter().find_map(|b| match &b.action {
                Action::Confirm(_, action)
                    if matches!(&**action, Action::Run("cloudFavorites.delete", _)) =>
                {
                    Some(Button::new(label, b.action.clone()))
                }
                _ => None,
            }),
            MenuSlot::Detach => bound
                .iter()
                .find(|b| {
                    matches!(
                        &b.action,
                        Action::Confirm(_, a)
                            if matches!(&**a, Action::Run("cloudFavorites.unsubscribe", _))
                    )
                })
                .cloned(),
        })
        .collect()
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
    let top_tabs = json!([
        { "id": "local", "label": "本地", "active": !cloud },
        { "id": "cloud", "label": "B 站云端", "active": cloud },
    ]);

    if gate {
        return json!({
            "cloud": cloud,
            "gate": {
                "icon": "history",
                "title": "未登录 B 站账号",
                "hint": "登录后同步查看 B 站云端观看历史，支持跨设备断点续播。",
                "buttonLabel": "去登录",
            },
            "topTabs": top_tabs,
            "loading": false,
            "pending": pending,
            "hasMore": false,
            "query": "",
            "searching": false,
            "showSearch": false,
            "placeholder": "搜索 B 站云端历史…",
            "countText": "",
            "canClearLocal": false,
            "activeBusiness": "all",
            "businessFilters": [],
            "hasCloudMenu": false,
            "paused": false,
            "pausedLabel": "已暂停记录 B 站云端观看历史",
            "resumeLabel": "恢复记录",
            "searchBannerText": "",
            "resetLabel": Value::Null,
            "emptyText": "",
            "footerText": "",
            "groupLabels": ["今天", "昨天", "本周", "更早"],
            "items": [],
            "coarse": coarse,
            "initialScrollY": 0.0,
        });
    }

    let query = history_query(route);
    let filtered = !query.is_empty();
    let searching = cloud && filtered;
    let total_records = list(&page.extra["items"]).len();
    let count_text = if total_records > 0 {
        format!("{total_records} 条记录")
    } else {
        String::new()
    };
    let active_business = match s(&route.params["business"]) {
        "archive" => "archive",
        "pgc" => "pgc",
        "live" => "live",
        _ => "all",
    };
    let business_meta = [
        ("all", "全部", "云端"),
        ("archive", "视频", "视频"),
        ("pgc", "番剧", "番剧与影视"),
        ("live", "直播", "直播"),
    ];
    let current_empty_label = business_meta
        .iter()
        .find(|&&(id, _, _)| id == active_business)
        .map_or("云端", |&(_, _, empty)| empty);
    let business_filters: Vec<Value> = if cloud {
        business_meta
            .iter()
            .map(|&(id, label, _)| {
                json!({
                    "id": id,
                    "label": label,
                    "active": id == active_business,
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    let cloud_menu = build_history_cloud_menu(cloud, page);
    let paused = page.extra["paused"] == true;
    let entries = sorted_history_entries(page);
    let today = Local::now().date_naive();
    let items: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(idx, &v)| project_video_item(idx, v, Source::History, route, today, media_images))
        .collect();
    let empty_text = if searching {
        format!("未找到与“{query}”匹配的云端历史记录。")
    } else if cloud {
        format!("暂无{current_empty_label}观看历史")
    } else if filtered {
        "没有找到匹配的观看记录".to_owned()
    } else {
        "还没有观看历史".to_owned()
    };
    let reset_label = if filtered {
        Some(if cloud { "清除搜索" } else { "清除筛选" })
    } else {
        None
    };

    json!({
        "cloud": cloud,
        "gate": Value::Null,
        "topTabs": top_tabs,
        "loading": loading && entries.is_empty(),
        "pending": pending,
        "hasMore": page.next.is_some(),
        "query": query,
        "searching": searching,
        "showSearch": cloud || total_records >= 10 || filtered,
        "placeholder": if cloud { "搜索 B 站云端历史…" } else { "搜索历史记录" },
        "countText": count_text,
        "canClearLocal": !cloud && total_records > 0,
        "activeBusiness": active_business,
        "businessFilters": business_filters,
        "hasCloudMenu": !cloud_menu.is_empty(),
        "paused": paused,
        "pausedLabel": "已暂停记录 B 站云端观看历史",
        "resumeLabel": "恢复记录",
        "searchBannerText": if searching { format!("关键词“{query}”的云端历史结果") } else { String::new() },
        "resetLabel": reset_label,
        "emptyText": empty_text,
        "footerText": if searching { "已显示全部搜索结果" } else { "已显示全部云端历史" },
        "groupLabels": ["今天", "昨天", "本周", "更早"],
        "items": items,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

fn build_history_cloud_menu(cloud: bool, page: &Page) -> Vec<Button> {
    if !cloud || !page.extra["items"].is_array() {
        return Vec::new();
    }
    let mut menu = Vec::new();
    if page.extra["shadowError"] == true {
        menu.push(Button::new("无法读取云端记录状态，重试", Action::Refresh));
    }
    if let Some(paused) = page.extra["paused"].as_bool() {
        menu.push(
            Button::new(
                "暂停记录云端历史",
                Action::Run("history.cloudShadowSet", json!({ "paused": !paused })),
            )
            .active(paused),
        );
    }
    menu.push(Button::new(
        "清空云端历史",
        Action::Confirm(
            "清空 B 站账号下的全部观看历史？其他设备上的云端记录也会删除。".into(),
            Box::new(Action::Run("history.cloudClear", json!({}))),
        ),
    ));
    menu
}

/// Builds the read-only `WatchLaterProjection` JSON for M4 `WatchLater`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn watch_later_projection(
    vm: &Program,
    route: &Route,
    page: &Page,
    loading: bool,
    pending: bool,
    queue_visible: bool,
    coarse: bool,
    initial_scroll_y: f32,
    media_images: &mut MediaImageStore,
) -> Value {
    let hydrated = hydrate_library_page(vm, route, page, loading);
    let page = hydrated.as_ref();
    let gate = gate_required(page);
    let top_tabs = library_top_tabs("later", false);

    if gate {
        return json!({
            "gate": {
                "icon": "later",
                "title": "未登录 B 站账号",
                "hint": "登录后管理 B 站稍后再看",
                "buttonLabel": "去登录",
            },
            "topTabs": top_tabs,
            "loading": false,
            "pending": pending,
            "filterPending": false,
            "allLabel": "全部",
            "unfinishedLabel": "未看完",
            "totalCount": 0,
            "watchedCount": 0,
            "queueVisible": queue_visible,
            "showQueue": false,
            "hasCleanMenu": false,
            "emptyText": "",
            "hintText": "",
            "resetLabel": Value::Null,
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
    let label = |name: &str, count: usize| {
        if show_loading {
            name.to_owned()
        } else {
            format!("{name} {count}")
        }
    };
    let all_label = label("全部", total);
    let unfinished_label = label("未看完", total.saturating_sub(watched));
    let entries = activity_entries(page);
    let today = Local::now().date_naive();
    let items: Vec<Value> = entries
        .iter()
        .enumerate()
        .map(|(idx, &v)| project_video_item(idx, v, Source::Later, route, today, media_images))
        .collect();
    let clean_menu = build_watch_later_clean_menu(total, watched);

    json!({
        "gate": Value::Null,
        "topTabs": top_tabs,
        "loading": show_loading,
        "pending": pending,
        "filterPending": filter_pending,
        "allLabel": all_label,
        "unfinishedLabel": unfinished_label,
        "totalCount": total,
        "watchedCount": watched,
        "queueVisible": queue_visible,
        "showQueue": total > 0,
        "hasCleanMenu": !clean_menu.is_empty(),
        "emptyText": if filter_pending { "列表里的视频都看完了" } else { "稍后再看列表为空" },
        "hintText": if filter_pending { "" } else { "可在任意视频卡片「⋯」或播放页一键加入" },
        "resetLabel": if filter_pending { Some(&all_label) } else { None },
        "items": items,
        "coarse": coarse,
        "initialScrollY": initial_scroll_y.max(0.0),
    })
}

fn build_watch_later_clean_menu(total: usize, watched: usize) -> Vec<Button> {
    let mut menu = Vec::new();
    if watched > 0 {
        menu.push(Button::new(
            "清理已看完",
            Action::Confirm(
                "从稍后再看移除所有已看完的视频？".into(),
                Box::new(Action::Run("watchLater.clearViewed", json!({}))),
            ),
        ));
    }
    if total > 0 {
        menu.push(Button::new(
            "清空列表",
            Action::Confirm(
                "清空 B 站稍后再看的全部视频？".into(),
                Box::new(Action::Run("watchLater.clearAll", json!({}))),
            ),
        ));
    }
    menu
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
                let mut next = page
                    .folders
                    .nodes
                    .iter()
                    .find_map(|hit| {
                        let r = RowRef::from_folder(hit).route()?;
                        (r.name == "favorites" && s(&r.params["folderId"]) == folder_id)
                            .then(|| r.clone())
                    })
                    .unwrap_or_else(|| Route::new("favorites", json!({ "folderId": folder_id })));
                next.params["localSort"] = route.params["localSort"].clone();
                let action = if *replace {
                    Action::Replace(next)
                } else {
                    Action::Go(next)
                };
                (action, None)
            }
        }
        FavoritesActionOp::OpenFolderMenu {
            scope,
            folder_id,
            anchor,
        } => {
            let buttons = if *scope == "cloud" {
                let target_fid = folder_id.parse::<u64>().unwrap_or(0);
                page.folders
                    .nodes
                    .iter()
                    .find(|hit| {
                        RowRef::from_folder(hit)
                            .route()
                            .is_some_and(|r| n(&r.params["folderId"]) == target_fid)
                    })
                    .map(|hit| hit.buttons.clone())
                    .unwrap_or_default()
            } else {
                page.folders
                    .nodes
                    .iter()
                    .find(|hit| {
                        RowRef::from_folder(hit)
                            .route()
                            .is_some_and(|r| s(&r.params["folderId"]) == folder_id)
                    })
                    .map(|hit| hit.buttons.clone())
                    .unwrap_or_default()
            };
            let action = if buttons.is_empty() {
                Action::None
            } else {
                Action::Menu(buttons)
            };
            (action, *anchor)
        }
        FavoritesActionOp::OpenFolderSelectMenu { anchor } => {
            let active_id = active_local_folder_id(route, page);
            let mut paths = Vec::new();
            folder_paths(&page.extra["favorites"], "", &mut paths);
            let choices: Vec<Button> = paths
                .iter()
                .map(|(node, label)| {
                    let id = s(&node["id"]);
                    let mut next = Route::new("favorites", json!({ "folderId": id }));
                    next.params["localSort"] = route.params["localSort"].clone();
                    Button::new(label, Action::Replace(next)).active(id == active_id)
                })
                .collect();
            let action = if choices.is_empty() {
                Action::None
            } else {
                Action::Menu(choices)
            };
            (action, *anchor)
        }
        FavoritesActionOp::OpenSortMenu { anchor } => {
            let active = local_sort_id(route);
            let choices: Vec<Button> = [
                ("added", "默认顺序"),
                ("title", "标题"),
                ("author", "UP 主"),
                ("duration", "时长"),
            ]
            .into_iter()
            .map(|(id, label)| Button::new(label, param("localSort", id)).active(id == active))
            .collect();
            (Action::Menu(choices), *anchor)
        }
        FavoritesActionOp::SetLocalQuery { query } => (param("localQuery", query), None),
        FavoritesActionOp::SetLocalSort { sort } => (param("localSort", sort), None),
        FavoritesActionOp::PromptLocalQuery => {
            let current = s(&route.params["localQuery"]);
            (
                input_action("筛选当前收藏夹", current, param("localQuery", "$input")),
                None,
            )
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
        FavoritesActionOp::PromptCloudKeyword => {
            let current = s(&route.params["keyword"]);
            let mut next = route.params.clone();
            let actual = page.extra["folderId"]
                .as_u64()
                .or_else(|| s(&page.extra["folderId"]).parse().ok())
                .unwrap_or_else(|| n(&route.params["folderId"]));
            if actual > 0 {
                next["folderId"] = json!(actual);
            }
            next["keyword"] = json!("$input");
            (
                input_action(
                    "搜索收藏夹内视频",
                    current,
                    Action::Replace(Route::new("favorites", next)),
                ),
                None,
            )
        }
        FavoritesActionOp::CreateFolder { scope, anchor } => {
            if *scope == "cloud" || organize {
                (create_cloud_action(page), *anchor)
            } else {
                let idx = if anchor.is_some()
                    && !s(&route.params["folderId"]).is_empty()
                    && page.folders.create.len() > 1
                {
                    1
                } else {
                    0
                };
                let action = page
                    .folders
                    .create
                    .get(idx)
                    .or_else(|| page.folders.create.first())
                    .map_or(Action::None, |b| b.action.clone());
                (action, *anchor)
            }
        }
        FavoritesActionOp::OpenDetailMenu { scope, anchor } => {
            let buttons = if *scope == "cloud" {
                let raw_folders = list(&page.extra["folders"]);
                let selected = page.extra["folderId"]
                    .as_u64()
                    .or_else(|| s(&page.extra["folderId"]).parse().ok())
                    .unwrap_or_else(|| n(&route.params["folderId"]));
                let current = page.folders.nodes.iter().find(|hit| {
                    raw_folders
                        .get(hit.source)
                        .is_some_and(|f| n(&f["id"]) == selected)
                });
                build_cloud_detail_menu(page, current)
            } else {
                build_local_detail_menu(page, active_local_folder_id(route, page))
            };
            let action = if buttons.is_empty() {
                Action::None
            } else {
                Action::Menu(buttons)
            };
            (action, *anchor)
        }
        FavoritesActionOp::PlayAll | FavoritesActionOp::EnqueueAll => {
            let start = matches!(op, FavoritesActionOp::PlayAll);
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                filtered_local_entries(route, page)
            };
            let items: Vec<Value> = entries
                .iter()
                .filter(|v| !v.unavailable && v.row.route().is_some_and(|r| r.name == "detail"))
                .map(Video::queue)
                .collect();
            (queue_action(start, &items), None)
        }
        FavoritesActionOp::OpenVideo { index } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                filtered_local_entries(route, page)
            };
            let action = entries
                .get(*index)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone());
            (action, None)
        }
        FavoritesActionOp::RemoveVideo { index, id } => {
            let entries = if tab == "cloud" {
                cloud_entries(page)
            } else {
                filtered_local_entries(route, page)
            };
            let action = find_video_by_id_or_index(&entries, *index, id.as_deref())
                .map_or(Action::None, resolve_video_remove);
            (action, None)
        }
        FavoritesActionOp::OpenVideoAuthor { mid } => {
            (Action::Go(Route::new("space", json!({ "mid": mid }))), None)
        }
        FavoritesActionOp::OpenVideoMenu { index, anchor } => {
            let (source, entries) = if tab == "cloud" {
                (Source::Cloud, cloud_entries(page))
            } else {
                (Source::Local, filtered_local_entries(route, page))
            };
            let action = entries.get(*index).map_or(Action::None, |&v| {
                resolve_video_menu(vm, card_menus, v, source, queue_visible)
            });
            (action, *anchor)
        }
        FavoritesActionOp::PickerToggle { index, id } => {
            if pending {
                return (Action::None, None);
            }
            let resolved_index = if let Some(target_id) = id.as_deref().filter(|v| !v.is_empty()) {
                let Some(pos) = page.folders.nodes.iter().position(|row| {
                    picker_row_business_id(row, page).as_deref() == Some(target_id)
                }) else {
                    return (Action::None, None);
                };
                pos
            } else {
                *index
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
                            .find_map(|btn| match &btn.action {
                                Action::Confirm(_, inner)
                                    if matches!(
                                        &**inner,
                                        Action::Run("cloudFavorites.moveResources", _)
                                    ) =>
                                {
                                    Some(btn.action.clone())
                                }
                                _ => None,
                            })
                            .unwrap_or(Action::None),
                        "copy" => row
                            .buttons
                            .iter()
                            .find_map(|btn| match &btn.action {
                                Action::Run("cloudFavorites.copyResources", _) => {
                                    Some(btn.action.clone())
                                }
                                _ => None,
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
        FavoritesActionOp::OpenSeasonMenu { index, anchor } => {
            let follow_type = n(&route.params["followType"]);
            let action = list(&page.extra["items"])
                .get(*index)
                .and_then(|item| {
                    let season = n(&item["seasonId"]);
                    if season == 0 {
                        return None;
                    }
                    let status = n(&item["followStatus"]);
                    let title = s(&item["title"]);
                    let marks = [(1u8, "标记为想看"), (2u8, "标记为在看"), (3u8, "标记为看过")];
                    let mut buttons: Vec<Button> = marks
                        .into_iter()
                        .map(|(next, label)| {
                            Button::new(
                                label,
                                Action::Run(
                                    "pgc.followStatusUpdate",
                                    json!({ "seasonId": season, "status": next }),
                                ),
                            )
                            .active(u64::from(next) == status)
                        })
                        .collect();
                    buttons.push(Button::new(
                        if follow_type == 2 { "取消追剧" } else { "取消追番" },
                        Action::Confirm(
                            format!("不再追看“{title}”？"),
                            Box::new(Action::Run(
                                "pgc.follow",
                                json!({ "seasonId": season, "follow": false }),
                            )),
                        ),
                    ));
                    Some(Action::Menu(buttons))
                })
                .unwrap_or(Action::None);
            (action, *anchor)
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
    let cloud = s(&route.params["tab"]) == "cloud";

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
        HistoryActionOp::PromptSearch => {
            let keyword = history_query(route);
            (
                input_action(
                    "输入标题或 UP 主名称",
                    keyword,
                    Action::Replace(Route::new(
                        "history",
                        json!({
                            "tab": route.params["tab"],
                            "business": route.params["business"],
                            "keyword": "$input",
                        }),
                    )),
                ),
                None,
            )
        }
        HistoryActionOp::ClearSearch => (reset_history(route), None),
        HistoryActionOp::ClearLocalHistory => (
            Action::Confirm(
                "清空这台设备上的全部观看记录？".into(),
                Box::new(Action::Run("history.clear", json!({}))),
            ),
            None,
        ),
        HistoryActionOp::OpenCloudMenu { anchor } => {
            let menu = build_history_cloud_menu(cloud, page);
            let action = if menu.is_empty() {
                Action::None
            } else {
                Action::Menu(menu)
            };
            (action, *anchor)
        }
        HistoryActionOp::ResumeCloudHistory => (
            Action::Run("history.cloudShadowSet", json!({ "paused": false })),
            None,
        ),
        HistoryActionOp::RetryCloudShadow => (Action::Refresh, None),
        HistoryActionOp::OpenItem { index } => {
            let entries = sorted_history_entries(page);
            let action = entries
                .get(*index)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone());
            (action, None)
        }
        HistoryActionOp::OpenAuthor { mid } => {
            (Action::Go(Route::new("space", json!({ "mid": mid }))), None)
        }
        HistoryActionOp::RemoveItem { index, id } => {
            let entries = sorted_history_entries(page);
            let action = find_video_by_id_or_index(&entries, *index, id.as_deref())
                .map_or(Action::None, resolve_video_remove);
            (action, None)
        }
        HistoryActionOp::OpenItemMenu { index, anchor } => {
            let entries = sorted_history_entries(page);
            let action = entries.get(*index).map_or(Action::None, |&v| {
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
        WatchLaterActionOp::OpenCleanMenu { anchor } => {
            let raw_items = list(&page.extra["items"]);
            let total = raw_items.len();
            let watched = raw_items.iter().filter(|i| i["watched"] == true).count();
            let menu = build_watch_later_clean_menu(total, watched);
            let action = if menu.is_empty() {
                Action::None
            } else {
                Action::Menu(menu)
            };
            (action, *anchor)
        }
        WatchLaterActionOp::OpenItem { index } => {
            let entries = activity_entries(page);
            let action = entries
                .get(*index)
                .filter(|v| !v.unavailable)
                .map_or(Action::None, |v| v.row.open.clone());
            (action, None)
        }
        WatchLaterActionOp::OpenAuthor { mid } => {
            (Action::Go(Route::new("space", json!({ "mid": mid }))), None)
        }
        WatchLaterActionOp::RemoveItem { index, id } => {
            let entries = activity_entries(page);
            let action = find_video_by_id_or_index(&entries, *index, id.as_deref())
                .map_or(Action::None, resolve_video_remove);
            (action, None)
        }
        WatchLaterActionOp::OpenItemMenu { index, anchor } => {
            let entries = activity_entries(page);
            let action = entries.get(*index).map_or(Action::None, |&v| {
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
    fn favorites_gate_and_pgc_notice_follow_auth_state() {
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
            true,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(cloud["mode"], "cloud");
        assert_eq!(cloud["gate"]["icon"], "cloud");
        assert_eq!(cloud["gate"]["buttonLabel"], "去登录");

        let pgc = favorites_projection(
            &vm,
            &Route::new("favorites", json!({ "tab": "pgc" })),
            &page,
            false,
            false,
            true,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(pgc["mode"], "pgc");
        assert!(pgc["gate"].is_null());
        assert_eq!(pgc["pgc"]["notice"]["actionKind"], "login");
        assert_eq!(pgc["pgc"]["kindTabs"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn history_projection_and_actions_cover_cloud_paused_and_buckets() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();
        let now_sec = chrono::Utc::now().timestamp() as u64;
        let mut page = Page::default();
        page.activity.push(crate::library::ActivityBinding {
            open: Action::Go(Route::new("detail", json!({ "videoId": "BV1HIST00001" }))),
            remove: [Button::new(
                "删除记录",
                Action::Run("history.cloudRemove", json!({ "kid": "1" })),
            )],
        });
        page.extra = json!({
            "paused": true,
            "items": [
                {
                    "bvid": "BV1HIST00001",
                    "videoId": "BV1HIST00001",
                    "title": "现场回顾",
                    "authorName": "音乐现场",
                    "authorId": 10001,
                    "durationMs": 180000,
                    "positionMs": 60000,
                    "watchedAt": now_sec,
                    "coverUrl": "http://127.0.0.1:18080/media/0123456789abcdef0123456789abcdef"
                }
            ]
        });
        let route = Route::new("history", json!({ "tab": "cloud", "business": "archive" }));
        let proj = history_projection(&vm, &route, &page, false, false, false, 0.0, &mut media);
        assert_eq!(proj["cloud"], true);
        assert_eq!(proj["paused"], true);
        assert_eq!(proj["hasCloudMenu"], true);
        assert_eq!(proj["activeBusiness"], "archive");
        let items = proj["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["dateBucket"], 0);
        assert_eq!(items[0]["mediaKey"], "BV1HIST00001");
        assert!(items[0]["coverAsset"].as_str().unwrap().starts_with("m:"));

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
        let (menu, _) = resolve_history_action(
            &HistoryActionOp::OpenCloudMenu {
                anchor: Some([10., 20., 44., 44.]),
            },
            &vm,
            &mut menus,
            &route,
            &page,
            true,
        );
        assert!(matches!(menu, Action::Menu(ref items) if items.len() == 2));
    }

    #[test]
    fn watch_later_projection_handles_unavailable_items_and_clean_menu() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();
        let mut page = Page::default();
        page.extra = json!({
            "items": [
                {
                    "bvid": "BV1LATER0001",
                    "videoId": "BV1LATER0001",
                    "title": "正常视频",
                    "authorName": "作者",
                    "authorId": 42,
                    "durationMs": 90000,
                    "watched": true,
                    "playCount": 12000
                },
                {
                    "bvid": "BV1LATER0002",
                    "videoId": "BV1LATER0002",
                    "title": "已失效视频",
                    "invalid": true,
                    "durationMs": 0
                }
            ]
        });
        let route = Route::root("later");
        let proj = watch_later_projection(&vm, &route, &page, false, false, true, false, 0.0, &mut media);
        assert_eq!(proj["totalCount"], 2);
        assert_eq!(proj["watchedCount"], 1);
        assert_eq!(proj["allLabel"], "全部 2");
        assert_eq!(proj["unfinishedLabel"], "未看完 1");
        assert_eq!(proj["hasCleanMenu"], true);
        let items = proj["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["unavailable"], false);
        assert_eq!(items[0]["statusText"], "已看完");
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
    }

    #[test]
    fn favorites_remove_video_and_picker_toggle_resolve_by_stable_id_after_index_drift() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();

        // Local favorites: originally [BV1ALPHA (0), BV1BETA (1)]; after reorder/insert it becomes
        // [BV1GAMMA (0), BV1BETA (1), BV1ALPHA (2)].
        let mut page = Page::default();
        page.folders.nodes.push(FolderHit {
            title: "默认收藏夹".into(),
            meta: "3 个视频".into(),
            image: String::new(),
            open: Action::Go(Route::new("favorites", json!({ "folderId": "root" }))),
            buttons: vec![],
            source: 0,
            private: false,
        });
        for (source, vid) in ["BV1GAMMA", "BV1BETA", "BV1ALPHA"].into_iter().enumerate() {
            page.folders.videos.push(FolderHit {
                title: format!("视频 {vid}"),
                meta: String::new(),
                image: String::new(),
                open: Action::Go(Route::new("detail", json!({ "videoId": vid }))),
                buttons: vec![Button::new(
                    "移除",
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
            "favorites": { "id": "root", "name": "默认收藏夹", "children": [] },
            "favoriteVideos": [
                { "videoId": "BV1GAMMA", "title": "视频 BV1GAMMA", "durationMs": 1000 },
                { "videoId": "BV1BETA", "title": "视频 BV1BETA", "durationMs": 1000 },
                { "videoId": "BV1ALPHA", "title": "视频 BV1ALPHA", "durationMs": 1000 },
            ]
        });
        let local_route = Route::new("favorites", json!({ "folderId": "root" }));

        // Stale index=0 carrying stable id="BV1ALPHA" must remove BV1ALPHA (now at index 2),
        // NOT BV1GAMMA (which drifted into index 0)!
        let (act, _) = resolve_favorites_action(
            &FavoritesActionOp::RemoveVideo {
                index: 0,
                id: Some("BV1ALPHA".into()),
            },
            &vm,
            &mut menus,
            &local_route,
            &page,
            false,
            true,
        );
        assert_eq!(
            act,
            Action::Run(
                "favorite.removeVideo",
                json!({ "folderId": "root", "videoId": "BV1ALPHA" }),
            )
        );

        // Non-existent stable id MUST return Action::None and never delete BV1GAMMA at index 0.
        let (missing, _) = resolve_favorites_action(
            &FavoritesActionOp::RemoveVideo {
                index: 0,
                id: Some("BV1DELETED".into()),
            },
            &vm,
            &mut menus,
            &local_route,
            &page,
            false,
            true,
        );
        assert_eq!(missing, Action::None);

        // Cloud organize picker: target folder "2002" shifted from index 0 -> index 1.
        let mut picker_page = Page::default();
        picker_page.folders.nodes = vec![
            FolderHit {
                title: "新收藏夹".into(),
                meta: "1 个视频".into(),
                image: String::new(),
                open: Action::None,
                buttons: vec![Button::new(
                    "复制",
                    Action::Run(
                        "cloudFavorites.copyResources",
                        json!({ "srcFolderId": 1000, "targetFolderId": 2001, "aids": [77] }),
                    ),
                )],
                source: 0,
                private: false,
            },
            FolderHit {
                title: "目标收藏夹".into(),
                meta: "5 个视频".into(),
                image: String::new(),
                open: Action::None,
                buttons: vec![Button::new(
                    "复制",
                    Action::Run(
                        "cloudFavorites.copyResources",
                        json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
                    ),
                )],
                source: 1,
                private: false,
            },
        ];
        picker_page.extra = json!({
            "folders": [
                { "id": 2001, "title": "新收藏夹" },
                { "id": 2002, "title": "目标收藏夹" },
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
            true,
            false,
            0.0,
            &mut media,
        );
        assert_eq!(proj["picker"]["rows"][0]["id"], "2001");
        assert_eq!(proj["picker"]["rows"][1]["id"], "2002");

        let (copy_target, _) = resolve_favorites_action(
            &FavoritesActionOp::PickerToggle {
                index: 0,
                id: Some("2002".into()),
            },
            &vm,
            &mut menus,
            &picker_route,
            &picker_page,
            false,
            true,
        );
        assert_eq!(
            copy_target,
            Action::Run(
                "cloudFavorites.copyResources",
                json!({ "srcFolderId": 1000, "targetFolderId": 2002, "aids": [77] }),
            )
        );
        let (missing_folder, _) = resolve_favorites_action(
            &FavoritesActionOp::PickerToggle {
                index: 0,
                id: Some("9999".into()),
            },
            &vm,
            &mut menus,
            &picker_route,
            &picker_page,
            false,
            true,
        );
        assert_eq!(missing_folder, Action::None);
    }

    #[test]
    fn history_and_watch_later_remove_item_match_projected_id_across_index_drift() {
        let vm = test_program();
        let mut media = MediaImageStore::new();
        let mut menus = CardMenus::default();
        let now_sec = chrono::Utc::now().timestamp() as u64;

        // History cloud list with a regular video + a live entry identified by `kid`.
        let mut hist_page = Page::default();
        hist_page.activity = vec![
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1NEW0001" }))),
                remove: [Button::new(
                    "删除",
                    Action::Run("history.cloudRemove", json!({ "kid": "archive_new" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("live", json!({ "roomId": 8842 }))),
                remove: [Button::new(
                    "删除",
                    Action::Run("history.cloudRemove", json!({ "kid": "live_8842" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1OLD0002" }))),
                remove: [Button::new(
                    "删除",
                    Action::Run("history.cloudRemove", json!({ "kid": "archive_old" })),
                )],
            },
        ];
        hist_page.extra = json!({
            "items": [
                {
                    "bvid": "BV1NEW0001",
                    "videoId": "BV1NEW0001",
                    "title": "新历史",
                    "watchedAt": now_sec,
                    "_library": { "order": 30, "visible": true }
                },
                {
                    "business": "live",
                    "kid": "live_8842",
                    "roomId": 8842,
                    "title": "直播间历史",
                    "watchedAt": now_sec - 10,
                    "_library": { "order": 20, "visible": true }
                },
                {
                    "bvid": "BV1OLD0002",
                    "videoId": "BV1OLD0002",
                    "title": "旧历史",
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

        // Stale index=0 with id="BV1OLD0002" removes archive_old (index 2), NOT archive_new!
        let (rm_old, _) = resolve_history_action(
            &HistoryActionOp::RemoveItem {
                index: 0,
                id: Some("BV1OLD0002".into()),
            },
            &vm,
            &mut menus,
            &hist_route,
            &hist_page,
            true,
        );
        assert_eq!(
            rm_old,
            Action::Run("history.cloudRemove", json!({ "kid": "archive_old" }))
        );

        // Live history entry removes cleanly by its projected `live_8842` id.
        let (rm_live, _) = resolve_history_action(
            &HistoryActionOp::RemoveItem {
                index: 0,
                id: Some("live_8842".into()),
            },
            &vm,
            &mut menus,
            &hist_route,
            &hist_page,
            true,
        );
        assert_eq!(
            rm_live,
            Action::Run("history.cloudRemove", json!({ "kid": "live_8842" }))
        );

        // Missing id returns Action::None without touching index 0.
        let (rm_missing, _) = resolve_history_action(
            &HistoryActionOp::RemoveItem {
                index: 0,
                id: Some("BV1GONE".into()),
            },
            &vm,
            &mut menus,
            &hist_route,
            &hist_page,
            true,
        );
        assert_eq!(rm_missing, Action::None);

        // WatchLater: stale index=0 with id="BV1LATER_B" hits item B after A was inserted at 0.
        let mut later_page = Page::default();
        later_page.activity = vec![
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1LATER_A" }))),
                remove: [Button::new(
                    "移除",
                    Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_A" })),
                )],
            },
            crate::library::ActivityBinding {
                open: Action::Go(Route::new("detail", json!({ "videoId": "BV1LATER_B" }))),
                remove: [Button::new(
                    "移除",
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
        let (rm_b, _) = resolve_watch_later_action(
            &WatchLaterActionOp::RemoveItem {
                index: 0,
                id: Some("BV1LATER_B".into()),
            },
            &vm,
            &mut menus,
            &later_route,
            &later_page,
            true,
        );
        assert_eq!(
            rm_b,
            Action::Run("watchLater.remove", json!({ "videoId": "BV1LATER_B" }))
        );
        let (rm_none, _) = resolve_watch_later_action(
            &WatchLaterActionOp::RemoveItem {
                index: 0,
                id: Some("BV1LATER_MISSING".into()),
            },
            &vm,
            &mut menus,
            &later_route,
            &later_page,
            true,
        );
        assert_eq!(rm_none, Action::None);
    }
}
