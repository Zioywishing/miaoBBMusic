use super::*;
use crate::chrome;
use std::rc::Rc;

const HORIZONTAL_RAILS: &[&str] = &[
    "home.categories",
    "ranking.boards",
    "space.tabs",
    "space.order",
    "live.tabs",
    "live.areas",
    "live.subAreas",
    "favorites.folders",
    "local-folders",
    "favorites.timeline",
    "search.sort",
    "search.duration",
    "search.pubtime",
    "search.tid",
    "search.userOrder",
    "search.userType",
    "following.ups",
];

const SHARED_HEADER_KEYS: &[&str] = &[
    "profile",
    "areas",
    "folders",
    "weeklyIssues",
    "weeklyName",
    "unread",
    "inboxUser",
    "favorites",
    "favoriteVideos",
    "showHomeCategories",
    "category",
    "showSearchDiscovery",
    "query",
    "tab",
];

fn num(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .unwrap_or_default()
}

fn search_tab_id(params: &Value) -> &'static str {
    match s(&params["tab"]) {
        "user" | "users" => "user",
        "bangumi" => "bangumi",
        "ft" => "ft",
        "live" => "live",
        _ => "video",
    }
}

pub(super) fn tab_cache_key(route: &Route) -> Option<String> {
    let p = &route.params;
    match route.name {
        "me" => Some("me".into()),
        "home" if num(&p["page"]) <= 1 => {
            let cat = p["category"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("rcmd");
            Some(format!("home:{cat}"))
        }
        "ranking" if num(&p["page"]) <= 1 => {
            let board = p["board"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("popular");
            Some(format!("ranking:{board}:{}", num(&p["weeklyNumber"])))
        }
        "live" if p["roomId"].is_null() && num(&p["page"]) <= 1 => {
            let tab = p["tab"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("popular");
            Some(format!(
                "live:{tab}:{}:{}",
                num(&p["parentAreaId"]),
                num(&p["areaId"])
            ))
        }
        "space" if num(&p["page"]) <= 1 && p["offset"].is_null() => {
            let tab = p["tab"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("videos");
            let order = p["order"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("pubdate");
            Some(format!(
                "space:{}:{}:{tab}:{order}:{}",
                num(&p["mid"]),
                p["standalone"] == true,
                s(&p["keyword"])
            ))
        }
        "favorites"
            if num(&p["page"]) <= 1 && s(&p["pick"]).is_empty() && num(&p["srcFolderId"]) == 0 =>
        {
            match s(&p["tab"]) {
                "" | "local" => Some("favorites:local".into()),
                "timeline" => Some(format!(
                    "favorites:timeline:{}",
                    num(&p["timelineType"]).max(1)
                )),
                "cloud" => Some(format!(
                    "favorites:cloud:{}:{}:{}:{}",
                    num(&p["folderId"]),
                    s(&p["order"]),
                    s(&p["keyword"]),
                    p["readOnly"] == true
                )),
                "pgc" => Some(format!(
                    "favorites:pgc:{}:{}",
                    num(&p["followType"]).max(1),
                    num(&p["followStatus"])
                )),
                _ => None,
            }
        }
        "later" => {
            let unwatched = p["pending"] == true || s(&p["filter"]) == "unwatched";
            (!unwatched).then(|| "later:full".into())
        }
        "downloads" => {
            let tab = s(&p["tab"]);
            (tab.is_empty() || tab == "all").then(|| "downloads:full".into())
        }
        "history" if num(&p["page"]) <= 1 && p["max"].is_null() => match s(&p["tab"]) {
            "" | "local" => {
                let kw = s(&p["keyword"]);
                let q = s(&p["query"]);
                (kw.is_empty() && q.is_empty()).then(|| "history:local".into())
            }
            "cloud" => {
                let biz = p["business"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .unwrap_or("all");
                Some(format!("history:cloud:{biz}:{}", s(&p["keyword"])))
            }
            _ => None,
        },
        "messages" if p["cursorId"].is_null() => {
            let tab = p["tab"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("reply");
            Some(format!("messages:{tab}"))
        }
        "search" if !s(&p["query"]).is_empty() && num(&p["page"]) <= 1 && p["cursor"].is_null() => {
            Some(format!(
                "search:{}:{}:{}:{}:{}:{}:{}",
                s(&p["query"]),
                search_tab_id(p),
                s(&p["order"]),
                num(&p["duration"]),
                s(&p["pubtimeRange"]),
                num(&p["tid"]),
                num(&p["userType"])
            ))
        }
        "comments" if num(&p["page"]) <= 1 && p["next"].is_null() && p["offset"].is_null() => {
            let sort = p["sort"]
                .as_str()
                .filter(|v| !v.is_empty())
                .unwrap_or("hot");
            Some(format!(
                "comments:{}:{}:{}:{}:{sort}",
                s(&p["oidStr"]),
                s(&p["videoId"]),
                num(&p["replyType"]),
                num(&p["root"])
            ))
        }
        _ => None,
    }
}

#[derive(Default)]
pub(super) struct TabCache {
    entries: Vec<(String, Rc<Page>, Offsets)>,
}

impl TabCache {
    const MAX: usize = 24;

    pub(super) fn get(&mut self, key: &str) -> Option<(Rc<Page>, Offsets)> {
        let idx = self.entries.iter().position(|(k, _, _)| k == key)?;
        let entry = self.entries.remove(idx);
        let result = (entry.1.clone(), entry.2.clone());
        self.entries.push(entry);
        Some(result)
    }

    pub(super) fn insert(&mut self, key: String, page: Rc<Page>, offsets: Offsets) {
        self.entries.retain(|(k, _, _)| k != &key);
        self.entries.push((key, page, offsets));
        if self.entries.len() > Self::MAX {
            self.entries.remove(0);
        }
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(super) fn invalidate_prefix(&mut self, prefix: &str) {
        self.entries
            .retain(|(k, _, _)| k != prefix && !k.starts_with(&format!("{prefix}:")));
    }

    pub(super) fn invalidate_where(&mut self, mut pred: impl FnMut(&str) -> bool) {
        self.entries.retain(|(k, _, _)| !pred(k));
    }

    pub(super) fn for_each_page_mut(&mut self, mut f: impl FnMut(&str, &mut Page)) {
        for (k, page, _) in &mut self.entries {
            f(k, Rc::make_mut(page));
        }
    }
}

fn changes_page(old: &Route, new: &Route) -> bool {
    if crate::social_ui::is_drawer(old) != crate::social_ui::is_drawer(new) {
        return true;
    }
    let library = |r: &Route| matches!(r.name, "favorites" | "later");
    if old.name != new.name {
        return !(library(old) && library(new));
    }
    let (a, b) = (&old.params, &new.params);
    let plugin_id = |p: &Value| {
        p["id"]
            .as_str()
            .or_else(|| p["pluginId"].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    match new.name {
        "favorites" => a["folderId"].is_null() != b["folderId"].is_null(),
        "settings" => a["section"] != b["section"],
        "search" => {
            a["query"].as_str().unwrap_or_default().is_empty()
                != b["query"].as_str().unwrap_or_default().is_empty()
        }
        "detail" => a["videoId"] != b["videoId"],
        "live" => a["roomId"] != b["roomId"],
        "space" => a["mid"] != b["mid"] || a["standalone"] != b["standalone"],
        "comments" => {
            a["root"] != b["root"] || a["oidStr"] != b["oidStr"] || a["videoId"] != b["videoId"]
        }
        "plugin" => plugin_id(a) != plugin_id(b),
        "collection" => a["id"] != b["id"] || a["mid"] != b["mid"],
        "dynamic" => a["dynamicId"] != b["dynamicId"],
        _ => false,
    }
}
pub(super) struct Screen {
    pub route: Route,
    pub page: std::rc::Rc<Page>,
    pub offsets: Offsets,
    pub stale: bool,
}
impl Screen {
    pub fn edit(&mut self) -> &mut Page {
        std::rc::Rc::make_mut(&mut self.page)
    }

    fn matches_feed(&self, route: &Route, settings: &Value) -> bool {
        if self.route.name != "home" || route.name != "home" || self.stale {
            return false;
        }
        let category = route.params["category"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("rcmd");
        self.page.extra["category"] == category
            && self.page.extra["showHomeCategories"] == (settings["showHomeCategories"] == true)
            && self
                .page
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Grid(cards) if !cards.is_empty()))
    }

    pub fn new(route: Route) -> Self {
        Self {
            route,
            page: Default::default(),
            offsets: Offsets::new(),
            stale: true,
        }
    }
}
#[derive(Clone)]
pub(super) enum Modal {
    Input(String, Action),
    Confirm(String, Action),
    Menu(Vec<Button>, (f32, f32)),
    Drawer(String),
    Update(update::UpdateDialog),
}
impl Modal {
    pub(super) fn split(&self, full: bool, w: f32, live: bool) -> bool {
        full && w >= 960.
            && matches!(self, Self::Drawer(tab) if !crate::drawer::live_selector(live, tab))
    }
}
pub(super) enum OptimisticRollback {
    CommentLike {
        payload: Value,
        prev_liked: bool,
    },
    DynamicLike {
        dyn_id: String,
        prev_liked: bool,
    },
    VideoLike {
        video_id: String,
        prev_liked: bool,
    },
    Follow {
        mid: String,
        prev_following: bool,
    },
    PgcFollow {
        season_id: u64,
        prev_following: bool,
    },
    PgcFollowStatus {
        season_id: u64,
        prev_status: Value,
    },
}

pub(super) enum Event {
    Loaded(u64, crate::model::Result<Page>, bool),
    Extra(u64, u64, crate::model::Result<Value>),
    DynamicExtra(u64, u64, crate::model::Result<Value>),
    FocusComment(u64, crate::model::Result<Value>),
    Chapters(u64, crate::model::Result<Value>),
    Posted(u64, Value),
    Mutated(u64, &'static str, crate::model::Result<String>),
    Scenes(u64, u64, &'static str, crate::model::Result<Value>),
    Tile(u64, u64, Value, Value),
    LaterButton(u64, u64, Value, usize, Button),
    TrackSaved(crate::model::Result<Value>),
    DownloadOptions(u64, u64, crate::model::Result<Value>),
    Snapshot(u64, u64, Value),
    Replies(u64, bool, crate::model::Result<Value>),
    Emotes(u64, crate::model::Result<Value>),
    Portal(u64, crate::model::Result<Value>),
    Unread(u64, crate::model::Result<Value>),
    Suggested(u64, String, Value),
    UpdateChecked(u64, Result<crate::updater::CheckOutcome, String>),
    UpdateProgress(u64, u64, u64),
    UpdateDownloaded(u64, Result<PathBuf, String>),
    #[cfg(target_os = "android")]
    ScreenshotSaved(PathBuf, crate::model::Result<()>),
}
fn library_route(name: &str) -> bool {
    matches!(
        name,
        "favorites"
            | "me"
            | "history"
            | "later"
            | "messages"
            | "downloads"
            | "login"
            | "settings"
            | "plugins"
            | "plugin"
    )
}
async fn fetch(host: &Host, route: &Route) -> crate::model::Result<Page> {
    if library_route(route.name) {
        library::load(host, route).await
    } else {
        catalog::load(host, route).await
    }
}
fn append_page(page: &mut Page, mut more: Page) {
    let previous = page.next.take();
    if previous != more.next {
        page.next = more.next.take()
    }
    for key in ["items", "dynamics"] {
        if let Some(items) = more.extra[key].as_array()
            && let Some(old) = page.extra[key].as_array_mut()
        {
            old.extend(items.iter().cloned())
        }
    }
    if let Some(mut comments) = more.extra.get_mut("comments").map(Value::take) {
        if let Some(old) = page.extra["comments"]["items"].as_array_mut()
            && let Some(new) = comments["items"].as_array_mut()
        {
            old.append(new);
            *new = std::mem::take(old);
        }
        page.extra["comments"] = comments;
    }
    for key in ["isEnd", "hasMore", "next"] {
        if let Some(value) = more.extra.get(key) {
            page.extra[key] = value.clone()
        }
    }
    let mut merged = false;
    if let Some(Block::Grid(existing)) =
        page.blocks.iter_mut().find(|b| matches!(b, Block::Grid(_)))
    {
        for b in &mut more.blocks {
            if let Block::Grid(fresh) = b {
                let mut keys = existing
                    .iter()
                    .map(|c| media_key(c).to_owned())
                    .filter(|k| !k.is_empty())
                    .collect::<std::collections::HashSet<_>>();
                existing.extend(
                    fresh.drain(..).filter(|c| {
                        media_key(c).is_empty() || keys.insert(media_key(c).to_owned())
                    }),
                );
                merged = true;
            }
        }
    }
    let pager = |block: &Block| matches!(block,Block::Buttons(v) if v.iter().any(|b|b.label=="下一页"||b.label=="上一页"));
    page.blocks.retain(|b| !pager(b));
    for b in more.blocks {
        if pager(&b)
            || matches!(&b, Block::Row { .. })
            || matches!(&b,Block::Buttons(v) if v.iter().any(|b|matches!(b.action,Action::Run("dynamic.like",_))))
            || !merged && matches!(b, Block::Grid(_) | Block::Text(_) | Block::Hero(_))
        {
            page.blocks.push(b)
        }
    }
}
impl App {
    pub(super) fn load(&mut self, retain: bool) {
        self.load_with_hints(retain, false);
    }

    fn load_with_hints(&mut self, retain: bool, reuse_shared: bool) {
        let mut route = self.screen.route.clone();
        if route.name == "player" {
            route = self
                .media
                .route
                .clone()
                .unwrap_or_else(|| Route::root("home"));
        }
        if reuse_shared {
            let old = &self.screen.page.extra;
            match route.name {
                "space"
                    if old["profile"].is_object()
                        && num(&old["profile"]["mid"]) == num(&route.params["mid"]) =>
                {
                    route.params["_profile"] = old["profile"].clone();
                }
                "live"
                    if route.params["roomId"].is_null()
                        && route.params["tab"] != "followed"
                        && old["areas"].is_array() =>
                {
                    route.params["_areas"] = old["areas"].clone();
                }
                "ranking"
                    if route.params["board"] == "weekly" && old["weeklyIssues"].is_array() =>
                {
                    route.params["_weeklyIssues"] = old["weeklyIssues"].clone();
                }
                "favorites"
                    if route.params["tab"] == "cloud"
                        && num(&route.params["folderId"]) > 0
                        && s(&route.params["pick"]).is_empty()
                        && num(&route.params["srcFolderId"]) == 0
                        && old["folders"].is_array() =>
                {
                    route.params["_keepFolders"] = json!(true);
                    if let Some(folder) = old["folders"]
                        .as_array()
                        .and_then(|arr| arr.iter().find(|f| f["id"] == route.params["folderId"]))
                    {
                        let subscribed = folder["ownership"] == "collected";
                        if route.params["readOnly"].is_null() {
                            route.params["readOnly"] = json!(subscribed);
                        }
                        if route.params["subscribed"].is_null() {
                            route.params["subscribed"] = json!(subscribed);
                        }
                    }
                }
                "messages" if route.params["cursorId"].is_null() && old["unread"].is_object() => {
                    route.params["unread"] = old["unread"].clone();
                }
                "detail" if old["supplemented"] == true => {
                    route.params["_keepSupplement"] = json!(true);
                }
                "search" if route.params["_skipHistory"].is_null() => {
                    route.params["_skipHistory"] = json!(true);
                }
                _ => {}
            }
        }
        self.cancel_requests();
        if route.name == "following" {
            self.ensure_portal(false);
        }
        if route.name == "messages" {
            self.inbox.load_epoch = self.inbox.epoch;
            if self.inbox.counts.is_object() && self.screen.stale {
                self.screen.edit().extra["unread"] = self.inbox.counts.clone();
            }
        }
        if self.load_extension_page(&route) {
            self.invalidate();
            return;
        }
        self.fetching = true;
        self.loading = !retain;
        self.error = None;
        self.refresh = None;
        self.retry = None;
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        let revision = self.media.track_revision;
        let fetch_snapshot = std::mem::take(&mut self.need_snapshot)
            || (route.name == "home"
                && self.settings["showHomeCategories"] == true
                && !s(&route.params["category"]).is_empty());
        self.request = Some(
            self.runtime
                .spawn(async move {
                    let page = fetch(&host, &route).await;
                    let _ = send.send(Event::Loaded(id, page, false));
                    if fetch_snapshot
                        && let Ok(v) = call(&host, "app.getCoreSnapshot", json!({})).await
                    {
                        let _ = send.send(Event::Snapshot(id, revision, v));
                    }
                })
                .abort_handle(),
        );
    }
    pub(super) fn append(&mut self) {
        if self.fetching || self.appending {
            return;
        }
        let Some(route) = self.screen.page.next.clone() else {
            return;
        };
        self.appending = true;
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        self.request = Some(
            self.runtime
                .spawn(async move {
                    let _ = send.send(Event::Loaded(id, fetch(&host, &route).await, true));
                })
                .abort_handle(),
        );
    }
    pub(super) fn cancel_requests(&mut self) {
        self.fills = 0;
        self.generation += 1;
        for task in [&mut self.request, &mut self.extras] {
            if let Some(handle) = task.take() {
                handle.abort()
            }
        }
        self.appending = false;
        self.fetching = false;
        self.loading = false;
        self.error = None;
        self.refresh = None;
    }
    fn supplement(&mut self) {
        self.request_extra(false, None)
    }
    pub(super) fn refresh_comments(&mut self) {
        self.request_extra(true, None)
    }
    pub(super) fn fetch_comment_page(&mut self, next: Value, offset: Value) {
        if self.extras.is_some() {
            return;
        }
        self.screen.edit().extra["commentsMoreError"] = Value::Null;
        self.request_extra(true, Some((next, offset)));
        self.invalidate();
    }
    fn request_extra(&mut self, comments_only: bool, cursor: Option<(Value, Value)>) {
        let is_dynamic = self.screen.route.name == "dynamic";
        if is_dynamic {
            if !self.screen.page.extra["article"].is_object() {
                return;
            }
        } else if self.screen.page.extra["detail"].is_null() {
            return;
        }
        if let Some(task) = self.extras.take() {
            task.abort()
        }
        let (host, tx, id, route, extra) = (
            self.host.clone(),
            self.tx.clone(),
            self.generation,
            self.screen.route.clone(),
            self.screen.page.extra.clone(),
        );
        let mut route = route;
        if let Some((next, offset)) = cursor {
            route.params["commentNext"] = next;
            route.params["commentOffset"] = offset;
        }
        if comments_only {
            route.params["_refreshComments"] = json!(true);
        }
        self.discussion.supplement += 1;
        let serial = self.discussion.supplement;
        self.extras = Some(
            self.runtime
                .spawn(async move {
                    if is_dynamic {
                        let _ = tx.send(Event::DynamicExtra(
                            id,
                            serial,
                            catalog::dynamic_supplement(&host, &route, &extra).await,
                        ));
                    } else {
                        let _ = tx.send(Event::Extra(
                            id,
                            serial,
                            catalog::detail_supplement(&host, &route, &extra).await,
                        ));
                    }
                })
                .abort_handle(),
        );
    }
    pub(super) fn fetch_chapters(&mut self) {
        let extra = &self.screen.page.extra;
        if extra["detail"].is_null() || self.settings["showVideoChapters"] != true {
            return;
        }
        let bvid = extra["detail"]["bvid"]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| s(&extra["videoId"]));
        let payload = json!({
            "videoId": bvid,
            "partId": extra["partId"],
            "aid": extra["detail"]["aid"],
        });
        let (host, tx, id) = (self.host.clone(), self.tx.clone(), self.generation);
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Chapters(
                id,
                call(&host, "video.chapters", payload).await,
            ));
        });
    }
    pub(super) fn receive(&mut self, engine: &mut UiEngine, event: Event) {
        match event {
            Event::Loaded(id, result, append) if id == self.generation => {
                let initial = self.loading;
                let part_switch = std::mem::take(&mut self.detail_part_switch);
                self.loading = false;
                self.appending = false;
                self.fetching = false;
                match result {
                    Ok(mut page) => {
                        let name = self.screen.route.name;
                        self.refresh = page
                            .refresh_ms
                            .map(|ms| crate::motion::now() + Duration::from_millis(ms.max(250)));
                        if append {
                            append_page(self.screen.edit(), page);
                        } else {
                            if name == "login"
                                && page.extra["auth"]["status"] == "authenticated"
                                && (page.extra["qrCompleted"] == true
                                    || self.screen.page.extra["auth"]["status"] == "waiting")
                            {
                                self.scene.clear_text();
                                crate::tile_menu::changed(&self.host, "auth.logout", &Value::Null);
                                for old in &mut self.stack {
                                    old.stale = true
                                }
                                self.tab_cache.clear();
                                self.reset_account_views();
                                self.auth = page.extra["auth"].clone();
                                self.need_snapshot = true;
                                self.navigate(engine, Route::root("search"), true);
                                return;
                            }
                            if name == "search"
                                && self.screen.route.params["literal"] != true
                                && crate::search_ui::is_jump(s(&self.screen.route.params["query"]))
                                && let Some(Block::Row {
                                    action: Action::Go(r),
                                    ..
                                }) = page.blocks.iter().find(|b| matches!(b, Block::Row { .. }))
                            {
                                self.navigate(engine, r.clone(), false);
                                return;
                            }
                            // Sync auth/settings already fetched inside the route without an extra IPC.
                            if page.extra["auth"].is_object()
                                && page.extra["settings"].is_object()
                                && !self.media.track_saving
                            {
                                if self.auth != page.extra["auth"] {
                                    self.auth = page.extra["auth"].clone();
                                }
                                if self.settings != page.extra["settings"] {
                                    self.settings = page.extra["settings"].clone();
                                    self.tracks.apply_settings(&self.settings);
                                }
                            }
                            let mut carried_supplement = false;
                            let mut part_changed = part_switch;
                            if matches!(name, "detail" | "player")
                                && self.screen.page.extra["supplemented"] == true
                                && !self.screen.page.extra["videoId"].is_null()
                                && self.screen.page.extra["videoId"] == page.extra["videoId"]
                            {
                                let old = &self.screen.page.extra;
                                part_changed |= old["partId"] != page.extra["partId"];
                                for key in [
                                    "comments",
                                    "commentsError",
                                    "commentsMoreError",
                                    "commentSort",
                                    "related",
                                    "relatedError",
                                    "tags",
                                    "tagsError",
                                    "supplemented",
                                    "relationLoaded",
                                    "_relationDirty",
                                ] {
                                    if !old[key].is_null() {
                                        page.extra[key] = old[key].clone();
                                    }
                                }
                                if old["detail"]["relation"].is_object()
                                    && !page.extra["detail"]["relation"].is_object()
                                {
                                    page.extra["detail"]["relation"] =
                                        old["detail"]["relation"].clone();
                                }
                                if !part_changed {
                                    for key in ["chapters", "chaptersError"] {
                                        if !old[key].is_null() {
                                            page.extra[key] = old[key].clone();
                                        }
                                    }
                                }
                                carried_supplement = true;
                            }
                            if name == "favorites"
                                && page.extra["folders"].is_null()
                                && self.screen.page.extra["folders"].is_array()
                            {
                                page.extra["folders"] = self.screen.page.extra["folders"].clone();
                            }
                            self.screen.page = page.into();
                            self.screen.stale = false;
                            if let Some(key) = tab_cache_key(&self.screen.route)
                                && !matches!(name, "downloads" | "messages")
                            {
                                self.tab_cache.insert(
                                    key,
                                    self.screen.page.clone(),
                                    self.scene.offsets(),
                                );
                            }
                            if name == "messages" {
                                self.inbox_loaded();
                            }
                            if matches!(name, "detail" | "player") {
                                if (initial || part_changed)
                                    && let Some(Block::Hero(card)) = self.screen.page.blocks.first()
                                {
                                    let a = card.action.clone();
                                    if !self.media.same(&a) {
                                        self.start_media(engine, a);
                                    } else if self.screen.route.params["startMs"].as_u64().is_some()
                                        && let Action::Play { start_ms, .. } = a
                                    {
                                        // Use the same duration check as a fresh start.
                                        self.player.seek(start_ms);
                                    }
                                }
                                if self.in_stage() {
                                    self.queue.context(&self.screen.page.extra);
                                }
                                if !carried_supplement {
                                    self.supplement()
                                } else if part_changed {
                                    self.fetch_chapters();
                                }
                                self.ensure_focus_comment();
                            }
                            if name == "dynamic" {
                                self.supplement();
                                self.ensure_focus_comment();
                            }
                            if name == "comments" {
                                self.ensure_focus_comment();
                            }
                            if name == "live"
                                && initial
                                && self.screen.route.params["roomId"].as_u64().is_some()
                                && let Some(Block::Hero(card)) = self.screen.page.blocks.first()
                            {
                                let card_action = card.action.clone();
                                let card_title = card.title.clone();
                                let card_cover = card.cover.clone();
                                let room_id = num(&self.screen.page.extra["room"]["roomId"]);
                                let short_id = num(&self.screen.page.extra["room"]["shortId"]);
                                let same_live = matches!(
                                    &self.media.current,
                                    Some(Action::Live { room_id: cur, .. })
                                        if *cur == room_id || (short_id > 0 && *cur == short_id)
                                );
                                if matches!(card_action, Action::Live { .. }) {
                                    if same_live {
                                        self.media.title = card_title;
                                        self.media.cover = card_cover;
                                        self.media.current = Some(card_action);
                                        if let Some(route) = &mut self.media.route
                                            && room_id > 0
                                        {
                                            route.params["roomId"] = json!(room_id);
                                        }
                                    } else {
                                        self.start_media(engine, card_action);
                                    }
                                } else if same_live {
                                    self.stop_media();
                                }
                            }
                        }
                    }
                    Err(error) => {
                        self.retry = Some(if append {
                            run("ui.append")
                        } else {
                            Action::Refresh
                        });
                        if initial {
                            self.screen.page = Page {
                                blocks: vec![Block::Text(error.clone())],
                                ..Default::default()
                            }
                            .into();
                        }
                        self.error = Some(error);
                    }
                }
                self.invalidate()
            }
            Event::Chapters(id, result) if id == self.generation => {
                if let Ok(data) = result
                    && data["chapters"].is_array()
                    && matches!(self.screen.route.name, "detail" | "player")
                {
                    self.screen.edit().extra["chapters"] = data["chapters"].clone();
                    self.invalidate();
                }
            }
            Event::Replies(id, append, result) => self.replies_received(id, append, result),
            Event::FocusComment(id, result) => self.focus_comment_received(id, result),
            Event::Emotes(id, result) => self.emotes_received(id, result),
            Event::Posted(id, comment) => {
                if id == self.generation
                    && (self.discussion.sending
                        || matches!(
                            self.screen.route.name,
                            "detail" | "player" | "dynamic" | "comments"
                        ))
                {
                    self.discussion.receipt = Some(comment);
                }
                self.receive(
                    engine,
                    Event::Mutated(id, "comments.post", Ok("评论已发送".into())),
                );
            }
            Event::Extra(id, serial, result)
                if id == self.generation && serial == self.discussion.supplement =>
            {
                self.extras = None;
                match result {
                    Ok(extra) => {
                        catalog::apply_detail_supplement(self.screen.edit(), extra);
                        if self.in_stage() {
                            self.queue.context(&self.screen.page.extra)
                        }
                        self.ensure_focus_comment();
                    }
                    Err(e) => self.notify(e),
                }
                self.invalidate()
            }
            Event::DynamicExtra(id, serial, result)
                if id == self.generation && serial == self.discussion.supplement =>
            {
                self.extras = None;
                match result {
                    Ok(extra) => {
                        catalog::apply_dynamic_supplement(self.screen.edit(), extra);
                        self.ensure_focus_comment();
                    }
                    Err(e) => self.notify(e),
                }
                self.invalidate()
            }
            Event::Scenes(id, job, key, result)
                if id == self.generation && job == self.media.scene_job =>
            {
                self.receive_scene(engine, key, result);
            }
            Event::LaterButton(id, menu_id, auth, index, button)
                if id == self.generation && menu_id == self.menu_id && auth == self.auth =>
            {
                if let Some(Modal::Menu(items, _)) = &mut self.modal
                    && let Some(target) = items.get_mut(index)
                    && matches!(target.action, Action::None)
                {
                    *target = button;
                    self.invalidate();
                }
            }
            Event::Tile(id, menu_id, item, state)
                if id == self.generation
                    && menu_id == self.menu_id
                    && item["auth"] == self.auth =>
            {
                if let Some(Modal::Menu(items, _)) = &mut self.modal {
                    let next = crate::tile_menu::buttons(&item, Some(&state));
                    if *items != next {
                        *items = next;
                        self.invalidate()
                    }
                }
            }
            Event::DownloadOptions(id, job, result)
                if id == self.generation && job == self.media.download_job =>
            {
                self.media.downloads = match result {
                    Ok(items) => json!({"downloadCandidates":items}),
                    Err(e) => json!({"downloadError":e}),
                };
                if matches!(&self.modal,Some(Modal::Drawer(s)) if s=="download") {
                    self.invalidate()
                }
            }
            Event::TrackSaved(result) => {
                self.media.track_saving = false;
                self.media.track_revision += 1;
                match result {
                    Ok(settings) => {
                        for k in ["danmaku", "subtitlePreferredLan"] {
                            if let Some(v) = settings.get(k) {
                                self.settings[k] = v.clone()
                            }
                        }
                        if self.media.track_pending.is_null() {
                            self.tracks.apply_settings(&self.settings);
                        }
                    }
                    Err(e) => self.notify(format!("保存播放设置失败，{e}")),
                }
                self.flush_track_settings();
                self.invalidate()
            }
            #[cfg(target_os = "android")]
            Event::ScreenshotSaved(path, result) => match result {
                Ok(()) => self.save_document(path),
                Err(e) => {
                    let _ = std::fs::remove_file(path);
                    self.notify(e);
                }
            },
            Event::Snapshot(id, revision, mut v) if id == self.generation => {
                if revision != self.media.track_revision || self.media.track_saving {
                    for k in ["danmaku", "subtitlePreferredLan"] {
                        v["settings"][k] = self.settings[k].clone();
                    }
                } else {
                    self.tracks.apply_settings(&v["settings"])
                }
                if self.auth["user"]["id"] != v["auth"]["user"]["id"]
                    || self.auth["status"] != v["auth"]["status"]
                {
                    self.tab_cache.clear();
                    self.reset_account_views();
                    self.scene.clear_text();
                    crate::tile_menu::changed(&self.host, "auth.logout", &Value::Null);
                    for old in &mut self.stack {
                        old.stale = true
                    }
                }
                if v["settings"]["enableMiniPlayer"] == false
                    && self.media.playing()
                    && !self.in_stage()
                    && self.screen.route.name != "plugin"
                {
                    self.stop_media()
                }
                if self.settings != v["settings"] || self.auth != v["auth"] {
                    let queue_changed = self.settings["enablePlayQueue"]
                        != v["settings"]["enablePlayQueue"]
                        || self.settings["restoreQueueOnLaunch"]
                            != v["settings"]["restoreQueueOnLaunch"];
                    if v["settings"]["enablePlayQueue"] != true
                        || v["settings"]["restoreQueueOnLaunch"] == false
                    {
                        self.media.dormant_dismissed = false
                    }
                    self.settings = v["settings"].clone();
                    self.auth = v["auth"].clone();
                    if queue_changed {
                        let _ = self.queue.handle("queue.refresh", Value::Null, 0);
                    }
                    self.invalidate()
                }
            }
            Event::Portal(epoch, data) if epoch == self.following.epoch => {
                self.following.loading = false;
                if let Ok(portal) = data {
                    self.following.portal = portal;
                } else if self.screen.route.name == "following" {
                    self.notify("关注列表加载失败，点按关注可重试");
                }
                if self.screen.route.name == "following" {
                    self.invalidate();
                }
            }
            Event::Unread(epoch, counts) if epoch == self.inbox.epoch => {
                self.received_counts(counts);
            }
            Event::Suggested(id, term, v)
                if id == self.generation
                    && self.modal.is_none()
                    && self.editor.active
                    && !self.editor.composing
                    && self.editor.text == term =>
            {
                self.screen.route.params["_suggestions"] = v;
                self.invalidate();
            }
            Event::UpdateChecked(id, result) => self.handle_update_checked(id, result),
            Event::UpdateProgress(id, downloaded, total) => {
                self.handle_update_progress(id, downloaded, total)
            }
            Event::UpdateDownloaded(id, result) => self.handle_update_downloaded(id, result),
            Event::Mutated(id, method, result) => {
                let prev = self.mutation.take();
                let rollback = self.optimistic.take();
                self.invalidate();
                if self.platform.uses_native_document_picker()
                    && self.processed_document(
                        method,
                        result.as_ref().map(|_| ()).map_err(Clone::clone),
                    )
                {
                    return;
                }
                match result {
                    Ok(msg) => {
                        let was_optimistic = rollback.is_some();
                        if method == "cache.clear" {
                            self.images.clear_persistent_memory();
                        }
                        if let Some((_, payload)) = prev.as_ref() {
                            crate::tile_menu::changed(&self.host, method, payload)
                        }
                        if let Some(("blocklist.addUp", payload)) = prev.as_ref()
                            && let Some(mid) = payload.get("mid")
                        {
                            let author = s(&payload["name"]);
                            let message = if author.is_empty() {
                                msg
                            } else {
                                format!("已屏蔽 UP 主「{author}」")
                            };
                            self.offer(
                                message,
                                "撤回",
                                Action::Run("blocklist.removeUp", json!({"mid":mid})),
                                5000,
                            );
                        } else {
                            self.notify(msg);
                        }
                        let changes_following = method.starts_with("blocklist.")
                            || method == "video.interact"
                                && prev.as_ref().is_some_and(|(_, v)| {
                                    matches!(s(&v["action"]), "follow" | "unfollow")
                                });
                        if changes_following {
                            self.following.clear();
                        }
                        if method == "dynamic.like"
                            && !was_optimistic
                            && let Some((_, payload)) = prev.as_ref()
                        {
                            let dyn_id = s(&payload["dynamicId"]);
                            let like = payload["like"] == true;
                            if !dyn_id.is_empty() {
                                self.apply_dynamic_like(dyn_id, like);
                            }
                        }
                        // Domain-scoped invalidation for stack & TabCache.
                        self.invalidate_mutation_domain(
                            method,
                            prev.as_ref().map(|(_, p)| p),
                            changes_following,
                        );
                        if id != self.generation {
                            return;
                        }
                        match method {
                            "comments.like" => {
                                if !was_optimistic
                                    && let Some((_, payload)) = prev
                                {
                                    self.apply_comment_like(&payload, payload["liked"] == true);
                                }
                            }
                            "comments.delete" | "comments.post"
                                if matches!(
                                    self.screen.route.name,
                                    "detail" | "player" | "dynamic" | "comments"
                                ) =>
                            {
                                if let Some((_, payload)) = prev {
                                    self.comment_changed(method, &payload);
                                }
                            }
                            "dynamic.like"
                                if matches!(
                                    self.screen.route.name,
                                    "following" | "space" | "dynamic"
                                ) => {}
                            "video.interact" => {
                                if let Some((_, payload)) = prev.as_ref() {
                                    let act = s(&payload["action"]);
                                    if matches!(act, "follow" | "unfollow") {
                                        if !was_optimistic {
                                            let mid = resolve_follow_mid(
                                                payload,
                                                &self.screen.page.extra,
                                            );
                                            if !mid.is_empty() {
                                                self.apply_follow(&mid, act == "follow");
                                            }
                                        }
                                        if !matches!(
                                            self.screen.route.name,
                                            "detail" | "player" | "space" | "live" | "dynamic"
                                                | "search"
                                        ) {
                                            self.load(true);
                                        }
                                    } else if matches!(self.screen.route.name, "detail" | "player")
                                        && self.screen.page.extra["detail"].is_object()
                                    {
                                        if !(was_optimistic && matches!(act, "like" | "unlike")) {
                                            patch_detail_mutation(
                                                self.screen.edit(),
                                                method,
                                                payload,
                                            );
                                        }
                                    } else {
                                        self.load(true);
                                    }
                                }
                            }
                            "pgc.follow"
                            | "pgc.updateFollowStatus"
                            | "pgc.followStatusUpdate" => {
                                if let Some((_, payload)) = prev.as_ref() {
                                    let handled = if matches!(
                                        self.screen.route.name,
                                        "detail" | "player"
                                    ) && self.screen.page.extra["detail"].is_object()
                                    {
                                        if !was_optimistic {
                                            patch_detail_mutation(
                                                self.screen.edit(),
                                                method,
                                                payload,
                                            );
                                        }
                                        true
                                    } else if self.screen.route.name == "favorites"
                                        && self.screen.route.params["tab"] == "pgc"
                                    {
                                        if was_optimistic && method != "pgc.follow" {
                                            true
                                        } else {
                                            patch_favorites_pgc_mutation(
                                                self.screen.edit(),
                                                method,
                                                payload,
                                            )
                                        }
                                    } else {
                                        false
                                    };
                                    if !handled {
                                        self.load(true);
                                    }
                                }
                            }
                            "watchLater.add" | "watchLater.remove" => {
                                if matches!(self.screen.route.name, "detail" | "player")
                                    && self.screen.page.extra["detail"].is_object()
                                {
                                    let in_later = method == "watchLater.add";
                                    let page = self.screen.edit();
                                    page.extra["detail"]["relation"]["watchLater"] =
                                        json!(in_later);
                                    page.extra["watchLater"] = json!(in_later);
                                    page.extra["_relationDirty"] = json!(true);
                                } else if method == "watchLater.remove"
                                    && self.screen.route.name == "later"
                                    && let Some((_, payload)) = prev.as_ref()
                                    && patch_later_remove(self.screen.edit(), payload)
                                {
                                    self.tab_cache.invalidate_prefix("later");
                                } else if matches!(self.screen.route.name, "later" | "favorites") {
                                    self.load(true);
                                }
                            }
                            "history.remove" | "history.cloudRemove"
                                if self.screen.route.name == "history" =>
                            {
                                let patched = prev.as_ref().is_some_and(|(_, payload)| {
                                    patch_history_remove(self.screen.edit(), payload)
                                });
                                if !patched {
                                    self.load(true);
                                }
                            }
                            "favorite.removeVideo"
                                if self.screen.route.name == "favorites"
                                    && matches!(
                                        s(&self.screen.route.params["tab"]),
                                        "" | "local"
                                    )
                                    && s(&self.screen.route.params["pick"]).is_empty() =>
                            {
                                let patched = prev.as_ref().is_some_and(|(_, payload)| {
                                    patch_local_favorite_remove(self.screen.edit(), payload)
                                });
                                if !patched {
                                    self.load(true);
                                }
                            }
                            "cloudFavorites.deal"
                                if self.screen.route.name == "favorites"
                                    && self.screen.route.params["tab"] == "cloud"
                                    && s(&self.screen.route.params["pick"]).is_empty() =>
                            {
                                let route_params = self.screen.route.params.clone();
                                let patched = prev.as_ref().is_some_and(|(_, payload)| {
                                    patch_cloud_favorite_remove(
                                        self.screen.edit(),
                                        &route_params,
                                        payload,
                                    )
                                });
                                if !patched {
                                    self.load(true);
                                }
                            }
                            "search.history.remove" if self.screen.route.name == "search" => {
                                let patched = prev.as_ref().is_some_and(|(_, payload)| {
                                    patch_search_history_remove(self.screen.edit(), payload)
                                });
                                if !patched {
                                    self.load(true);
                                }
                            }
                            "blocklist.removeKeyword" | "blocklist.removeUp"
                                if matches!(self.screen.route.name, "settings" | "space") =>
                            {
                                let route_name = self.screen.route.name;
                                let patched = prev.as_ref().is_some_and(|(_, payload)| {
                                    patch_blocklist_remove(
                                        self.screen.edit(),
                                        route_name,
                                        method,
                                        payload,
                                    )
                                });
                                if !patched {
                                    self.load(true);
                                }
                            }
                            "danmaku.send" | "player.downloadBatch" | "downloads.start" => {
                                self.close_modal(true);
                            }
                            "live.sendDanmaku" => {
                                if let Some((_, payload)) = prev.as_ref() {
                                    self.live_chat.sent(&self.auth, payload)
                                }
                            }
                            "auth.logout" => {
                                self.scene.clear_text();
                                self.stack.clear();
                                self.auth = Value::Null;
                                self.tab_cache.clear();
                                self.reset_account_views();
                                self.need_snapshot = true;
                                self.navigate(engine, Route::root("login"), true)
                            }
                            "favorite.applySelection" => {
                                if !self.back(engine) {
                                    self.load(true)
                                }
                            }
                            _ => {
                                if method == "settings.update" {
                                    self.need_snapshot = true;
                                    self.screen.route.params["qualityMenu"] = Value::Null;
                                    let _ = self.queue.handle("queue.refresh", Value::Null, 0);
                                }
                                if method == "blocklist.addKeyword" {
                                    self.screen.route.params["draftPattern"] = Value::Null;
                                }
                                if method == "library.importJson" {
                                    self.need_snapshot = true;
                                }
                                self.load(true)
                            }
                        }
                    }
                    Err(e) => {
                        if let Some(rb) = rollback {
                            self.rollback_optimistic(rb);
                            self.notify(format!("操作失败，已恢复：{e}"));
                            return;
                        }
                        if method == "comments.post"
                            && self.discussion.sending
                            && id == self.generation
                        {
                            self.discussion.sending = false;
                            self.discussion.failed = true;
                            self.notify(e);
                            return;
                        }
                        if method == "favorite.applySelection" {
                            for old in &mut self.stack {
                                old.stale = true
                            }
                        }
                        if id == self.generation {
                            if let Some((m, p)) = prev {
                                self.modal =
                                    Some(Modal::Confirm(format!("{e}。重试？"), Action::Run(m, p)))
                            }
                        } else {
                            self.notify(e)
                        }
                    }
                }
            }
            _ => {}
        }
    }
    /// One gate for push, replace and pop. A filter change within a page and a
    /// second navigation during a flight must not record either partly drawn tree.
    fn begin_change(&mut self, next: &Route) -> bool {
        let now = crate::motion::now();
        let changed = changes_page(&self.screen.route, next);
        let gallery = self.screen.route.name == "image" || next.name == "image";
        if !gallery && discussion_scope(&self.screen.route) != discussion_scope(next) {
            self.discussion.leave()
        }
        if !changed {
            return false;
        }
        self.following.transition.stop();
        self.search_flight = None;
        let interrupted = self.previous.is_some()
            || self.media.transition.is_some()
            || self
                .last_leave
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(120));
        self.last_leave = Some(now);
        let animate = !self.reduced && (!interrupted || gallery);
        let leaving_idle_search = self.screen.route.name == "search"
            && s(&self.screen.route.params["query"]).is_empty()
            && (next.name != "search" || !s(&next.params["query"]).is_empty());
        if animate && leaving_idle_search {
            self.leaving_search_bg = self.search_background.take();
            self.leaving_search_overlay = if chrome::primary(next) {
                self.scene
                    .search_rect
                    .map(|rect| render::LeavingSearchOverlay {
                        page: self.screen.page.clone(),
                        rect,
                    })
            } else {
                None
            };
        } else {
            self.leaving_search_bg = None;
            self.leaving_search_overlay = None;
            if next.name != "search" || !s(&next.params["query"]).is_empty() {
                self.search_background = None;
            }
        }
        self.media.transition = None;
        self.animation = None;
        self.previous = None;
        self.leaving_dialog = None;
        self.outgoing = None;
        if animate
            && self.screen.route.name == "search"
            && (next.name == "search" || chrome::primary(next))
        {
            self.search_flight = self.scene.search_rect.map(render::SearchFlight::new);
        }
        animate
    }
    pub fn navigate(&mut self, engine: &mut UiEngine, mut route: Route, replace: bool) {
        // Recognize a Home tab re-tap even during loading or after a refresh
        // has added pagination parameters to the current route.
        let home_tab = self.screen.route.name == "home" && route == Route::root("home");
        if route.name == "following" && route.params["feedType"].is_null() {
            route.params["feedType"] = json!("video");
        }
        if replace && self.switch_following(engine, &route) {
            return;
        }
        if route.name == "live"
            && route.params["roomId"].is_null()
            && route.params["tab"].is_null()
            && self.auth["status"] == "authenticated"
        {
            route.params["tab"] = json!("followed")
        }
        if route.name == "home"
            && route.params["category"].is_null()
            && self.settings["showHomeCategories"] == true
        {
            route.params["category"] = self.settings["lastFeedCategory"].clone()
        }
        if route.name == "player" {
            if let Some(mut r) = self.media.route.clone() {
                // Dock the current session. Its original start is not a new seek.
                if let Some(params) = r.params.as_object_mut() {
                    params.remove("startMs");
                }
                self.navigate(engine, r, false);
                return;
            }
            if self.queue.dormant_item().is_some() {
                self.media_action(engine, "queue.current", Value::Null);
                return;
            }
        }
        if replace && self.try_in_page_replace(engine, &route) {
            return;
        }
        if !replace
            && (home_tab
                || self.screen.route == route
                || (route.params["freshIdx"].is_null()
                    && route.params["page"].is_null()
                    && self.screen.matches_feed(&route, &self.settings)))
            && matches!(route.name, "home" | "following" | "search")
        {
            if self.scene.scroll(engine, "page", |s| {
                s.jump_to([0., 0.])?;
                Ok(())
            }) {
                self.moved()
            } else if route.name == "search" {
                self.focus_search()
            } else if route.name == "following" {
                self.refresh_page()
            }
            return;
        }
        let _ = self.scene.feedback(engine, None, 1.);
        let current_offsets = self.scene.offsets();
        self.save_following_cache(&current_offsets);
        if self.screen.route.name == "me"
            && !self.screen.stale
            && !self.loading
            && self.error.is_none()
        {
            self.tab_cache.insert(
                "me".into(),
                self.screen.page.clone(),
                current_offsets.clone(),
            );
        }
        let changes_view = self.begin_change(&route);
        if route.name == "image" && self.screen.route.name != "image" {
            let anchor = self.scene.thumbnail_bounds(
                engine,
                s(&route.params["url"]),
                Rect::from_wh(self.w, self.h),
                self.mouse,
            );
            self.scene.viewer.open(anchor, changes_view);
        }
        self.return_page = None;
        let mut new = Screen::new(route);
        // Seed `profile` when opening a `space` relations drawer from the same
        // UP's space so the drawer header never flashes "UP 主的社交关系".
        if new.route.name == "space"
            && self.screen.route.name == "space"
            && new.route.params["mid"] == self.screen.route.params["mid"]
            && self.screen.page.extra["profile"].is_object()
        {
            Rc::make_mut(&mut new.page).extra["profile"] =
                self.screen.page.extra["profile"].clone();
        }
        // Like Vue's ensureLoaded, switching primary tabs restores the last
        // successful bucket for home, following, and me.
        if !replace
            && new.route.name == "home"
            && new.route.params["freshIdx"].is_null()
            && new.route.params["page"].is_null()
            && let Some(saved) = self
                .stack
                .iter()
                .rev()
                .find(|s| s.matches_feed(&new.route, &self.settings))
        {
            new.page = saved.page.clone();
            new.offsets = saved.offsets.clone();
            new.route = saved.route.clone();
            new.stale = false;
        } else if !replace && new.route.name == "following" {
            if let Some((page, offsets)) = self.restore_following_cache(&new.route) {
                new.page = page;
                new.offsets = offsets;
                new.stale = false;
            }
        } else if !replace && new.route.name == "me" {
            if let Some((page, offsets)) = self.tab_cache.get("me") {
                new.page = page;
                new.offsets = offsets;
                new.stale = false;
            }
        }
        if new.route.name == "detail" {
            let id = s(&new.route.params["videoId"]);
            let viewport = self.page_viewport();
            if let Some(hit) = self.scene.visible_media(engine, id, viewport) {
                let anchor = hit.anchor;
                let mut hero = hit.card;
                hero.action = Action::Play {
                    video_id: id.into(),
                    part_id: String::new(),
                    title: hero.title.clone(),
                    cover: hero.cover.clone(),
                    start_ms: 0,
                };
                std::rc::Rc::make_mut(&mut new.page)
                    .blocks
                    .push(Block::Hero(hero));
                if changes_view && let Some(img) = hit.image {
                    let snapshot = self.prepared_page.take().zip(self.retained).map(
                        |((mut page, _), (palette, _))| {
                            let c = page.canvas();
                            c.scale((self.dpr, self.dpr));
                            anchor.erase(c, palette.bg, self.dpr);
                            page.image_snapshot()
                        },
                    );
                    if self.screen.route.name == "home"
                        && self.w > 750.
                        && !replace
                        && let Some(image) = snapshot.as_ref()
                        && let Some((p, _)) = self.retained
                    {
                        self.return_page = Some(cover::ReturnPage {
                            page: std::rc::Rc::downgrade(&self.screen.page),
                            anchor,
                            image: image.clone(),
                            background: p.bg,
                        });
                    }
                    self.media.expand(
                        id.to_owned(),
                        anchor,
                        img,
                        media::CoverSource::Card {
                            decor: hit.decor,
                            scale: hit.scale,
                            snapshot,
                        },
                    )
                }
            }
        }
        if self.in_stage()
            && self.settings["enableMiniPlayer"] == false
            && !crate::social_ui::is_drawer(&new.route)
            && !matches!(new.route.name, "detail" | "player" | "plugin")
        {
            self.stop_media()
        }
        let opening_search = new.route.name == "search"
            && s(&new.route.params["query"]).is_empty()
            && chrome::primary(&self.screen.route);
        if (changes_view || opening_search) && !crate::social_ui::is_drawer(&new.route) {
            let ready = self.prepared_page.as_mut().and_then(|(_, pic)| pic.take());
            self.freeze_page(engine);
            if opening_search {
                self.search_background = ready
                    .map(|pic| (pic, true))
                    .or_else(|| self.outgoing.clone().map(|pic| (pic, false)));
                if changes_view {
                    let button = self.navigation.dock(self.w, self.h, self.safe, true).search;
                    self.search_flight = Some(render::SearchFlight::new(button));
                } else {
                    self.outgoing = None;
                }
            }
        }
        self.screen.offsets = self.scene.offsets();
        let old = std::mem::replace(&mut self.screen, new);
        self.previous = changes_view.then(|| (old.route.clone(), crate::motion::now()));
        if !replace {
            self.stack.push(old);
            if self.stack.len() > 32 {
                self.stack.remove(0);
            }
        }
        self.reset_input(engine);
        if self.screen.route.name == "search" && s(&self.screen.route.params["query"]).is_empty() {
            self.focus_search();
        }
        self.offsets = Some(self.screen.offsets.clone());
        if self.screen.stale {
            self.load(false);
        } else {
            self.cancel_requests();
            self.retry = None;
            self.invalidate();
        }
        if self.screen.route.name == "live"
            && let Some(room_id) = self.screen.route.params["roomId"]
                .as_u64()
                .filter(|&id| id > 0)
        {
            let early = Action::Live {
                room_id,
                title: String::new(),
                cover: String::new(),
            };
            if !self.media.same(&early) {
                self.start_media(engine, early);
            }
        }
    }
    pub(super) fn back(&mut self, engine: &mut UiEngine) -> bool {
        if matches!(&self.modal, Some(Modal::Drawer(t)) if t == "extension") {
            self.media_action(engine, "player.more", json!("plugins"));
            return true;
        }
        if self.modal.is_some() {
            self.dismiss();
            return true;
        }
        if self.editor.active {
            self.blur();
            return true;
        }
        if self.pip {
            self.set_pip(false);
            return true;
        }
        if self.fullscreen() {
            if self.media.locked {
                self.media.show();
                self.invalidate();
                return true;
            }
            self.set_fullscreen(false);
            return true;
        }
        if self.screen.route.name != "image" && self.discussion.thread.is_some() {
            self.thread_back();
            return true;
        }
        let Some(prev) = self.stack.pop() else {
            return false;
        };
        // Only a pop back to the origin of this exact cover can reverse.
        // Other interruptions still go through the normal navigation veto.
        let id = s(&self.screen.route.params["videoId"]).to_owned();
        let reversing = !self.reduced
            && !prev.stale
            && self
                .previous
                .as_ref()
                .is_some_and(|(route, _)| *route == prev.route)
            && matches!(&self.media.transition,
                Some(media::Transition::Cover { key, source: media::CoverSource::Card { .. }, .. })
                    if key == &id);
        let resume = if reversing && let Some(animation) = self.animation.as_mut() {
            animation.interrupt_cover(engine, &mut self.scene)
        } else {
            None
        };
        let changes_view = self.begin_change(&prev.route) || resume.is_some();
        if self.screen.route.name == "image" {
            let anchor = self.scene.thumbnail_bounds(
                engine,
                s(&self.screen.route.params["url"]),
                Rect::from_wh(self.w, self.h),
                self.mouse,
            );
            self.scene.viewer.close(anchor, changes_view);
        }
        if !changes_view || prev.stale || prev.route.name != "home" {
            self.return_page = None;
        }
        let on_stage = self.in_stage();
        let stop = on_stage && self.settings["enableMiniPlayer"] == false;
        let live =
            on_stage && !stop && self.player.status.video_ready && !self.player.status.paused;
        // A detail page can have a poster before autoplay, with autoplay
        // disabled, or while a different part is playing in the mini bar.
        let cover = if changes_view
            && !id.is_empty()
            && matches!(self.screen.route.name, "detail" | "player")
        {
            let viewport = self.page_viewport();
            let hero = self.scene.visible_media(engine, &id, viewport);
            let poster = if resume.is_some() {
                self.media.poster.clone()
            } else {
                hero.as_ref()
                    .and_then(|hit| hit.image.clone())
                    .or_else(|| on_stage.then(|| self.media.poster.clone()).flatten())
            };
            hero.map(|hit| hit.anchor)
                .or_else(|| self.media.stage.map(CoverAnchor::stage))
                .zip(poster)
        } else {
            None
        };
        let closing_dialog = changes_view && crate::social_ui::is_drawer(&self.screen.route);
        if changes_view {
            if !closing_dialog {
                self.freeze_page(engine);
            }
            self.previous = Some((self.screen.route.clone(), crate::motion::now()));
        }
        if stop {
            self.stop_media()
        }
        if let Some((anchor, img)) = cover {
            self.media
                .expand(id, anchor, img, media::CoverSource::Stage { live, resume });
        } else {
            self.return_page = None;
        }
        self.cancel_requests();
        let mut old = std::mem::replace(&mut self.screen, prev);
        if closing_dialog {
            old.offsets = self.scene.offsets();
            self.leaving_dialog = Some(old);
        }
        self.offsets = Some(self.screen.offsets.clone());
        self.reset_input(engine);
        self.invalidate();
        if self.screen.stale {
            self.load(!self.screen.page.blocks.is_empty())
        } else {
            self.refresh = self.screen.page.refresh_ms.map(|_| crate::motion::now());
            if self.screen.route.name == "detail" && self.screen.page.extra["supplemented"] != true
            {
                self.supplement()
            }
        }
        true
    }
    pub(super) fn refresh_page(&mut self) {
        self.images.retry_failed();
        self.need_snapshot = true;
        self.tab_cache.invalidate_prefix(self.screen.route.name);
        if self.screen.route.name == "following" {
            self.following.tabs.clear();
            self.ensure_portal(true);
        }
        if self.screen.route.name == "home" {
            let p = &mut self.screen.route.params;
            p["freshIdx"] = json!(p["freshIdx"].as_u64().unwrap_or(1) + 1);
            p["page"] = json!(1);
        }
        if matches!(self.screen.route.name, "home" | "ranking" | "search") {
            let mut pos = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
            pos.insert("page", [0., 0.]);
            self.offsets = Some(pos);
        }
        self.load(!self.screen.stale)
    }

    /// Evicts stale HTTP connection pools across NativeHost and Images on every
    /// OS network transition, and resumes stuck/errored loads once online.
    /// Initial/metered-only syncs update `NativeHost` conditions quietly without
    /// disrupting in-flight loads or playback.
    pub(super) fn on_network_changed(
        &mut self,
        available: bool,
        unmetered: bool,
        initial: bool,
    ) -> bool {
        if initial {
            self.host.sync_network_conditions(unmetered);
            return false;
        }
        self.host.on_network_changed(Some(unmetered));
        // Text fallbacks have no image slot to rescan after clearing failures.
        if self.images.failure_stamp() != 0 {
            self.invalidate();
        }
        self.images.on_network_changed();
        if !available {
            return false;
        }
        self.prepared_page = None;
        self.scan = true;
        self.dirty = true;

        if self.fetching {
            let retain = !self.loading;
            self.load(retain);
        } else if self.appending {
            if let Some(handle) = self.request.take() {
                handle.abort();
            }
            self.appending = false;
            self.append();
        } else if self.error.is_some() {
            match self.retry.clone() {
                Some(Action::Run("ui.append", _)) => {
                    self.error = None;
                    self.append();
                }
                Some(Action::Refresh) => {
                    self.load(!self.screen.stale);
                }
                _ => {}
            }
        }

        if self.extras.is_some() {
            self.supplement();
        }
        if self.following.loading {
            self.following.loading = false;
            self.ensure_portal(true);
        } else if self.screen.route.name == "following" && self.following.portal.is_null() {
            self.ensure_portal(false);
        }
        if self.player.on_network_changed(true) {
            self.invalidate();
        }
        self.live_chat.reconnect(&self.host, self.runtime.handle());
        true
    }
    pub(super) fn open_prompt(&mut self, modal: Modal) {
        if let Some(Modal::Drawer(section)) = &self.modal {
            let positions = self.offsets.clone().unwrap_or_else(|| self.scene.offsets());
            self.drawer_parent = Some((section.clone(), positions));
        }
        self.focus = None;
        self.modal = Some(modal);
        self.invalidate();
    }
    fn return_to_drawer(&mut self) {
        if let Some((section, offsets)) = self.drawer_parent.take()
            && self.media.playing()
        {
            self.modal = Some(Modal::Drawer(section));
            self.offsets = Some(offsets);
            self.media.show();
            self.popup.keep_sheet();
        }
    }
    /// Unified modal closing channel: restores `drawer_parent` without
    /// re-sliding the underlying drawer, or routes the closing modal through
    /// `popup.hide(old)` when animated.
    pub(super) fn close_modal(&mut self, animate: bool) {
        let Some(old) = self.modal.take() else {
            if !animate {
                self.popup.cancel();
            }
            return;
        };
        if matches!(old, Modal::Update(_)) {
            self.updater.abort_download();
        }
        if let Some((section, offsets)) = self.drawer_parent.take()
            && self.media.playing()
        {
            self.modal = Some(Modal::Drawer(section));
            self.offsets = Some(offsets);
            self.media.show();
            self.popup.keep_sheet();
            self.invalidate();
            return;
        }
        if animate && !self.reduced {
            self.popup.hide(old);
        } else {
            self.popup.cancel();
        }
        self.invalidate();
    }
    pub(super) fn dismiss(&mut self) {
        if self.discussion.composer.is_some() {
            if !self.discussion.sending {
                self.close_comment(true);
            }
            return;
        }
        self.close_input_session();
        self.suggest_at = None;
        self.close_modal(true);
        self.editor = Editor::from_route(&self.screen.route);
        self.focus = None;
        self.invalidate()
    }
    pub(super) fn mutate(&mut self, key: &'static str, payload: Value) {
        if let Some((active_key, _)) = &self.mutation {
            if self.optimistic.is_some() && *active_key == key {
                return;
            }
            self.notify("上一项操作正在保存，请稍候再试");
            return;
        }
        self.optimistic = self.apply_optimistic(key, &payload);
        self.mutation = Some((key, payload.clone()));
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        let lib = library_route(self.screen.route.name)
            || key.starts_with("settings.")
            || key.starts_with("favorite.")
            || key.starts_with("auth.");
        let post = key == "comments.post"
            && (self.discussion.sending
                || matches!(
                    self.screen.route.name,
                    "detail" | "player" | "dynamic" | "comments"
                ));
        self.runtime.spawn(async move {
            let res = if post {
                match call(&host, key, payload).await {
                    Ok(mut data) => {
                        let _ = send.send(Event::Posted(id, data["comment"].take()));
                        return;
                    }
                    Err(error) => Err(error),
                }
            } else if key == "player.downloadBatch" {
                crate::download_batch::start(&host, payload).await
            } else if key == "downloads.start" {
                crate::download_batch::start(&host, json!({"items":[payload]})).await
            } else if key == "danmaku.send" {
                call(&host, key, payload).await.map(|_| "弹幕已发送".into())
            } else if key == "live.sendDanmaku" {
                crate::live_chat::send(&host, payload).await
            } else if lib {
                library::run(&host, key, payload).await
            } else {
                catalog::run(&host, key, payload).await
            };
            let _ = send.send(Event::Mutated(id, key, res));
        });
    }
    pub fn dispatch(&mut self, engine: &mut UiEngine, action: Action) {
        if matches!(self.modal, Some(Modal::Menu(..)))
            && !matches!(action, Action::None | Action::Run("ui.dismiss", _))
        {
            if matches!(
                action,
                Action::Menu(_) | Action::Confirm(..) | Action::Input { .. }
            ) {
                // Immediately opening another modal; keep drawer_parent intact.
                let _ = self.modal.take();
                self.invalidate();
            } else {
                self.close_modal(true);
            }
        }
        match action {
            Action::Go(r) => self.navigate(engine, r, false),
            Action::Replace(r) => self.navigate(engine, r, true),
            Action::Back => {
                self.back(engine);
            }
            Action::Refresh => self.refresh_page(),
            Action::Menu(mut items) => {
                self.menu_id = self.menu_id.wrapping_add(1);
                for (index, button) in items.iter_mut().enumerate() {
                    if let Action::Run("ui.detailLater", value) = &button.action {
                        let mut item = value.clone();
                        item["auth"] = self.auth.clone();
                        *button = Button::new("正在查询稍后再看…", Action::None);
                        let (tx, host, id, menu) = (
                            self.tx.clone(),
                            self.host.clone(),
                            self.generation,
                            self.menu_id,
                        );
                        self.runtime.spawn(async move {
                            let next = crate::tile_menu::later_button(&host, &item).await;
                            let auth = item["auth"].take();
                            let _ = tx.send(Event::LaterButton(id, menu, auth, index, next));
                        });
                    }
                }
                self.focus = None;
                self.scene.scroll(engine, "action.menu", |s| {
                    s.jump_to([0., 0.])?;
                    Ok(())
                });
                self.open_prompt(Modal::Menu(items, self.mouse))
            }
            Action::Confirm(msg, action) => self.open_prompt(Modal::Confirm(msg, *action)),
            Action::Input {
                label,
                initial,
                submit,
            } => {
                if self.platform.uses_native_document_picker()
                    && self.pick_document(engine, &submit)
                {
                    self.return_to_drawer();
                    return;
                }
                self.close_input_session();
                self.suggest_at = None;
                self.editor = Editor::input(initial);
                self.open_prompt(Modal::Input(label, *submit))
            }
            a @ Action::Play { .. } | a @ Action::Live { .. } => self.start_media(engine, a),
            Action::Run(key, v) => match key {
                _ if key.starts_with("watch.") => self.watch_action(engine, key, v),
                _ if key.starts_with("extension.") => self.extension_action(engine, key, v),
                _ if key.starts_with("audioScenes.") => self.audio_scene(key, v),
                "player.downloadBatch" => self.mutate(key, v),
                "ui.loginHint" => self.offer(
                    "请先登录 B 站账号",
                    "去登录",
                    Action::Go(Route::root("login")),
                    3500,
                ),
                "ui.retrySystem" => {
                    if self.screen.route.name == "messages"
                        && self.screen.route.params["tab"] == "system"
                    {
                        self.refresh_page()
                    } else {
                        self.navigate(
                            engine,
                            Route::new("messages", json!({"tab":"system"})),
                            false,
                        )
                    }
                }
                "ui.notice" => {
                    if let Some(n) = self.notice.take() {
                        self.closing_notice = None;
                        self.scene.sync_notice(false);
                        self.invalidate();
                        if crate::motion::now() < n.expires {
                            self.dispatch(engine, n.action)
                        }
                    }
                }
                "ui.dismiss" => self.dismiss(),
                "ui.submit" => self.submit(engine),
                "ui.update.check" => self.check_update(),
                "ui.update.start" => self.start_update_action(),
                "ui.update.browser" => self.open_update_in_browser(),
                "ui.update.cancel" => self.close_modal(true),
                "ui.focus" => self.focus_search(),
                "ui.cancelSearch" => {
                    self.blur();
                    if !self.back(engine) {
                        self.navigate(engine, Route::root("home"), true);
                    }
                }
                "ui.clear" => {
                    self.navigate(engine, Route::root("search"), true);
                    self.focus_search()
                }
                "ui.append" => {
                    self.error = None;
                    self.append()
                }
                "ui.dismissSessionExpired" => {
                    self.dismissed_session = self.host.session_rejection();
                    self.settings["sessionExpired"] = json!(false);
                    self.invalidate()
                }
                "ui.params" | "ui.watch" => {
                    if v.get("commentSort").is_none()
                        && (v["commentNext"].is_number() || v["commentOffset"].is_string())
                    {
                        let data = &self.screen.page.extra["comments"];
                        if data["next"] == v["commentNext"]
                            && data["nextOffset"] == v["commentOffset"]
                        {
                            self.fetch_comment_page(
                                v["commentNext"].clone(),
                                v["commentOffset"].clone(),
                            );
                        }
                        return;
                    }
                    if v.get("commentSort").is_some() {
                        if v["commentSort"] == self.screen.route.params["commentSort"]
                            || v["commentSort"] == "hot"
                                && self.screen.route.params["commentSort"] != "time"
                        {
                            return;
                        }
                        let mut pos = self.scene.offsets();
                        pos.remove("watch.read.comments");
                        self.offsets = Some(pos);
                    }
                    if v.get("watchQueue").is_some() {
                        if v["watchQueue"] == "season"
                            && let Some(params) = self.screen.route.params.as_object_mut()
                        {
                            params.remove("watchSection");
                        }
                        self.scene.watch.inline_episode.reset();
                    }
                    if v.get("drawerQueueTab").is_some() {
                        self.scene.watch.drawer_episode.reset();
                    }
                    let comments = v.get("commentSort").is_some()
                        || v.get("commentOffset").is_some()
                        || v.get("commentNext").is_some();
                    merge(&mut self.screen.route.params, v);
                    self.invalidate();
                    if comments {
                        self.supplement()
                    }
                }
                "ui.copy" | "ui.openUrl" => {
                    let result = if key == "ui.copy" {
                        self.copy_text(s(&v["text"]))
                    } else {
                        self.platform.open_external_url(s(&v["url"]))
                    };
                    self.notify(match result {
                        Ok(()) => {
                            if key == "ui.copy" {
                                "已复制".into()
                            } else {
                                "已打开链接".into()
                            }
                        }
                        Err(e) => e,
                    })
                }
                "ui.tile" => {
                    let mut item = v;
                    item["auth"] = self.auth.clone();
                    item["enablePlayQueue"] = json!(self.settings["enablePlayQueue"] == true);
                    self.dispatch(engine, Action::Menu(crate::tile_menu::buttons(&item, None)));
                    let (tx, host, id, menu_id) = (
                        self.tx.clone(),
                        self.host.clone(),
                        self.generation,
                        self.menu_id,
                    );
                    self.runtime.spawn(async move {
                        let state = crate::tile_menu::state(&host, &item).await;
                        if !state.is_null() {
                            let _ = tx.send(Event::Tile(id, menu_id, item, state));
                        }
                    });
                }
                _ if key.starts_with("player.")
                    || key.starts_with("tracks.")
                    || key.starts_with("queue.")
                    || key.starts_with("ui.") =>
                {
                    self.media_action(engine, key, v)
                }
                _ => self.mutate(key, v),
            },
            Action::None => {}
        }
    }

    pub(super) fn copy_text(&mut self, text: &str) -> crate::model::Result<()> {
        if self.platform.platform_id() == "android" {
            self.platform
                .push_command(crate::platform::PlatformCommand::CopyText(text.to_owned()));
            let _ = self.platform.clipboard().write_text(text);
            Ok(())
        } else {
            self.platform
                .clipboard()
                .write_text(text)
                .map_err(|e| e.to_string())
        }
    }

    fn invalidate_mutation_domain(
        &mut self,
        method: &str,
        payload: Option<&Value>,
        changes_following: bool,
    ) {
        if method.starts_with("auth.") {
            self.tab_cache.clear();
            for old in &mut self.stack {
                old.stale = true;
            }
            return;
        }
        if method.starts_with("settings.") || matches!(method, "cache.clear" | "library.importJson")
        {
            self.tab_cache.clear();
            for old in &mut self.stack {
                if matches!(
                    old.route.name,
                    "settings" | "home" | "search" | "detail" | "favorites" | "history" | "me"
                ) {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("blocklist.") {
            self.tab_cache.invalidate_where(|k| {
                ["home", "ranking", "search", "space", "live", "comments"]
                    .iter()
                    .any(|p| k == *p || k.starts_with(&format!("{p}:")))
            });
            for old in &mut self.stack {
                if matches!(
                    old.route.name,
                    "home"
                        | "ranking"
                        | "search"
                        | "following"
                        | "space"
                        | "collection"
                        | "live"
                        | "comments"
                        | "settings"
                ) {
                    old.stale = true;
                }
            }
            return;
        }
        if method == "dynamic.like" {
            // Already patched in place across screen, following.tabs, stack & tab_cache.
            return;
        }
        if changes_following || method.starts_with("relation.") {
            self.tab_cache.invalidate_prefix("space");
            for old in &mut self.stack {
                if matches!(old.route.name, "following" | "space" | "groups" | "live") {
                    old.stale = true;
                }
            }
            return;
        }
        if method == "video.interact" {
            let vid = payload.map(|p| s(&p["videoId"])).unwrap_or("");
            self.tab_cache.invalidate_prefix("space");
            for old in &mut self.stack {
                if old.route.name == "space"
                    || (old.route.name == "detail"
                        && !vid.is_empty()
                        && s(&old.route.params["videoId"]) == vid)
                {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("favorite.") || method.starts_with("cloudFavorites.") {
            self.tab_cache.invalidate_prefix("favorites");
            for old in &mut self.stack {
                if matches!(old.route.name, "favorites" | "detail") {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("watchLater.") {
            self.tab_cache.invalidate_prefix("later");
            for old in &mut self.stack {
                if old.route.name == "later" {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("history.") {
            self.tab_cache.invalidate_prefix("history");
            self.tab_cache.invalidate_prefix("me");
            for old in &mut self.stack {
                if matches!(old.route.name, "history" | "me") {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("downloads.") || method == "player.downloadBatch" {
            self.tab_cache.invalidate_prefix("downloads");
            for old in &mut self.stack {
                if old.route.name == "downloads" {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("pgc.") {
            self.tab_cache
                .invalidate_where(|k| k.starts_with("favorites:pgc"));
            for old in &mut self.stack {
                if old.route.name == "favorites" && old.route.params["tab"] == "pgc" {
                    old.stale = true;
                }
            }
            return;
        }
        if method == "comments.like" {
            // Already patched in place across screen, stack, discussion & tab_cache.
            return;
        }
        if method.starts_with("comments.") {
            self.tab_cache.invalidate_prefix("comments");
            for old in &mut self.stack {
                if matches!(old.route.name, "comments" | "messages") {
                    old.stale = true;
                }
            }
            return;
        }
        if method.starts_with("search.history.") {
            for old in &mut self.stack {
                if old.route.name == "search" {
                    old.stale = true;
                }
            }
        }
    }

    fn try_in_page_replace(&mut self, _engine: &mut UiEngine, route: &Route) -> bool {
        if self.screen.route.name != route.name {
            return false;
        }
        // Tier 1: pure local-filter routes (ZERO network fetch, ZERO page wipe).
        if !self.screen.stale && !self.fetching {
            match route.name {
                "later" if self.apply_local_later_filter(route) => return true,
                "favorites"
                    if s(&self.screen.route.params["tab"]) == "timeline"
                        && s(&route.params["tab"]) == "timeline"
                        && self.apply_local_timeline_date(route) =>
                {
                    return true;
                }
                "downloads" if self.apply_local_downloads_tab(route) => return true,
                "favorites"
                    if matches!(s(&self.screen.route.params["tab"]), "" | "local")
                        && matches!(s(&route.params["tab"]), "" | "local")
                        && self.apply_local_favorites_folder(route) =>
                {
                    return true;
                }
                "history"
                    if matches!(s(&self.screen.route.params["tab"]), "" | "local")
                        && matches!(s(&route.params["tab"]), "" | "local")
                        && self.apply_local_history_filter(route) =>
                {
                    return true;
                }
                _ => {}
            }
        }

        // Tier 2: Watch `detail` same-videoId `replace.detail` (partId / summary / download / quality / tags).
        if route.name == "detail"
            && self.screen.route.params["videoId"] == route.params["videoId"]
            && !self.screen.page.extra["detail"].is_null()
        {
            self.detail_part_switch = self.screen.route.params["partId"] != route.params["partId"];
            let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
            self.screen.route = route.clone();
            self.offsets = Some(offsets);
            self.focus = None;
            self.hover = None;
            self.retry = None;
            self.load_with_hints(true, true);
            return true;
        }

        // Tier 3: Cached / shared-header in-page switches.
        if !self.is_cached_in_page_switch(route) {
            return false;
        }
        let current_offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        if !self.screen.stale
            && !self.loading
            && !self.fetching
            && self.error.is_none()
            && let Some(old_key) = tab_cache_key(&self.screen.route)
        {
            self.tab_cache
                .insert(old_key, self.screen.page.clone(), current_offsets.clone());
        }
        let preserved_rails: Vec<(&'static str, [f32; 2])> = HORIZONTAL_RAILS
            .iter()
            .filter_map(|&k| current_offsets.get(k).copied().map(|v| (k, v)))
            .collect();

        let new_key = tab_cache_key(route);
        self.focus = None;
        self.hover = None;
        self.retry = None;
        self.error = None;
        if let Some(key) = new_key.as_deref()
            && let Some((page, mut offsets)) = self.tab_cache.get(key)
        {
            for (k, v) in preserved_rails {
                offsets.insert(k, v);
            }
            self.screen.route = route.clone();
            self.screen.page = page;
            self.screen.stale = false;
            self.offsets = Some(offsets);
            self.cancel_requests();
            if route.name == "messages" && self.inbox.counts.is_object() {
                self.screen.edit().extra["unread"] = self.inbox.counts.clone();
                if route.params["tab"] == "system" && self.inbox.counts["system"] != 0 {
                    self.inbox_loaded();
                }
            }
            self.invalidate();
            return true;
        }

        // Cache miss: retain shared header/rail fields in a transitional Page
        // while tab-specific body blocks clear so only the body shows skeleton.
        let mut transitional = Page {
            title: self.screen.page.title.clone(),
            ..Default::default()
        };
        if let Some(old_obj) = self.screen.page.extra.as_object() {
            let mut next_extra = serde_json::Map::new();
            for &key in SHARED_HEADER_KEYS {
                if let Some(val) = old_obj.get(key)
                    && !val.is_null()
                {
                    next_extra.insert(key.to_owned(), val.clone());
                }
            }
            if !next_extra.is_empty() {
                transitional.extra = Value::Object(next_extra);
            }
        }
        if route.name == "ranking" && route.params["board"] == "weekly" {
            for idx in 0..2 {
                if let Some(block) = self.screen.page.blocks.get(idx) {
                    transitional.blocks.push(block.clone());
                }
            }
            if let Some(Block::Buttons(choices)) = transitional.blocks.get_mut(1) {
                let target_num = num(&route.params["weeklyNumber"]);
                for btn in choices.iter_mut() {
                    if let Action::Replace(r) = &btn.action {
                        btn.active = num(&r.params["weeklyNumber"]) == target_num;
                    }
                }
            }
        }
        let mut next_offsets = Offsets::new();
        for (k, v) in preserved_rails {
            next_offsets.insert(k, v);
        }
        self.screen.route = route.clone();
        self.screen.page = Rc::new(transitional);
        self.screen.stale = true;
        self.offsets = Some(next_offsets);
        self.load_with_hints(false, true);
        true
    }

    fn is_cached_in_page_switch(&self, next: &Route) -> bool {
        let old = &self.screen.route;
        if old.name != next.name {
            return false;
        }
        match next.name {
            "space" => {
                old.params["mid"] == next.params["mid"]
                    && crate::social_ui::is_drawer(old) == crate::social_ui::is_drawer(next)
                    && old.params["standalone"] == next.params["standalone"]
            }
            "live" => old.params["roomId"].is_null() && next.params["roomId"].is_null(),
            "favorites" => {
                s(&old.params["pick"]).is_empty()
                    && s(&next.params["pick"]).is_empty()
                    && num(&old.params["srcFolderId"]) == 0
                    && num(&next.params["srcFolderId"]) == 0
            }
            "history" | "messages" | "home" | "ranking" => true,
            "search" => {
                let q = s(&old.params["query"]);
                !q.is_empty() && q == s(&next.params["query"])
            }
            "comments" => {
                old.params["root"] == next.params["root"]
                    && old.params["oidStr"] == next.params["oidStr"]
                    && old.params["videoId"] == next.params["videoId"]
            }
            _ => false,
        }
    }

    fn apply_local_later_filter(&mut self, route: &Route) -> bool {
        if !self.screen.page.extra["items"].is_array() {
            return false;
        }
        let old_pending = self.screen.route.params["pending"] == true
            || s(&self.screen.route.params["filter"]) == "unwatched";
        let new_pending =
            route.params["pending"] == true || s(&route.params["filter"]) == "unwatched";
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        if !old_pending {
            self.tab_cache.insert(
                "later:full".into(),
                self.screen.page.clone(),
                offsets.clone(),
            );
        }
        let full = if !old_pending {
            Some(self.screen.page.clone())
        } else {
            self.tab_cache.get("later:full").map(|(p, _)| p)
        };
        let Some(full) = full else {
            self.offsets = Some(offsets);
            return false;
        };
        let mut next_page = (*full).clone();
        let all_items = next_page.extra["items"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut row_idx = 0usize;
        let mut kept = 0usize;
        let mut blocks = Vec::with_capacity(next_page.blocks.len());
        for mut block in next_page.blocks.drain(..) {
            match &mut block {
                Block::Buttons(btns) if blocks.is_empty() => {
                    if let Some(b) = btns.get_mut(0) {
                        b.active = !new_pending;
                    }
                    if let Some(b) = btns.get_mut(1) {
                        b.active = new_pending;
                    }
                    blocks.push(block);
                }
                Block::Row { .. } => {
                    let keep = !new_pending
                        || all_items
                            .get(row_idx)
                            .is_none_or(|item| item["watched"] != true);
                    row_idx += 1;
                    if keep {
                        kept += 1;
                        blocks.push(block);
                    }
                }
                Block::Empty(_) => {}
                _ => blocks.push(block),
            }
        }
        if kept == 0 {
            blocks.push(Block::Empty(
                if new_pending {
                    "列表里的视频都看完了"
                } else {
                    "稍后再看中还没有视频"
                }
                .into(),
            ));
        }
        next_page.blocks = blocks;
        self.screen.route = route.clone();
        self.screen.page = Rc::new(next_page);
        self.offsets = Some(offsets);
        self.focus = None;
        self.hover = None;
        self.invalidate();
        true
    }

    fn apply_local_timeline_date(&mut self, route: &Route) -> bool {
        if num(&self.screen.route.params["timelineType"]).max(1)
            != num(&route.params["timelineType"]).max(1)
        {
            return false;
        }
        let Some(days) = self.screen.page.extra["days"].as_array() else {
            return false;
        };
        if days.is_empty() {
            return false;
        }
        let selected = days
            .iter()
            .find(|d| !route.params["date"].is_null() && d["date"] == route.params["date"])
            .or_else(|| days.iter().find(|d| d["isToday"] == true))
            .unwrap_or(&days[0])
            .clone();
        let selected_date = selected["date"].clone();
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        let mut next_page = (*self.screen.page).clone();
        let mut blocks = Vec::new();
        for mut block in next_page.blocks.drain(..) {
            match &mut block {
                Block::Buttons(btns) => {
                    if btns.iter().any(
                        |b| matches!(&b.action, Action::Replace(r) if !r.params["date"].is_null()),
                    ) {
                        for b in btns.iter_mut() {
                            if let Action::Replace(r) = &b.action {
                                b.active = r.params["date"] == selected_date;
                            }
                        }
                    }
                    blocks.push(block);
                }
                Block::Row { .. } | Block::Empty(_) => {}
                _ => blocks.push(block),
            }
        }
        let episodes = selected["episodes"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        for item in episodes {
            let published = item["published"] == true;
            let meta = [
                s(&item["pubTime"]),
                s(&item["pubIndex"]),
                s(&item["delayIndex"]),
                s(&item["delayReason"]),
            ]
            .into_iter()
            .filter(|v| !v.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            let id = if published && item["delayed"] != true && num(&item["epId"]) > 0 {
                format!("ep{}", num(&item["epId"]))
            } else {
                format!("ss{}", num(&item["seasonId"]))
            };
            let cover = ["coverResourceId", "coverUrl", "coverId"]
                .iter()
                .map(|k| s(&item[*k]))
                .find(|v| !v.is_empty())
                .unwrap_or_default();
            blocks.push(Block::Row {
                title: s(&item["title"]).to_owned(),
                meta,
                image: cover.to_owned(),
                action: Action::Go(Route::new("detail", json!({"videoId": id}))),
                buttons: vec![],
            });
        }
        if episodes.is_empty() {
            blocks.push(Block::Empty("这天暂无更新".into()));
        }
        next_page.blocks = blocks;
        self.screen.route = route.clone();
        self.screen.page = Rc::new(next_page);
        self.offsets = Some(offsets);
        self.focus = None;
        self.hover = None;
        self.invalidate();
        true
    }

    fn apply_local_downloads_tab(&mut self, route: &Route) -> bool {
        if !self.screen.page.extra["items"].is_array() {
            return false;
        }
        let old_tab = s(&self.screen.route.params["tab"]);
        let new_tab = s(&route.params["tab"]);
        let new_tab_norm = if new_tab.is_empty() { "all" } else { new_tab };
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        if old_tab.is_empty() || old_tab == "all" {
            self.tab_cache.insert(
                "downloads:full".into(),
                self.screen.page.clone(),
                offsets.clone(),
            );
        }
        let full = if old_tab.is_empty() || old_tab == "all" {
            Some(self.screen.page.clone())
        } else {
            self.tab_cache.get("downloads:full").map(|(p, _)| p)
        };
        let Some(full) = full else {
            self.offsets = Some(offsets);
            return false;
        };
        let mut next_page = (*full).clone();
        let all_items = next_page.extra["items"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut row_idx = 0usize;
        let mut shown = 0usize;
        let mut blocks = Vec::with_capacity(next_page.blocks.len());
        for mut block in next_page.blocks.drain(..) {
            match &mut block {
                Block::Buttons(btns)
                    if btns.iter().any(
                        |b| matches!(&b.action, Action::Replace(r) if r.name == "downloads"),
                    ) =>
                {
                    for b in btns.iter_mut() {
                        if let Action::Replace(r) = &b.action {
                            let bt = s(&r.params["tab"]);
                            let bt_norm = if bt.is_empty() { "all" } else { bt };
                            b.active = bt_norm == new_tab_norm;
                        }
                    }
                    blocks.push(block);
                }
                Block::Row { .. } => {
                    let complete = all_items
                        .get(row_idx)
                        .is_some_and(|item| item["status"] == "completed");
                    row_idx += 1;
                    let keep = match new_tab_norm {
                        "active" => !complete,
                        "completed" => complete,
                        _ => true,
                    };
                    if keep {
                        shown += 1;
                        blocks.push(block);
                    }
                }
                Block::Empty(_) => {}
                _ => blocks.push(block),
            }
        }
        if shown == 0 {
            blocks.push(Block::Empty(
                if all_items.is_empty() {
                    "可在视频详情页下载音频或视频。"
                } else {
                    "这个分类下还没有任务"
                }
                .into(),
            ));
        }
        next_page.blocks = blocks;
        self.screen.route = route.clone();
        self.screen.page = Rc::new(next_page);
        self.offsets = Some(offsets);
        self.focus = None;
        self.hover = None;
        self.invalidate();
        true
    }

    fn apply_local_favorites_folder(&mut self, route: &Route) -> bool {
        if !s(&self.screen.route.params["pick"]).is_empty()
            || !s(&route.params["pick"]).is_empty()
            || num(&self.screen.route.params["srcFolderId"]) > 0
            || num(&route.params["srcFolderId"]) > 0
            || !self.screen.page.extra["favorites"].is_object()
        {
            return false;
        }
        fn find_folder<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
            if !id.is_empty() && node["id"] == id {
                return Some(node);
            }
            node["children"]
                .as_array()
                .and_then(|arr| arr.iter().find_map(|c| find_folder(c, id)))
        }
        let root = &self.screen.page.extra["favorites"];
        let target_folder = find_folder(root, s(&route.params["folderId"]))
            .or_else(|| root["children"].as_array().and_then(|c| c.first()))
            .unwrap_or(root)
            .clone();
        let target_id = s(&target_folder["id"]).to_owned();
        let mut offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        let saved_folders_scroll = offsets.get("local-folders").copied();
        let mut next_page = (*self.screen.page).clone();
        next_page.extra["folderId"] = json!(target_id);

        let ids: Vec<String> = target_folder["videoIds"]
            .as_array()
            .map(|a| a.iter().map(|v| s(v).to_owned()).collect())
            .unwrap_or_default();
        let videos: std::collections::HashMap<String, &Value> = next_page.extra["favoriteVideos"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .map(|v| {
                        let id = ["videoId", "id", "bvid"]
                            .iter()
                            .map(|k| s(&v[*k]))
                            .find(|x| !x.is_empty())
                            .unwrap_or_default()
                            .to_owned();
                        (id, v)
                    })
                    .collect()
            })
            .unwrap_or_default();

        // Keep tabs block and folder rows; rebuild folder action buttons & video rows.
        let mut blocks = Vec::new();
        let mut folder_rows = Vec::new();
        for (i, block) in next_page.blocks.iter().enumerate() {
            if i == 0 {
                blocks.push(block.clone());
            } else if let Block::Row {
                action: Action::Go(r),
                ..
            } = block
                && r.name == "favorites"
            {
                folder_rows.push(block.clone());
            }
        }
        let mut actions = vec![Button::new(
            "新建收藏夹",
            Action::Input {
                label: "收藏夹名称".into(),
                initial: String::new(),
                submit: Box::new(Action::Run(
                    "favorite.createFolder",
                    json!({"parentId": target_id, "name": "$input"}),
                )),
            },
        )];
        if !ids.is_empty() {
            actions.push(Button::new(
                "导出播放列表",
                Action::Input {
                    label: "保存到新的 .m3u8 文件，输入完整路径".into(),
                    initial: String::new(),
                    submit: Box::new(Action::Run(
                        "library.exportM3u8",
                        json!({"nodeId": target_id, "path": "$input"}),
                    )),
                },
            ));
        }
        blocks.push(Block::Buttons(actions));
        if target_id != s(&root["id"]) {
            blocks.push(Block::Section(s(&target_folder["name"]).to_owned()));
        }
        blocks.extend(folder_rows);
        if ids.is_empty() {
            blocks.push(Block::Empty(
                "还没有本地收藏。可在视频详情页选择收藏夹。".into(),
            ));
        } else {
            blocks.push(Block::Section(format!("视频 · {}", ids.len())));
            for vid in &ids {
                let item = videos.get(vid).copied().unwrap_or(&Value::Null);
                let title = s(&item["title"]);
                let dur = num(&item["durationMs"]);
                let time = if dur > 0 {
                    let sec = dur / 1000;
                    if sec >= 3600 {
                        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
                    } else {
                        format!("{:02}:{:02}", sec / 60, sec % 60)
                    }
                } else {
                    String::new()
                };
                let meta = [s(&item["creator"]), time.as_str()]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let cover = ["coverResourceId", "coverUrl", "coverId"]
                    .iter()
                    .map(|k| s(&item[*k]))
                    .find(|x| !x.is_empty())
                    .unwrap_or_default();
                blocks.push(Block::Row {
                    title: if title.is_empty() {
                        vid.clone()
                    } else {
                        title.to_owned()
                    },
                    meta,
                    image: cover.to_owned(),
                    action: Action::Go(Route::new("detail", json!({"videoId": vid}))),
                    buttons: vec![Button::new(
                        "移除",
                        Action::Confirm(
                            "从当前收藏夹移除这个视频？".into(),
                            Box::new(Action::Run(
                                "favorite.removeVideo",
                                json!({"folderId": target_id, "videoId": vid}),
                            )),
                        ),
                    )],
                });
            }
        }
        next_page.blocks = blocks;
        offsets.insert("page", [0., 0.]);
        if let Some(pos) = saved_folders_scroll {
            offsets.insert("local-folders", pos);
        }
        self.screen.route = route.clone();
        self.screen.page = Rc::new(next_page);
        self.offsets = Some(offsets);
        self.focus = None;
        self.hover = None;
        self.invalidate();
        true
    }

    fn apply_local_history_filter(&mut self, route: &Route) -> bool {
        if !self.screen.page.extra["items"].is_array() {
            return false;
        }
        let old_kw = {
            let k = s(&self.screen.route.params["keyword"]);
            if k.is_empty() {
                s(&self.screen.route.params["query"])
            } else {
                k
            }
        };
        let new_kw = {
            let k = s(&route.params["keyword"]);
            if k.is_empty() {
                s(&route.params["query"])
            } else {
                k
            }
        };
        let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        if old_kw.is_empty() {
            self.tab_cache.insert(
                "history:local".into(),
                self.screen.page.clone(),
                offsets.clone(),
            );
        }
        let full = if old_kw.is_empty() {
            Some(self.screen.page.clone())
        } else {
            self.tab_cache.get("history:local").map(|(p, _)| p)
        };
        let Some(full) = full else {
            self.offsets = Some(offsets);
            return false;
        };
        let mut next_page = (*full).clone();
        let all_items = next_page.extra["items"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let needle = new_kw.to_lowercase();
        let mut row_idx = 0usize;
        let mut kept = 0usize;
        let mut blocks = Vec::with_capacity(next_page.blocks.len());
        for (idx, mut block) in next_page.blocks.drain(..).enumerate() {
            match &mut block {
                Block::Buttons(btns) if idx == 1 => {
                    // Refresh search prompt initial value and clear-filter chip.
                    btns.retain(|b| !b.label.starts_with("清除“"));
                    for b in btns.iter_mut() {
                        if let Action::Input { initial, .. } = &mut b.action {
                            *initial = new_kw.to_owned();
                        }
                    }
                    if !new_kw.is_empty() {
                        let insert_at = 1.min(btns.len());
                        btns.insert(
                            insert_at,
                            Button::new(
                                format!("清除“{new_kw}”"),
                                Action::Replace(Route::new("history", json!({}))),
                            ),
                        );
                    }
                    blocks.push(block);
                }
                Block::Row { .. } => {
                    let keep = needle.is_empty()
                        || all_items.get(row_idx).is_some_and(|item| {
                            ["title", "authorName", "videoId"]
                                .iter()
                                .any(|f| s(&item[*f]).to_lowercase().contains(&needle))
                        });
                    row_idx += 1;
                    if keep {
                        kept += 1;
                        blocks.push(block);
                    }
                }
                Block::Empty(_) => {}
                _ => blocks.push(block),
            }
        }
        if kept == 0 {
            blocks.push(Block::Empty(
                if new_kw.is_empty() {
                    "还没有观看记录"
                } else {
                    "没有匹配的观看记录"
                }
                .into(),
            ));
        }
        next_page.blocks = blocks;
        self.screen.route = route.clone();
        self.screen.page = Rc::new(next_page);
        self.offsets = Some(offsets);
        self.focus = None;
        self.hover = None;
        self.invalidate();
        true
    }
}

fn discussion_scope(route: &Route) -> Option<String> {
    match route.name {
        "detail" | "player" => Some(format!("video:{}", s(&route.params["videoId"]))),
        "dynamic" => Some(format!("dynamic:{}", s(&route.params["dynamicId"]))),
        "comments" => Some(format!(
            "comments:{}:{}:{}",
            s(&route.params["oidStr"]),
            s(&route.params["videoId"]),
            num(&route.params["replyType"]),
        )),
        _ => None,
    }
}

fn resolve_follow_mid(payload: &Value, extra: &Value) -> String {
    let raw = |v: &Value| {
        v.as_u64()
            .filter(|&n| n > 0)
            .map(|n| n.to_string())
            .or_else(|| {
                let text = s(v);
                (!text.is_empty() && text != "0").then(|| text.to_owned())
            })
    };
    raw(&payload["targetMid"])
        .or_else(|| raw(&extra["detail"]["authorId"]))
        .or_else(|| raw(&extra["profile"]["mid"]))
        .or_else(|| raw(&extra["room"]["uid"]))
        .or_else(|| raw(&extra["article"]["authorMid"]))
        .unwrap_or_default()
}

impl App {
    fn apply_optimistic(&mut self, key: &'static str, payload: &Value) -> Option<OptimisticRollback> {
        match key {
            "comments.like" => {
                let rpid = num(&payload["rpid"]);
                if rpid == 0 {
                    return None;
                }
                let liked = payload["liked"] == true;
                if self.apply_comment_like(payload, liked) {
                    Some(OptimisticRollback::CommentLike {
                        payload: payload.clone(),
                        prev_liked: !liked,
                    })
                } else {
                    None
                }
            }
            "dynamic.like" => {
                let dyn_id = s(&payload["dynamicId"]).to_owned();
                if dyn_id.is_empty() {
                    return None;
                }
                let like = payload["like"] == true;
                if self.apply_dynamic_like(&dyn_id, like) {
                    Some(OptimisticRollback::DynamicLike {
                        dyn_id,
                        prev_liked: !like,
                    })
                } else {
                    None
                }
            }
            "video.interact" => match s(&payload["action"]) {
                "like" | "unlike" => {
                    if !matches!(self.screen.route.name, "detail" | "player")
                        || !self.screen.page.extra["detail"].is_object()
                    {
                        return None;
                    }
                    let liked = s(&payload["action"]) == "like";
                    let video_id = s(&payload["videoId"]).to_owned();
                    patch_detail_mutation(self.screen.edit(), "video.interact", payload);
                    Some(OptimisticRollback::VideoLike {
                        video_id,
                        prev_liked: !liked,
                    })
                }
                "follow" | "unfollow" => {
                    let mid = resolve_follow_mid(payload, &self.screen.page.extra);
                    if mid.is_empty() {
                        return None;
                    }
                    let following = s(&payload["action"]) == "follow";
                    if self.apply_follow(&mid, following) {
                        Some(OptimisticRollback::Follow {
                            mid,
                            prev_following: !following,
                        })
                    } else {
                        None
                    }
                }
                _ => None,
            },
            "pgc.follow" => {
                let season_id = num(&payload["seasonId"]);
                if season_id == 0
                    || !matches!(self.screen.route.name, "detail" | "player")
                    || !self.screen.page.extra["detail"].is_object()
                {
                    return None;
                }
                let follow = payload["follow"] == true;
                patch_detail_mutation(self.screen.edit(), "pgc.follow", payload);
                Some(OptimisticRollback::PgcFollow {
                    season_id,
                    prev_following: !follow,
                })
            }
            "pgc.updateFollowStatus" | "pgc.followStatusUpdate" => {
                let season_id = num(&payload["seasonId"]);
                if season_id == 0 {
                    return None;
                }
                if matches!(self.screen.route.name, "detail" | "player")
                    && self.screen.page.extra["detail"].is_object()
                {
                    let prev_status =
                        self.screen.page.extra["detail"]["pgc"]["followStatus"].clone();
                    patch_detail_mutation(self.screen.edit(), key, payload);
                    Some(OptimisticRollback::PgcFollowStatus {
                        season_id,
                        prev_status,
                    })
                } else if self.screen.route.name == "favorites"
                    && self.screen.route.params["tab"] == "pgc"
                {
                    let prev_status = self.screen.page.extra["items"]
                        .as_array()
                        .and_then(|arr| {
                            arr.iter()
                                .find(|item| num(&item["seasonId"]) == season_id)
                                .map(|item| item["followStatus"].clone())
                        })
                        .unwrap_or(json!(0));
                    if patch_favorites_pgc_mutation(self.screen.edit(), key, payload) {
                        Some(OptimisticRollback::PgcFollowStatus {
                            season_id,
                            prev_status,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn rollback_optimistic(&mut self, rollback: OptimisticRollback) {
        match rollback {
            OptimisticRollback::CommentLike {
                mut payload,
                prev_liked,
            } => {
                payload["liked"] = json!(prev_liked);
                self.apply_comment_like(&payload, prev_liked);
            }
            OptimisticRollback::DynamicLike { dyn_id, prev_liked } => {
                self.apply_dynamic_like(&dyn_id, prev_liked);
            }
            OptimisticRollback::VideoLike {
                video_id,
                prev_liked,
            } => {
                let payload = json!({
                    "videoId": video_id,
                    "action": if prev_liked { "like" } else { "unlike" },
                });
                if matches!(self.screen.route.name, "detail" | "player")
                    && self.screen.page.extra["detail"].is_object()
                {
                    patch_detail_mutation(self.screen.edit(), "video.interact", &payload);
                }
            }
            OptimisticRollback::Follow {
                mid,
                prev_following,
            } => {
                self.apply_follow(&mid, prev_following);
            }
            OptimisticRollback::PgcFollow {
                season_id,
                prev_following,
            } => {
                let payload = json!({"seasonId": season_id, "follow": prev_following});
                if matches!(self.screen.route.name, "detail" | "player")
                    && self.screen.page.extra["detail"].is_object()
                {
                    patch_detail_mutation(self.screen.edit(), "pgc.follow", &payload);
                }
            }
            OptimisticRollback::PgcFollowStatus {
                season_id,
                prev_status,
            } => {
                let payload = json!({"seasonId": season_id, "status": prev_status});
                if matches!(self.screen.route.name, "detail" | "player")
                    && self.screen.page.extra["detail"].is_object()
                {
                    patch_detail_mutation(
                        self.screen.edit(),
                        "pgc.updateFollowStatus",
                        &payload,
                    );
                } else if self.screen.route.name == "favorites"
                    && self.screen.route.params["tab"] == "pgc"
                {
                    patch_favorites_pgc_mutation(
                        self.screen.edit(),
                        "pgc.followStatusUpdate",
                        &payload,
                    );
                }
            }
        }
    }

    fn apply_comment_like(&mut self, payload: &Value, liked: bool) -> bool {
        let mut p = payload.clone();
        p["liked"] = json!(liked);
        let rpid = num(&p["rpid"]);
        let mut changed = false;
        changed |= self.patch_discussion_like(&p);
        changed |= patch_page_comment_like(self.screen.edit(), &p, rpid, liked);
        for old in &mut self.stack {
            changed |= patch_page_comment_like(old.edit(), &p, rpid, liked);
        }
        self.tab_cache.for_each_page_mut(|_, page| {
            changed |= patch_page_comment_like(page, &p, rpid, liked);
        });
        changed
    }

    fn apply_dynamic_like(&mut self, dyn_id: &str, like: bool) -> bool {
        let mut changed = false;
        changed |= patch_dynamic_like(self.screen.edit(), dyn_id, like);
        for (page, _) in self.following.tabs.values_mut() {
            changed |= patch_dynamic_like(Rc::make_mut(page), dyn_id, like);
        }
        for old in &mut self.stack {
            changed |= patch_dynamic_like(old.edit(), dyn_id, like);
        }
        self.tab_cache.for_each_page_mut(|_, page| {
            changed |= patch_dynamic_like(page, dyn_id, like);
        });
        changed
    }

    fn apply_follow(&mut self, mid: &str, following: bool) -> bool {
        let mut changed = false;
        changed |= patch_page_follow(self.screen.edit(), mid, following);
        for old in &mut self.stack {
            changed |= patch_page_follow(old.edit(), mid, following);
        }
        self.tab_cache.for_each_page_mut(|_, page| {
            changed |= patch_page_follow(page, mid, following);
        });
        changed
    }
}

fn bump_u64(v: &mut Value, up: bool) {
    let n = num(v);
    *v = json!(if up {
        n.saturating_add(1)
    } else {
        n.saturating_sub(1)
    });
}

fn patch_page_comment_like(page: &mut Page, payload: &Value, rpid: u64, liked: bool) -> bool {
    let mut changed = false;
    if page.extra["comments"].is_object() {
        changed |= discussion::patch_comments_like(&mut page.extra["comments"], payload);
    }
    if let Some(items) = page.extra["items"].as_array_mut() {
        for item in items.iter_mut() {
            if num(&item["target"]["rpid"]) == rpid
                && item["target"]["liked"] != json!(liked)
            {
                item["target"]["liked"] = json!(liked);
                changed = true;
            }
        }
    }
    for block in &mut page.blocks {
        if let Block::Row { buttons, .. } = block {
            for btn in buttons.iter_mut() {
                if let Action::Run("comments.like", p) = &mut btn.action
                    && num(&p["rpid"]) == rpid
                {
                    p["liked"] = json!(!liked);
                    btn.active = liked;
                    btn.label = if liked { "已赞" } else { "点赞" }.into();
                    changed = true;
                }
            }
        }
    }
    changed
}

fn patch_dynamic_item(item: &mut Value, dyn_id: &str, like: bool) -> bool {
    if !item.is_object() || s(&item["id"]) != dyn_id {
        return false;
    }
    if item["liked"] != json!(like) {
        item["liked"] = json!(like);
        bump_u64(&mut item["likeCount"], like);
    }
    true
}

fn patch_dynamic_like(page: &mut Page, dyn_id: &str, like: bool) -> bool {
    let mut changed = false;
    let mut updated_count: Option<u64> = None;
    for key in ["dynamics", "items"] {
        if let Some(arr) = page.extra[key].as_array_mut() {
            for item in arr.iter_mut() {
                if patch_dynamic_item(item, dyn_id, like) {
                    updated_count = Some(num(&item["likeCount"]));
                    changed = true;
                }
            }
        }
    }
    if page.extra["article"].is_object() && patch_dynamic_item(&mut page.extra["article"], dyn_id, like) {
        updated_count = Some(num(&page.extra["article"]["likeCount"]));
        changed = true;
    }
    for block in &mut page.blocks {
        if let Block::Buttons(btns) = block {
            for btn in btns.iter_mut() {
                if let Action::Run("dynamic.like", p) = &mut btn.action
                    && s(&p["dynamicId"]) == dyn_id
                {
                    p["like"] = json!(!like);
                    btn.active = like;
                    let prefix = if like { "已赞" } else { "点赞" };
                    if let Some(count) = updated_count {
                        btn.label = format!("{prefix} {count}");
                    } else if let Some((_, count)) = btn.label.split_once(' ') {
                        btn.label = format!("{prefix} {count}");
                    } else {
                        btn.label = prefix.to_owned();
                    }
                    changed = true;
                }
            }
        }
    }
    changed
}

fn patch_follow_buttons(buttons: &mut [Button], mid: &str, following: bool) -> bool {
    let mut changed = false;
    for btn in buttons.iter_mut() {
        let is_match = match &btn.action {
            Action::Run("video.interact", v)
                if matches!(s(&v["action"]), "follow" | "unfollow") =>
            {
                let target = v["targetMid"]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| s(&v["targetMid"]).to_owned());
                target.is_empty() || target == mid
            }
            Action::Confirm(_, inner) => match inner.as_ref() {
                Action::Run("video.interact", v)
                    if matches!(s(&v["action"]), "follow" | "unfollow") =>
                {
                    let target = v["targetMid"]
                        .as_u64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| s(&v["targetMid"]).to_owned());
                    target.is_empty() || target == mid
                }
                _ => false,
            },
            _ => false,
        };
        if !is_match {
            continue;
        }
        let target_val = mid.parse::<u64>().map(|n| json!(n)).unwrap_or_else(|_| json!(mid));
        let next_run = Action::Run(
            "video.interact",
            json!({
                "targetMid": target_val,
                "action": if following { "unfollow" } else { "follow" }
            }),
        );
        btn.active = following;
        btn.label = if following { "已关注" } else { "关注" }.into();
        btn.action = if following {
            Action::Confirm("确定取消关注这位 UP 主？".into(), Box::new(next_run))
        } else {
            next_run
        };
        changed = true;
    }
    changed
}

fn patch_page_follow(page: &mut Page, mid: &str, following: bool) -> bool {
    let mut changed = false;
    let matches_mid = |v: &Value| {
        v.as_u64()
            .is_some_and(|n| n.to_string() == mid)
            || s(v) == mid
    };
    if page.extra["detail"].is_object() && matches_mid(&page.extra["detail"]["authorId"]) {
        if page.extra["detail"]["relation"]["following"] != json!(following) {
            page.extra["detail"]["relation"]["following"] = json!(following);
            page.extra["_relationDirty"] = json!(true);
            changed = true;
        }
    }
    if page.extra["profile"].is_object() && matches_mid(&page.extra["profile"]["mid"]) {
        if page.extra["profile"]["following"] != json!(following) {
            page.extra["profile"]["following"] = json!(following);
            bump_u64(&mut page.extra["profile"]["fans"], following);
            changed = true;
        }
    }
    if page.extra["room"].is_object() && matches_mid(&page.extra["room"]["uid"]) {
        if page.extra["room"]["following"] != json!(following) {
            page.extra["room"]["following"] = json!(following);
            changed = true;
        }
    }
    if page.extra["article"].is_object() && matches_mid(&page.extra["article"]["authorMid"]) {
        if page.extra["article"]["following"] != json!(following) {
            page.extra["article"]["following"] = json!(following);
            changed = true;
        }
    }
    if let Some(items) = page.extra["items"].as_array_mut() {
        for item in items.iter_mut() {
            if matches_mid(&item["mid"]) && item["following"].is_boolean() {
                if item["following"] != json!(following) {
                    item["following"] = json!(following);
                    changed = true;
                }
            }
        }
    }
    for block in &mut page.blocks {
        if let Block::Row { buttons, .. } = block {
            changed |= patch_follow_buttons(buttons, mid, following);
        }
    }
    changed
}

fn patch_favorites_pgc_mutation(page: &mut Page, method: &str, payload: &Value) -> bool {
    let season_id = num(&payload["seasonId"]);
    if season_id == 0 {
        return false;
    }
    let Some(items) = page.extra["items"].as_array_mut() else {
        return false;
    };
    let Some(pos) = items.iter().position(|v| num(&v["seasonId"]) == season_id) else {
        return false;
    };
    if method == "pgc.follow" && payload["follow"] == false {
        items.remove(pos);
        bump_u64(&mut page.extra["total"], false);
        let mut row_idx = 0usize;
        page.blocks.retain(|block| {
            if matches!(block, Block::Row { .. }) {
                let keep = row_idx != pos;
                row_idx += 1;
                keep
            } else {
                true
            }
        });
        return true;
    }
    let new_status = num(&payload["status"]);
    if new_status > 0 {
        items[pos]["followStatus"] = json!(new_status);
        let mut row_idx = 0usize;
        for block in &mut page.blocks {
            if let Block::Row { buttons, .. } = block {
                if row_idx == pos {
                    for btn in buttons.iter_mut() {
                        if let Action::Run(
                            "pgc.followStatusUpdate" | "pgc.updateFollowStatus",
                            p,
                        ) = &btn.action
                        {
                            btn.active = num(&p["status"]) == new_status;
                        }
                    }
                    return true;
                }
                row_idx += 1;
            }
        }
    }
    false
}

fn patch_later_remove(page: &mut Page, payload: &Value) -> bool {
    let target_vid = s(&payload["videoId"]);
    let target_aid = num(&payload["aid"]);
    let Some(items) = page.extra["items"].as_array_mut() else {
        return false;
    };
    let Some(pos) = items.iter().position(|item| {
        (!target_vid.is_empty()
            && [s(&item["videoId"]), s(&item["bvid"]), s(&item["id"])]
                .contains(&target_vid))
            || (target_aid > 0 && num(&item["aid"]) == target_aid)
    }) else {
        return false;
    };
    items.remove(pos);
    let total = items.len();
    let watched = items.iter().filter(|i| i["watched"] == true).count();
    let mut row_idx = 0usize;
    page.blocks.retain(|b| {
        if matches!(b, Block::Row { .. }) {
            let keep = row_idx != pos;
            row_idx += 1;
            keep
        } else {
            true
        }
    });
    for block in &mut page.blocks {
        if let Block::Buttons(btns) = block {
            for btn in btns.iter_mut() {
                if btn.label.starts_with("全部 ") {
                    btn.label = format!("全部 {total}");
                } else if btn.label.starts_with("未看完 ") {
                    btn.label = format!("未看完 {}", total.saturating_sub(watched));
                }
            }
            break;
        }
    }
    if total == 0 {
        page.blocks
            .push(Block::Empty("稍后再看中还没有视频".into()));
    }
    true
}

fn patch_history_remove(page: &mut Page, payload: &Value) -> bool {
    let target_vid = s(&payload["videoId"]);
    let target_kid = s(&payload["kid"]);
    let target_aid = num(&payload["aid"]);
    let Some(items) = page.extra["items"].as_array_mut() else {
        return false;
    };
    let Some(pos) = items.iter().position(|item| {
        (!target_kid.is_empty() && s(&item["kid"]) == target_kid)
            || (!target_vid.is_empty()
                && [s(&item["videoId"]), s(&item["bvid"]), s(&item["id"])]
                    .contains(&target_vid))
            || (target_aid > 0 && num(&item["aid"]) == target_aid)
    }) else {
        return false;
    };
    items.remove(pos);
    let remaining = items.len();
    let mut row_idx = 0usize;
    page.blocks.retain(|b| {
        if matches!(b, Block::Row { .. }) {
            let keep = row_idx != pos;
            row_idx += 1;
            keep
        } else {
            true
        }
    });
    // Drop orphaned time-bucket section headers that no longer have rows under them.
    let mut cleaned = Vec::with_capacity(page.blocks.len());
    let blocks = std::mem::take(&mut page.blocks);
    for (i, block) in blocks.iter().enumerate() {
        if matches!(block, Block::Section(_))
            && !matches!(blocks.get(i + 1), Some(Block::Row { .. }))
        {
            continue;
        }
        cleaned.push(block.clone());
    }
    if remaining == 0 && !cleaned.iter().any(|b| matches!(b, Block::Empty(_))) {
        cleaned.push(Block::Empty("还没有观看记录".into()));
    }
    page.blocks = cleaned;
    true
}

fn patch_local_favorite_remove(page: &mut Page, payload: &Value) -> bool {
    let folder_id = s(&payload["folderId"]);
    let video_id = s(&payload["videoId"]);
    if folder_id.is_empty() || video_id.is_empty() {
        return false;
    }
    fn remove_from_tree(node: &mut Value, folder_id: &str, video_id: &str) -> bool {
        if s(&node["id"]) == folder_id {
            if let Some(arr) = node["videoIds"].as_array_mut() {
                let before = arr.len();
                arr.retain(|v| s(v) != video_id);
                return arr.len() != before;
            }
            return false;
        }
        if let Some(children) = node["children"].as_array_mut() {
            for child in children {
                if remove_from_tree(child, folder_id, video_id) {
                    return true;
                }
            }
        }
        false
    }
    if !remove_from_tree(&mut page.extra["favorites"], folder_id, video_id) {
        return false;
    }
    let mut removed_row = false;
    page.blocks.retain(|block| {
        if let Block::Row {
            action: Action::Go(r),
            ..
        } = block
            && r.name == "detail"
            && s(&r.params["videoId"]) == video_id
            && !removed_row
        {
            removed_row = true;
            return false;
        }
        true
    });
    let remaining_rows = page
        .blocks
        .iter()
        .filter(|b| {
            matches!(b, Block::Row { action: Action::Go(r), .. } if r.name == "detail")
        })
        .count();
    for block in &mut page.blocks {
        if let Block::Section(title) = block
            && title.starts_with("视频 · ")
        {
            *title = format!("视频 · {remaining_rows}");
        }
    }
    if remaining_rows == 0 {
        page.blocks
            .retain(|b| !matches!(b, Block::Section(t) if t.starts_with("视频 · ")));
        page.blocks.push(Block::Empty(
            "还没有本地收藏。可在视频详情页选择收藏夹。".into(),
        ));
    }
    removed_row
}

fn patch_cloud_favorite_remove(page: &mut Page, params: &Value, payload: &Value) -> bool {
    let del_ids: Vec<u64> = payload["delFolderIds"]
        .as_array()
        .map(|a| a.iter().map(num).filter(|&v| v > 0).collect())
        .unwrap_or_default();
    let add_ids: Vec<u64> = payload["addFolderIds"]
        .as_array()
        .map(|a| a.iter().map(num).filter(|&v| v > 0).collect())
        .unwrap_or_default();
    let current_folder = num(&params["folderId"]).max(num(&page.extra["folderId"]));
    if !add_ids.is_empty() || current_folder == 0 || !del_ids.contains(&current_folder) {
        return false;
    }
    let target_aid = num(&payload["aid"]);
    let target_vid = s(&payload["videoId"]);
    let Some(items) = page.extra["items"].as_array_mut() else {
        return false;
    };
    let Some(pos) = items.iter().position(|item| {
        (target_aid > 0 && num(&item["aid"]) == target_aid)
            || (!target_vid.is_empty()
                && [s(&item["bvid"]), s(&item["videoId"]), s(&item["id"])]
                    .contains(&target_vid))
    }) else {
        return false;
    };
    items.remove(pos);
    if let Some(folders) = page.extra["folders"].as_array_mut() {
        for folder in folders {
            if num(&folder["id"]) == current_folder {
                bump_u64(&mut folder["mediaCount"], false);
            }
        }
    }
    let mut video_row_idx = 0usize;
    page.blocks.retain(|block| {
        if let Block::Row {
            action: Action::Go(r),
            ..
        } = block
            && r.name == "detail"
        {
            let keep = video_row_idx != pos;
            video_row_idx += 1;
            keep
        } else {
            true
        }
    });
    true
}

fn patch_search_history_remove(page: &mut Page, payload: &Value) -> bool {
    let keyword = s(&payload["keyword"]);
    if keyword.is_empty() {
        return false;
    }
    let Some(arr) = page.extra["history"].as_array_mut() else {
        return false;
    };
    let before = arr.len();
    arr.retain(|v| s(v) != keyword);
    if arr.len() == before {
        return false;
    }
    for block in &mut page.blocks {
        if let Block::Buttons(btns) = block {
            btns.retain(|b| b.label != keyword);
        }
    }
    true
}

fn patch_blocklist_remove(
    page: &mut Page,
    route_name: &str,
    method: &str,
    payload: &Value,
) -> bool {
    if route_name == "space" && method == "blocklist.removeUp" {
        let mid = num(&payload["mid"]);
        let mut changed = false;
        for block in &mut page.blocks {
            if let Block::Row { buttons, .. } = block {
                for btn in buttons.iter_mut() {
                    if btn.label == "取消屏蔽" {
                        let name = s(&page.extra["profile"]["name"]).to_owned();
                        btn.label = "屏蔽".into();
                        btn.action = Action::Confirm(
                            "屏蔽此 UP 主的视频、动态与评论？".into(),
                            Box::new(Action::Run(
                                "blocklist.addUp",
                                json!({"mid": mid, "name": name}),
                            )),
                        );
                        changed = true;
                    }
                }
            }
        }
        return changed;
    }
    if route_name == "settings" && page.extra["blocklist"].is_object() {
        if method == "blocklist.removeKeyword" {
            let id = &payload["id"];
            if let Some(arr) = page.extra["blocklist"]["keywords"].as_array_mut() {
                let before = arr.len();
                arr.retain(|item| &item["id"] != id);
                if arr.len() != before {
                    return true;
                }
            }
        } else if method == "blocklist.removeUp" {
            let target_mid = num(&payload["mid"]);
            if let Some(arr) = page.extra["blocklist"]["ups"].as_array_mut() {
                let before = arr.len();
                arr.retain(|item| num(&item["mid"]) != target_mid);
                if arr.len() != before {
                    return true;
                }
            }
        }
    }
    false
}

fn patch_detail_mutation(page: &mut Page, method: &str, payload: &Value) {
    let detail = &mut page.extra["detail"];
    if !detail.is_object() {
        return;
    }
    let mut touched_relation = false;
    match method {
        "video.interact" => match s(&payload["action"]) {
            "like" | "unlike" => {
                let liked = s(&payload["action"]) == "like";
                if detail["relation"]["liked"] != json!(liked) {
                    detail["relation"]["liked"] = json!(liked);
                    bump_u64(&mut detail["stats"]["like"], liked);
                }
                touched_relation = true;
            }
            "coin" => {
                let add = num(&payload["multiply"]).max(1);
                let old = num(&detail["relation"]["coined"]);
                detail["relation"]["coined"] = json!(old.saturating_add(add));
                let total = num(&detail["stats"]["coin"]);
                detail["stats"]["coin"] = json!(total.saturating_add(add));
                if payload["selectLike"] == true && detail["relation"]["liked"] != true {
                    detail["relation"]["liked"] = json!(true);
                    bump_u64(&mut detail["stats"]["like"], true);
                }
                touched_relation = true;
            }
            "triple" => {
                if detail["relation"]["liked"] != true {
                    detail["relation"]["liked"] = json!(true);
                    bump_u64(&mut detail["stats"]["like"], true);
                }
                let old = num(&detail["relation"]["coined"]);
                let add = 2u64.saturating_sub(old);
                detail["relation"]["coined"] = json!(old.max(2));
                let total = num(&detail["stats"]["coin"]);
                detail["stats"]["coin"] = json!(total.saturating_add(add));
                if detail["relation"]["favorited"] != true {
                    detail["relation"]["favorited"] = json!(true);
                    bump_u64(&mut detail["stats"]["favorite"], true);
                }
                page.extra["favorite"] = json!(true);
                touched_relation = true;
            }
            "follow" | "unfollow" => {
                let following = s(&payload["action"]) == "follow";
                if payload["targetMid"].is_null()
                    || num(&detail["authorId"]) == num(&payload["targetMid"])
                {
                    detail["relation"]["following"] = json!(following);
                    touched_relation = true;
                }
            }
            _ => {}
        },
        "pgc.follow" => {
            let follow = payload["follow"] == true;
            detail["pgc"]["following"] = json!(follow);
            if !follow {
                detail["pgc"]["followStatus"] = json!(0);
            }
        }
        "pgc.updateFollowStatus" | "pgc.followStatusUpdate" => {
            detail["pgc"]["following"] = json!(true);
            detail["pgc"]["followStatus"] = payload["status"].clone();
        }
        _ => {}
    }
    if touched_relation {
        page.extra["_relationDirty"] = json!(true);
    }
}
