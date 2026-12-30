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
pub(super) enum Event {
    Social(
        Value,
        tokio::sync::oneshot::Sender<crate::model::Result<Value>>,
    ),
    Library(library::Decision),
    Downloads(crate::download_batch::Decision),
    Loaded(u64, crate::model::Result<Page>, bool),
    Detail(u64, Box<catalog::DetailEvent>),
    Extra(u64, u64, crate::model::Result<Value>),
    DynamicExtra(u64, u64, crate::model::Result<Value>),
    FocusComment(u64, crate::model::Result<Value>),
    Chapters(u64, crate::model::Result<Value>),
    Posted(u64, u64, Value),
    Mutated(u64, u64, &'static str, crate::model::Result<String>),
    Scenes(u64, u64, &'static str, crate::model::Result<Value>),
    Tile(u64, u64, Value, Value),
    LaterButton(u64, u64, Value, usize, Value),
    TrackSaved(crate::model::Result<Value>),
    DownloadOptions(u64, u64, crate::model::Result<Value>),
    Snapshot(u64, u64, Value),
    Replies(u64, bool, crate::model::Result<Value>),
    Emotes(u64, crate::model::Result<Value>),
    Portal(u64, crate::model::Result<Value>),
    UpdateChecked(u64, Result<crate::updater::CheckOutcome, String>),
    UpdateProgress(u64, u64, u64),
    UpdateDownloaded(u64, Result<PathBuf, String>),
    #[cfg(target_os = "android")]
    ScreenshotSaved(PathBuf, crate::model::Result<()>),
}
pub(super) fn download_controller(send: &UiSender) -> crate::download_batch::Controller {
    let tx = send.clone();
    crate::download_batch::Controller::new(move |decision| tx.send(Event::Downloads(decision)))
}

fn library_controller(send: &UiSender) -> library::Controller {
    let tx = send.clone();
    library::Controller::new(move |decision| tx.send(Event::Library(decision)))
}

impl catalog::SocialOwner for UiSender {
    async fn decide<T: serde::de::DeserializeOwned + Send>(
        &self,
        input: Value,
    ) -> crate::model::Result<T> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        if !self.send(Event::Social(input, tx)) {
            return Err("页面已退出".into());
        }
        let result = rx.await.map_err(|_| "社交请求已取消")??;
        serde_json::from_value(result).map_err(|_| "社交页面数据无效，请重试".into())
    }
}

async fn fetch(
    host: &Host,
    route: &Route,
    plan: (bool, crate::model::Result<catalog::LoadPlan>),
    send: &UiSender,
) -> crate::model::Result<Page> {
    let (library, plan) = plan;
    if library {
        library::load(host, route, &library_controller(send)).await
    } else {
        catalog::load(host, route, plan, send).await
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
        if route.name == "space"
            && (reuse_shared || self.screen.stale)
            && self.screen.page.extra["profile"].is_object()
        {
            route.params["_profile"] = self.screen.page.extra["profile"].clone();
        }
        if reuse_shared {
            let old = &self.screen.page.extra;
            match route.name {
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
        let program = self.scene.script.program();
        let plan = match program.navigation::<bool>(&json!({"op":"source","name":route.name})) {
            Ok(library) => (library, catalog::plan(&program, &route, &self.settings)),
            Err(e) => (false, Err(e.to_string())),
        };
        self.request = Some(
            self.runtime
                .spawn(async move {
                    if route.name == "detail" {
                        let detail = match plan.1 {
                            Ok(_) => catalog::fetch_detail(&host, &route).await,
                            Err(error) => Err(error),
                        };
                        let event = catalog::DetailEvent::Fetched(detail);
                        let _ = send.send(Event::Detail(id, Box::new(event)));
                    } else {
                        let page = fetch(&host, &route, plan, &send).await;
                        let _ = send.send(Event::Loaded(id, page, false));
                    }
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
        let program = self.scene.script.program();
        let plan = match program.navigation::<bool>(&json!({"op":"source","name":route.name})) {
            Ok(library) => (library, catalog::plan(&program, &route, &self.settings)),
            Err(e) => (false, Err(e.to_string())),
        };
        self.request = Some(
            self.runtime
                .spawn(async move {
                    let _ = send.send(Event::Loaded(
                        id,
                        fetch(&host, &route, plan, &send).await,
                        true,
                    ));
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
    pub(super) fn supplement(&mut self) {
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
        let query = match catalog::comment_query(&self.scene.script.program(), &route, &extra) {
            Ok(plan) => plan,
            Err(error) => {
                self.notify(error);
                return;
            }
        };
        self.extras = Some(
            self.runtime
                .spawn(async move {
                    if is_dynamic {
                        let _ = tx.send(Event::DynamicExtra(
                            id,
                            serial,
                            catalog::dynamic_supplement(&host, &route, &extra, query).await,
                        ));
                    } else {
                        let _ = tx.send(Event::Extra(
                            id,
                            serial,
                            catalog::detail_supplement(&host, &route, &extra, query).await,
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
            Event::Downloads(decision) => decision.resolve(&self.scene.script.program()),
            Event::Library(decision) => decision.resolve(&self.scene.script.program()),
            Event::Social(input, response) => {
                if !response.is_closed() {
                    let result = self
                        .scene
                        .script
                        .program()
                        .social(&input)
                        .map_err(|_| "社交页面加载失败，请重试".to_owned());
                    let _ = response.send(result);
                }
            }
            Event::Detail(id, event) if id == self.generation => match *event {
                catalog::DetailEvent::Fetched(result) => {
                    let page = result.and_then(|data| data.present(&self.scene.script.program()));
                    if let Ok(page) = &page
                        && let Some(request) = catalog::DetailEvent::panel_request(page)
                    {
                        let (host, tx) = (self.host.clone(), self.tx.clone());
                        self.request = Some(
                            self.runtime
                                .spawn(async move {
                                    let panel = catalog::detail_panel(&host, request).await;
                                    let event = catalog::DetailEvent::Panel(panel);
                                    let _ = tx.send(Event::Detail(id, Box::new(event)));
                                })
                                .abort_handle(),
                        );
                    }
                    self.receive(engine, Event::Loaded(id, page, false));
                }
                catalog::DetailEvent::Panel(Ok(panel)) => {
                    catalog::DetailEvent::merge_panel(self.screen.edit(), panel);
                    self.invalidate();
                }
                catalog::DetailEvent::Panel(Err(error)) => self.notify(error),
            },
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
                                for old in self.retained_pages.values_mut() {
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
                            if let Some(key) = self.tab_cache.key(&self.screen.route)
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
                    self.queue.context(&self.screen.page.extra);
                    self.invalidate();
                }
            }
            Event::Replies(id, append, result) => self.replies_received(id, append, result),
            Event::FocusComment(id, result) => self.focus_comment_received(id, result),
            Event::Emotes(id, result) => self.emotes_received(id, result),
            Event::Posted(id, ticket, comment) if self.operation == Some(ticket) => {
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
                    Event::Mutated(id, ticket, "comments.post", Ok("评论已发送".into())),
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
            Event::LaterButton(id, menu_id, item, index, state)
                if id == self.generation
                    && menu_id == self.menu_id
                    && item["auth"] == self.auth =>
            {
                if let Some(Modal::Menu(items, _)) = &mut self.modal
                    && let Some(target) = items.get_mut(index)
                    && matches!(target.action, Action::None)
                {
                    *target = crate::tile_menu::later_button(
                        &self.scene.script.program(),
                        &item,
                        Some(&state),
                    )
                    .unwrap_or_else(|error| Button::new(error, Action::None));
                    self.invalidate();
                }
            }
            Event::Tile(id, menu_id, item, state)
                if id == self.generation
                    && menu_id == self.menu_id
                    && item["auth"] == self.auth =>
            {
                if let Some(Modal::Menu(items, _)) = &mut self.modal {
                    let next = match crate::tile_menu::buttons(
                        &self.scene.script.program(),
                        &self.host,
                        &item,
                        Some(&state),
                    ) {
                        Ok(menu) => menu,
                        Err(error) => return self.notify(error),
                    };
                    if *items != next.buttons {
                        *items = next.buttons;
                        self.invalidate()
                    }
                    if let Some(notice) = next.notice {
                        self.notify(notice);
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
                    for old in self.retained_pages.values_mut() {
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
            Event::UpdateChecked(id, result) => self.handle_update_checked(id, result),
            Event::UpdateProgress(id, downloaded, total) => {
                self.handle_update_progress(id, downloaded, total)
            }
            Event::UpdateDownloaded(id, result) => self.handle_update_downloaded(id, result),
            Event::Mutated(id, ticket, method, result) if self.operation == Some(ticket) => {
                let view = json!({"current":id==self.generation,"route":self.screen.route.name,
                    "tab":s(&self.screen.route.params["tab"]),
                    "picking":!s(&self.screen.route.params["pick"]).is_empty(),
                    "posting":self.discussion.sending,"detail":self.screen.page.extra["detail"].is_object()});
                let receipt: writes::Receipt = match self.scene.script.program().writes(
                    &json!({"op":"finish","id":ticket,"success":result.is_ok(),"view":view}),
                ) {
                    Ok(v) => v,
                    Err(error) => {
                        self.invalidate_mutation_domain(method, None, false);
                        self.reset_writes();
                        self.notify(format!("保存结果待确认，{error}"));
                        return;
                    }
                };
                if !receipt.accepted {
                    return;
                }
                self.operation = None;
                self.optimistic = None;
                let prev = self.mutation.take();
                self.invalidate();
                if self.platform.uses_native_document_picker()
                    && self.processed_document(
                        method,
                        result.as_ref().map(|_| ()).map_err(Clone::clone),
                    )
                {
                    return;
                }
                let payload = prev.as_ref().map(|(_, p)| p);
                match result {
                    Ok(msg) => {
                        if receipt.clear_images {
                            self.images.clear_persistent_memory();
                        }
                        if let Some(p) = payload {
                            crate::tile_menu::changed(&self.host, method, p);
                        }
                        if let Some(p) =
                            payload.filter(|p| receipt.undo_block && p.get("mid").is_some())
                        {
                            let author = s(&p["name"]);
                            let msg = if author.is_empty() {
                                msg
                            } else {
                                format!("已屏蔽 UP 主「{author}」")
                            };
                            self.offer(
                                msg,
                                "撤回",
                                Action::Run("blocklist.removeUp", json!({"mid":p["mid"]})),
                                5000,
                            );
                        } else {
                            self.notify(msg);
                        }
                        if receipt.clear_following {
                            self.following.clear();
                        }
                        if receipt.dynamic
                            && let Some(p) = payload
                        {
                            let key = s(&p["dynamicId"]);
                            if !key.is_empty() {
                                self.apply_dynamic_like(key, p["like"] == true);
                            }
                        }
                        self.invalidate_mutation_domain(method, payload, receipt.clear_following);
                        if id != self.generation {
                            return;
                        }
                        if let Some(follow) = receipt.follow
                            && let Some(p) = payload
                        {
                            let mid = resolve_follow_mid(p, &self.screen.page.extra);
                            if !mid.is_empty() {
                                self.apply_follow(&mid, follow);
                            }
                        }
                        if let Some(update) = receipt.update {
                            self.apply_write_update(engine, method, payload, update);
                        } else {
                            self.notify("保存结果待确认");
                        }
                    }
                    Err(e) => {
                        if receipt.expire {
                            for old in self.retained_pages.values_mut() {
                                old.stale = true;
                            }
                        }
                        use writes::Failure;
                        match receipt.failure {
                            Some(Failure::Rollback)
                                if receipt.rollback.is_some() && payload.is_some() =>
                            {
                                if let (Some(rb), Some(p)) = (receipt.rollback, payload) {
                                    self.patch_write(rb, p);
                                    self.notify(format!("操作失败，已恢复：{e}"));
                                }
                            }
                            Some(Failure::Draft) => {
                                self.discussion.sending = false;
                                self.discussion.failed = true;
                                self.notify(e);
                            }
                            Some(Failure::Retry) => {
                                if let Some((m, p)) = prev {
                                    self.modal = Some(Modal::Confirm(
                                        format!("{e}。重试？"),
                                        Action::Run(m, p),
                                    ));
                                } else {
                                    self.notify(e);
                                }
                            }
                            _ => self.notify(e),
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
        let router::Change{changed,gallery,leave}=match self.scene.script.program().navigation(
            &json!({"op":"change","from":router::identity(&self.screen.route),"to":router::identity(next)})) {
            Ok(value)=>value,Err(e)=>{self.notify(e.to_string());return false;}
        };
        if leave {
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
    pub(crate) fn navigate(&mut self, engine: &mut UiEngine, mut route: Route, replace: bool) {
        // Recognize a Home tab re-tap even during loading or after a refresh
        // has added pagination parameters to the current route.
        let home_tab = self.screen.route.name == "home" && route == Route::root("home");
        let program = self.scene.script.program();
        let target:router::Target=match program.navigation(&json!({
            "op":"target","to":router::identity(&route),"authenticated":self.auth["status"]=="authenticated",
            "categories":self.settings["showHomeCategories"]==true,"last":self.settings["lastFeedCategory"],
            "session":self.media.route.is_some(),"dormant":route.name=="player" && self.queue.dormant_item().is_some()
        })){
            Ok(value)=>value,Err(e)=>{self.notify(e.to_string());return;}
        };
        if let Some(patch) = target.patch {
            merge(&mut route.params, patch)
        }
        if replace && self.switch_following(engine, &route) {
            return;
        }
        match target.resume.as_deref() {
            Some("session") => {
                if let Some(mut media) = self.media.route.clone() {
                    if let Some(params) = media.params.as_object_mut() {
                        params.remove("startMs");
                    }
                    self.navigate(engine, media, false);
                    return;
                }
            }
            Some("queue") => {
                self.media_action(engine, "queue.current", Value::Null);
                return;
            }
            _ => {}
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
        if new.route.name == "space"
            && self.screen.route.name == "space"
            && self.reuse_profile(&new.route)
        {
            let profile = self.screen.page.extra["profile"].clone();
            Rc::make_mut(&mut new.page).extra["profile"] = profile;
        }
        // Like Vue's ensureLoaded, switching primary tabs restores the last
        // successful bucket for home, following, and me.
        if !replace
            && new.route.name == "home"
            && new.route.params["freshIdx"].is_null()
            && new.route.params["page"].is_null()
            && let Some(saved) = self
                .retained_pages
                .values()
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
            match program.navigation::<router::Push>(
                &json!({"op":"push","from":router::identity(&old.route)}),
            ) {
                Ok(token) => {
                    if let Some(id) = token.evict {
                        self.retained_pages.remove(&id);
                    }
                    self.retained_pages.insert(token.id, old);
                }
                Err(e) => {
                    self.screen = old;
                    self.notify(e.to_string());
                    return;
                }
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
        use router::Back;
        let response=self.scene.script.program().navigation::<Back>(&json!({
            "op":"back","extension":matches!(&self.modal, Some(Modal::Drawer(t)) if t=="extension"),
            "modal":self.modal.is_some(),"editing":self.editor.active,"pip":self.pip,"fullscreen":self.fullscreen(),
            "locked":self.media.locked,"thread":self.discussion.thread.is_some(),"image":self.screen.route.name=="image"
        }));
        let prev = match response {
            Err(e) => {
                self.notify(e.to_string());
                return true;
            }
            Ok(Back::Host) => return false,
            Ok(Back::Plugins) => {
                self.media_action(engine, "player.more", json!("plugins"));
                return true;
            }
            Ok(Back::Dismiss) => {
                self.dismiss();
                return true;
            }
            Ok(Back::Blur) => {
                self.blur();
                return true;
            }
            Ok(Back::Dock) => {
                self.set_pip(false);
                return true;
            }
            Ok(Back::Lock) => {
                self.media.show();
                self.invalidate();
                return true;
            }
            Ok(Back::Window) => {
                self.set_fullscreen(false);
                return true;
            }
            Ok(Back::Thread) => {
                self.thread_back();
                return true;
            }
            Ok(Back::Pop { id }) => match self.retained_pages.remove(&id) {
                Some(prev) => prev,
                None => {
                    self.notify("页面已失效");
                    return true;
                }
            },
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
        self.live_chat.network_changed(available);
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
        let Some(commands::Close { mode, abort }) = self.command(json!({"op":"close",
            "open":self.modal.is_some(),"update":matches!(self.modal,Some(Modal::Update(_))),
            "parent":self.drawer_parent.is_some(),"playing":self.media.playing(),
            "animate":animate,"reduced":self.reduced}))
        else {
            return;
        };
        if abort {
            self.updater.abort_download();
        }
        let old = self.modal.take();
        if old.is_some() && !matches!(mode, commands::Mode::Restore) {
            self.drawer_parent = None;
        }
        match mode {
            commands::Mode::Keep => return,
            commands::Mode::Cancel => self.popup.cancel(),
            commands::Mode::Animate => {
                if let Some(old) = old {
                    self.popup.hide(old);
                }
            }
            commands::Mode::Restore => self.return_to_drawer(),
        }
        self.invalidate();
    }
    pub(super) fn dismiss(&mut self) {
        match self.command::<commands::Dismiss>(json!({"op":"dismiss","composer":self.discussion.composer.is_some(),"sending":self.discussion.sending})){
            Some(commands::Dismiss::Composer)=>{self.close_comment(true);return;}
            None|Some(commands::Dismiss::Keep)=>return,
            Some(commands::Dismiss::Modal)=>{}
        }
        self.close_input_session();
        self.close_modal(true);
        self.editor = Editor::from_route(&self.screen.route);
        self.focus = None;
        self.invalidate()
    }
    pub(super) fn mutate(&mut self, key: &'static str, payload: Value) {
        let response = match self.begin_write(key, &payload) {
            Ok(v) => v,
            Err(e) => {
                self.notify(e.to_string());
                return;
            }
        };
        let (ticket, service, patch) = match response {
            writes::Begin::Duplicate => return,
            writes::Begin::Busy => {
                self.notify("上一项操作正在保存，请稍候再试");
                return;
            }
            writes::Begin::Submit { id, service, patch } => (id, service, patch),
        };
        if let Some(patch) = patch {
            if self.patch_write(patch, &payload) {
                self.optimistic = Some(ticket)
            } else if let Err(error) = self
                .scene
                .script
                .program()
                .writes::<()>(&json!({"op":"unchanged","id":ticket}))
            {
                self.reset_writes();
                self.notify(error.to_string());
                return;
            }
        }
        self.operation = Some(ticket);
        self.mutation = Some((key, payload.clone()));
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        use writes::Service;
        let live_post = matches!(&service, Service::Chat)
            .then(|| crate::live_chat::prepare(&self.scene.script.program(), &payload));
        self.runtime.spawn(async move {
            let res = match service {
                Service::Post => match call(&host, key, payload).await {
                    Ok(mut data) => {
                        let _ = send.send(Event::Posted(id, ticket, data["comment"].take()));
                        return;
                    }
                    Err(error) => Err(error),
                },
                Service::Batch => {
                    crate::download_batch::start(&host, payload, &download_controller(&send)).await
                }
                Service::Download => {
                    crate::download_batch::start(
                        &host,
                        json!({"items":[payload]}),
                        &download_controller(&send),
                    )
                    .await
                }
                Service::Danmaku => call(&host, key, payload).await.map(|_| "弹幕已发送".into()),
                Service::Chat => match live_post {
                    Some(Ok(post)) => crate::live_chat::send(&host, payload, post).await,
                    Some(Err(error)) => Err(error),
                    None => Err("缺少直播弹幕请求".into()),
                },
                Service::Library => {
                    library::run(&host, key, payload, &library_controller(&send)).await
                }
                Service::Catalog => catalog::run(&host, key, payload).await,
            };
            let _ = send.send(Event::Mutated(id, ticket, key, res));
        });
    }
    pub(crate) fn dispatch(&mut self, engine: &mut UiEngine, action: Action) {
        if matches!(self.modal, Some(Modal::Menu(..))) {
            let kind = match &action {
                Action::None => "none",
                Action::Menu(_) => "menu",
                Action::Confirm(..) => "confirm",
                Action::Input { .. } => "input",
                _ => "command",
            };
            match self.command::<commands::Menu>(json!({"op":"menu","kind":kind,"dismiss":matches!(action,Action::Run("ui.dismiss",_))})){
                Some(commands::Menu::Keep)=>{},
                Some(commands::Menu::Replace)=>{self.modal.take();self.invalidate();}
                Some(commands::Menu::Close)=>self.close_modal(true),
                None=>return,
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
                        *button = match crate::tile_menu::later_button(
                            &self.scene.script.program(),
                            &item,
                            None,
                        ) {
                            Ok(pending) => pending,
                            Err(error) => return self.notify(error),
                        };
                        let (tx, host, id, menu) = (
                            self.tx.clone(),
                            self.host.clone(),
                            self.generation,
                            self.menu_id,
                        );
                        self.runtime.spawn(async move {
                            let state = crate::tile_menu::state(&host, &item).await;
                            let _ = tx.send(Event::LaterButton(id, menu, item, index, state));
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
                if self.pick_document(engine, &submit) {
                    self.return_to_drawer();
                    return;
                }
                self.close_input_session();
                self.editor = Editor::input(initial);
                self.open_prompt(Modal::Input(label, *submit))
            }
            a @ Action::Play { .. } | a @ Action::Live { .. } => self.start_media(engine, a),
            Action::Run(key, v) => self.run_command(engine, key, v),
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
        let event = json!({"op":"invalidate","method":method,"following":changes_following,
            "video":payload.map(|p|s(&p["videoId"])).unwrap_or_default()});
        match self
            .scene
            .script
            .program()
            .navigation::<router::Invalidation>(&event)
        {
            Ok(changes) => {
                self.tab_cache.discard(changes.expire);
                for id in changes.stale {
                    if let Some(view) = self.retained_pages.get_mut(&id) {
                        view.stale = true;
                    }
                }
            }
            Err(e) => {
                self.notify(e.to_string());
                self.tab_cache.clear();
                for view in self.retained_pages.values_mut() {
                    view.stale = true;
                }
            }
        }
    }

    fn try_in_page_replace(&mut self, _engine: &mut UiEngine, route: &Route) -> bool {
        let event = json!({"op":"replace","from":router::identity(&self.screen.route),"to":router::identity(route),
            "ready":!self.screen.stale&&!self.fetching,"detail":!self.screen.page.extra["detail"].is_null()});
        let plan: router::Replace = match self.scene.script.program().navigation(&event) {
            Ok(plan) => plan,
            Err(e) => {
                self.notify(e.to_string());
                return true;
            }
        };
        let applied = match plan.local.as_deref() {
            Some("later") => self.apply_local_later_filter(route),
            Some("downloads") => self.apply_local_downloads_tab(route),
            Some("timeline") => self.apply_local_timeline_date(route),
            Some("folder") => self.apply_local_favorites_folder(route),
            Some("history") => self.apply_local_history_filter(route),
            _ => false,
        };
        if applied {
            return true;
        }
        if matches!(plan.mode, router::ReplaceMode::Retain) {
            self.detail_part_switch = plan.part;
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
        if !matches!(plan.mode, router::ReplaceMode::Cache) {
            return false;
        }
        let current_offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        if !self.screen.stale
            && !self.loading
            && !self.fetching
            && self.error.is_none()
            && let Some(old_key) = self.tab_cache.key(&self.screen.route)
        {
            self.tab_cache
                .insert(old_key, self.screen.page.clone(), current_offsets.clone());
        }
        let preserved_rails: Vec<(&'static str, [f32; 2])> = HORIZONTAL_RAILS
            .iter()
            .filter_map(|&k| current_offsets.get(k).copied().map(|v| (k, v)))
            .collect();

        let new_key = self.tab_cache.key(route);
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

    fn apply_local_later_filter(&mut self, route: &Route) -> bool {
        self.apply_library_view(route)
    }

    fn apply_local_timeline_date(&mut self, route: &Route) -> bool {
        self.apply_library_view(route)
    }

    fn apply_local_downloads_tab(&mut self, route: &Route) -> bool {
        self.apply_library_view(route)
    }

    fn apply_local_favorites_folder(&mut self, route: &Route) -> bool {
        self.apply_library_view(route)
    }

    fn apply_local_history_filter(&mut self, route: &Route) -> bool {
        self.apply_library_view(route)
    }

    fn apply_library_view(&mut self, route: &Route) -> bool {
        let result = library::local_view(
            &self.scene.script.program(),
            &self.screen.route,
            route,
            &self.screen.page,
        );
        let (page, reset) = match result {
            Ok(Some(view)) => view,
            Ok(None) => return false,
            Err(error) => {
                self.notify(error);
                return true;
            }
        };
        let mut offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
        if reset {
            offsets.insert("page", [0., 0.]);
        }
        self.screen.route = route.clone();
        self.screen.page = Rc::new(page);
        self.offsets = Some(offsets);
        self.focus = None;
        self.hover = None;
        self.invalidate();
        true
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
    pub(super) fn reset_writes(&mut self) {
        if let Err(e) = self
            .scene
            .script
            .program()
            .writes::<()>(&json!({"op":"reset"}))
        {
            eprintln!("{e}")
        }
        self.operation = None;
        self.optimistic = None;
        self.mutation = None;
    }
    // Apply a typed projection to native retained handles. The VM decides
    // which projection is current, including whether a request needs a retry.
    fn apply_write_update(
        &mut self,
        engine: &mut UiEngine,
        method: &'static str,
        payload: Option<&Value>,
        update: writes::Update,
    ) {
        use writes::Update::*;
        let applied = match update {
            Retain => return,
            Reload => false,
            CommentLike => {
                if let Some(p) = payload {
                    self.apply_comment_like(p, p["liked"] == true);
                }
                return;
            }
            Comments => {
                if let Some(p) = payload {
                    self.comment_changed(method, p);
                }
                return;
            }
            Detail => payload.is_some_and(|p| {
                patch_detail_mutation(self.screen.edit(), method, p);
                true
            }),
            Pgc => {
                payload.is_some_and(|p| patch_favorites_pgc_mutation(self.screen.edit(), method, p))
            }
            LaterAdd | LaterDelete => {
                let queued = matches!(update, LaterAdd);
                let page = self.screen.edit();
                page.extra["detail"]["relation"]["watchLater"] = json!(queued);
                page.extra["watchLater"] = json!(queued);
                page.extra["_relationDirty"] = json!(true);
                return;
            }
            LaterRemove => {
                let changed = payload.is_some_and(|p| patch_later_remove(self.screen.edit(), p));
                if changed {
                    self.tab_cache.invalidate_prefix("later");
                }
                changed
            }
            History => payload.is_some_and(|p| patch_history_remove(self.screen.edit(), p)),
            Local => payload.is_some_and(|p| patch_local_favorite_remove(self.screen.edit(), p)),
            Cloud => {
                let params = self.screen.route.params.clone();
                payload.is_some_and(|p| patch_cloud_favorite_remove(self.screen.edit(), &params, p))
            }
            Search => payload.is_some_and(|p| patch_search_history_remove(self.screen.edit(), p)),
            Block => {
                let route = self.screen.route.name;
                payload
                    .is_some_and(|p| patch_blocklist_remove(self.screen.edit(), route, method, p))
            }
            Close => {
                self.close_modal(true);
                return;
            }
            Chat => {
                if let Some(p) = payload
                    && let Err(error) =
                        self.live_chat
                            .sent(&self.scene.script.program(), &self.auth, p)
                {
                    self.notify(error);
                }
                return;
            }
            Logout => {
                self.scene.clear_text();
                if let Err(err) = self
                    .scene
                    .script
                    .program()
                    .navigation::<()>(&json!({"op":"clear"}))
                {
                    self.notify(err.to_string());
                }
                self.retained_pages.clear();
                self.auth = Value::Null;
                self.tab_cache.clear();
                self.reset_account_views();
                self.need_snapshot = true;
                self.navigate(engine, Route::root("login"), true);
                return;
            }
            Back => self.back(engine),
            Settings => {
                self.need_snapshot = true;
                self.screen.route.params["qualityMenu"] = Value::Null;
                let _ = self.queue.handle("queue.refresh", Value::Null, 0);
                false
            }
            Keyword => {
                self.screen.route.params["draftPattern"] = Value::Null;
                false
            }
            Import => {
                self.need_snapshot = true;
                false
            }
        };
        if !applied {
            self.load(true);
        }
    }

    fn begin_write(&self, method: &str, p: &Value) -> Result<writes::Begin> {
        let extra = &self.screen.page.extra;
        let detail = &extra["detail"];
        let series = &detail["pgc"];
        let season = num(&p["seasonId"]);
        let row = if season != 0 && self.screen.route.name == "favorites" {
            extra["items"]
                .as_array()
                .and_then(|items| items.iter().find(|item| num(&item["seasonId"]) == season))
        } else {
            None
        };
        let mid = resolve_follow_mid(p, extra);
        let before = if method.starts_with("pgc.") {
            series["following"].as_bool()
        } else if mid == writes::decimal(&detail["authorId"]) {
            detail["relation"]["following"].as_bool()
        } else {
            None
        };
        self.scene.script.program().writes(&json!({
            "op":"begin","route":self.screen.route.name,"tab":s(&self.screen.route.params["tab"]),
            "method":method,"posting":self.discussion.sending,"detail":detail.is_object(),"action":s(&p["action"]),
            "rpid":num(&p["rpid"]).to_string(),"seasonId":season.to_string(),"mid":mid,
            "videoId":s(&p["videoId"]),"dynamicId":s(&p["dynamicId"]),
            "like":p["like"]==true,"liked":p["liked"]==true,"follow":p["follow"]==true,
            "status":p["status"].as_u64(),"wasLiked":detail["relation"]["liked"].as_bool(),
            "wasFollowing":before,"wasStatus":row.unwrap_or(series)["followStatus"].as_u64()
        }))
    }

    fn patch_write(&mut self, patch: writes::Patch, original: &Value) -> bool {
        use writes::Field;
        let on = patch.value == true;
        let id = &patch.id;
        match patch.field {
            Field::Comment => self.apply_comment_like(original, on),
            Field::Dynamic => self.apply_dynamic_like(id, on),
            Field::Following => self.apply_follow(id, on),
            Field::Video | Field::Season | Field::Status => {
                let apply = |page: &mut Page| {
                    let detail = &page.extra["detail"];
                    if matches!(patch.field, Field::Video) {
                        if !detail.is_object()
                            || !(detail["bvid"] == *id || page.extra["videoId"] == *id)
                        {
                            return false;
                        }
                        patch_detail_mutation(
                            page,
                            "video.interact",
                            &json!({"videoId":id,"action":if on{"like"}else{"unlike"}}),
                        );
                        return true;
                    }
                    let is_status = matches!(patch.field, Field::Status);
                    let args = json!({"seasonId":id,"follow":on,"status":patch.value});
                    if !detail.is_object() {
                        return is_status
                            && patch_favorites_pgc_mutation(page, "pgc.followStatusUpdate", &args);
                    }
                    if writes::decimal(&detail["pgc"]["seasonId"]) != *id {
                        return false;
                    }
                    patch_detail_mutation(
                        page,
                        if is_status {
                            "pgc.updateFollowStatus"
                        } else {
                            "pgc.follow"
                        },
                        &args,
                    );
                    if let Some(prev) = patch.previous_follow {
                        page.extra["detail"]["pgc"]["following"] = json!(prev)
                    }
                    if let Some(prev) = patch.previous_status {
                        page.extra["detail"]["pgc"]["followStatus"] = json!(prev)
                    }
                    true
                };
                let mut changed = apply(self.screen.edit());
                for old in self.retained_pages.values_mut() {
                    changed |= apply(old.edit());
                }
                self.tab_cache
                    .for_each_page_mut(|page| changed |= apply(page));
                changed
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
        for old in self.retained_pages.values_mut() {
            changed |= patch_page_comment_like(old.edit(), &p, rpid, liked);
        }
        self.tab_cache.for_each_page_mut(|page| {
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
        for old in self.retained_pages.values_mut() {
            changed |= patch_dynamic_like(old.edit(), dyn_id, like);
        }
        self.tab_cache.for_each_page_mut(|page| {
            changed |= patch_dynamic_like(page, dyn_id, like);
        });
        changed
    }

    fn apply_follow(&mut self, mid: &str, following: bool) -> bool {
        let mut changed = false;
        changed |= patch_page_follow(self.screen.edit(), mid, following);
        for old in self.retained_pages.values_mut() {
            changed |= patch_page_follow(old.edit(), mid, following);
        }
        self.tab_cache.for_each_page_mut(|page| {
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
            if num(&item["target"]["rpid"]) == rpid && item["target"]["liked"] != json!(liked) {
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
    if page.extra["article"].is_object()
        && patch_dynamic_item(&mut page.extra["article"], dyn_id, like)
    {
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
        let target_val = mid
            .parse::<u64>()
            .map(|n| json!(n))
            .unwrap_or_else(|_| json!(mid));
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
    let matches_mid = |v: &Value| v.as_u64().is_some_and(|n| n.to_string() == mid) || s(v) == mid;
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
                        if let Action::Run("pgc.followStatusUpdate" | "pgc.updateFollowStatus", p) =
                            &btn.action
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
            && [s(&item["videoId"]), s(&item["bvid"]), s(&item["id"])].contains(&target_vid))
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
                && [s(&item["videoId"]), s(&item["bvid"]), s(&item["id"])].contains(&target_vid))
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
        .filter(|b| matches!(b, Block::Row { action: Action::Go(r), .. } if r.name == "detail"))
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
                && [s(&item["bvid"]), s(&item["videoId"]), s(&item["id"])].contains(&target_vid))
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
