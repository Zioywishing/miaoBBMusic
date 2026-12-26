use super::*;
fn changes_page(old: &Route, new: &Route) -> bool {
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
        "detail" => a["videoId"] != b["videoId"],
        "live" => a["roomId"] != b["roomId"],
        "space" => a["mid"] != b["mid"],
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
    More,
    Drawer(String),
}
pub(super) enum Event {
    Loaded(u64, crate::model::Result<Page>, bool),
    Extra(u64, crate::model::Result<Value>),
    Mutated(u64, &'static str, crate::model::Result<String>),
    Scenes(u64, u64, &'static str, crate::model::Result<Value>),
    Tile(u64, u64, Value, Value),
    TrackSaved(crate::model::Result<Value>),
    DownloadOptions(u64, u64, crate::model::Result<Value>),
    Snapshot(u64, u64, Value),
    Unread(Value),
    Suggested(u64, String, Value),
    #[cfg(not(target_os = "android"))]
    Plugins(Value),
}
fn library_route(name: &str) -> bool {
    matches!(
        name,
        "favorites"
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
        let mut route = self.screen.route.clone();
        if route.name == "player" {
            route = self
                .media
                .route
                .clone()
                .unwrap_or_else(|| Route::root("home"));
        }
        self.cancel_requests();
        #[cfg(target_os = "android")]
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
        self.request = Some(
            self.runtime
                .spawn(async move {
                    let page = fetch(&host, &route).await;
                    let _ = send.send(Event::Loaded(id, page, false));
                    if let Ok(v) = call(&host, "app.getCoreSnapshot", json!({})).await {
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
    fn cancel_requests(&mut self) {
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
        if self.screen.page.extra["detail"].is_null() {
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
        self.extras = Some(
            self.runtime
                .spawn(async move {
                    let _ = tx.send(Event::Extra(
                        id,
                        catalog::detail_supplement(&host, &route, &extra).await,
                    ));
                })
                .abort_handle(),
        );
    }
    pub(super) fn receive(&mut self, event: Event) {
        match event {
            Event::Loaded(id, result, append) if id == self.generation => {
                let initial = self.loading;
                self.loading = false;
                self.appending = false;
                self.fetching = false;
                match result {
                    Ok(page) => {
                        let name = self.screen.route.name;
                        self.refresh = page
                            .refresh_ms
                            .map(|ms| Instant::now() + Duration::from_millis(ms.max(250)));
                        if append {
                            append_page(self.screen.edit(), page);
                        } else {
                            if name == "login"
                                && self.screen.page.extra["auth"]["status"] == "waiting"
                                && page.extra["auth"]["status"] == "authenticated"
                            {
                                self.scene.clear_text();
                                crate::tile_menu::changed(&self.host, "auth.logout", &Value::Null);
                                for old in &mut self.stack {
                                    old.stale = true
                                }
                                self.auth = page.extra["auth"].clone();
                                self.navigate(Route::root("search"), true);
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
                                self.navigate(r.clone(), false);
                                return;
                            }
                            self.screen.page = page.into();
                            self.screen.stale = false;
                            if matches!(name, "detail" | "player") {
                                if initial
                                    && let Some(Block::Hero(card)) = self.screen.page.blocks.first()
                                {
                                    let a = card.action.clone();
                                    if !self.media.same(&a) {
                                        self.start_media(a);
                                    } else if let Some(ms) =
                                        self.screen.route.params["startMs"].as_u64()
                                    {
                                        self.player.seek(ms);
                                    }
                                }
                                if self.in_stage() {
                                    self.queue.context(&self.screen.page.extra);
                                }
                                self.supplement()
                            }
                            if name == "live"
                                && initial
                                && self.screen.route.params["roomId"].as_u64().is_some()
                                && let Some(Block::Hero(card)) = self.screen.page.blocks.first()
                            {
                                self.start_media(card.action.clone())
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
            Event::Extra(id, result) if id == self.generation => {
                self.extras = None;
                match result {
                    Ok(extra) => {
                        catalog::apply_detail_supplement(self.screen.edit(), extra);
                        if self.in_stage() {
                            self.queue.context(&self.screen.page.extra)
                        }
                    }
                    Err(e) => self.notify(e),
                }
                self.invalidate()
            }
            Event::Scenes(id, job, key, result)
                if id == self.generation && job == self.media.scene_job =>
            {
                self.receive_scene(key, result);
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
                    if v["settings"]["restoreQueueOnLaunch"] == false {
                        self.media.dormant_dismissed = false
                    }
                    self.settings = v["settings"].clone();
                    self.auth = v["auth"].clone();
                    self.invalidate()
                }
            }
            Event::Unread(v) => {
                let count = v["total"].as_u64().unwrap_or_else(|| {
                    v.as_object()
                        .map_or(0, |m| m.values().filter_map(Value::as_u64).sum())
                });
                if self.unread != count {
                    self.unread = count;
                    self.invalidate()
                }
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
            #[cfg(not(target_os = "android"))]
            Event::Plugins(v) => {
                self.media.plugins = v["items"].as_array().cloned().unwrap_or_default();
                self.invalidate()
            }
            Event::Mutated(id, method, result) => {
                let prev = self.mutation.take();
                self.invalidate();
                #[cfg(target_os = "android")]
                if self
                    .processed_document(method, result.as_ref().map(|_| ()).map_err(Clone::clone))
                {
                    return;
                }
                match result {
                    Ok(msg) => {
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
                        for old in &mut self.stack {
                            if library_route(old.route.name)
                                || old.route.name == "detail"
                                || (old.route.name == "home"
                                    && (method.starts_with("blocklist.")
                                        || method.starts_with("auth.")
                                        || method == "settings.update"))
                            {
                                old.stale = true;
                            }
                        }
                        if id != self.generation {
                            return;
                        }
                        match method {
                            "watchLater.add" | "watchLater.remove"
                                if !matches!(
                                    self.screen.route.name,
                                    "later" | "favorites" | "detail"
                                ) => {}
                            "danmaku.send" | "player.downloadBatch" | "downloads.start" => {
                                self.modal = None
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
                                self.unread = 0;
                                self.navigate(Route::root("login"), true)
                            }
                            "favorite.applySelection" => {
                                if !self.back() {
                                    self.load(true)
                                }
                            }
                            "plugins.uninstall" => self.navigate(Route::root("plugins"), true),
                            _ => {
                                if method == "settings.update" {
                                    self.screen.route.params["qualityMenu"] = Value::Null;
                                    let _ = self.queue.handle("queue.refresh", Value::Null, 0);
                                }
                                if method == "blocklist.addKeyword" {
                                    self.screen.route.params["draftPattern"] = Value::Null;
                                }
                                self.load(true)
                            }
                        }
                    }
                    Err(e) => {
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
        let now = Instant::now();
        let changed = changes_page(&self.screen.route, next);
        let interrupted = self.previous.is_some()
            || self.media.transition.is_some()
            || self
                .last_leave
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(240));
        if changed {
            self.last_leave = Some(now)
        }
        self.media.transition = None;
        self.animation = None;
        self.previous = None;
        self.leaving_dialog = None;
        self.outgoing = None;
        changed && !self.reduced && !interrupted
    }
    pub fn navigate(&mut self, mut route: Route, replace: bool) {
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
            if let Some(r) = self.media.route.clone() {
                self.navigate(r, false);
                return;
            }
            if self.queue.dormant_item().is_some() {
                self.media_action("queue.current", Value::Null);
                return;
            }
        }
        if !replace
            && (self.screen.route == route
                || (route.params["freshIdx"].is_null()
                    && route.params["page"].is_null()
                    && self.screen.matches_feed(&route, &self.settings)))
            && matches!(route.name, "home" | "following" | "search")
        {
            if self.scene.scroll("page", |s| {
                s.jump_to([0., 0.])?;
                Ok(())
            }) {
                self.moved()
            } else if route.name == "search" {
                self.focus_search()
            } else {
                self.refresh_page()
            }
            return;
        }
        let changes_view = self.begin_change(&route);
        self.return_page = None;
        let mut new = Screen::new(route);
        // Like Vue's ensureLoaded, switching tabs restores the last successful
        // bucket. Keep browser-style back entries and share the page until
        // pagination mutates it. Explicit refreshes always go to NativeHost.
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
        }
        if new.route.name == "detail" {
            let id = s(&new.route.params["videoId"]);
            if let Some((rect, img, card)) = self.scene.visible_media(id, self.page_viewport()) {
                let mut hero = card;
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
                if changes_view && let Some(img) = img {
                    let snapshot = self.prepared_page.take().zip(self.retained).map(
                        |(mut page, (palette, _))| {
                            let c = page.canvas();
                            c.scale((self.dpr, self.dpr));
                            c.draw_rect(rect, &crate::scene::fill(palette.bg));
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
                            anchor: rect,
                            image: image.clone(),
                            background: p.bg,
                        });
                    }
                    self.media
                        .expand(id.to_owned(), rect, img, false, false, snapshot)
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
        if changes_view && !crate::social_ui::is_drawer(&new.route) {
            self.freeze_page()
        }
        self.screen.offsets = self.scene.offsets();
        let old = std::mem::replace(&mut self.screen, new);
        self.previous = changes_view.then(|| (old.route.clone(), Instant::now()));
        if !replace {
            self.stack.push(old);
            if self.stack.len() > 32 {
                self.stack.remove(0);
            }
        }
        self.reset_input();
        self.offsets = Some(self.screen.offsets.clone());
        if self.screen.stale {
            self.load(false);
        } else {
            self.cancel_requests();
            self.retry = None;
            self.invalidate();
        }
    }
    pub(super) fn back(&mut self) -> bool {
        #[cfg(target_os = "android")]
        if matches!(&self.modal,Some(Modal::Drawer(t)) if t=="extension") {
            self.media_action("player.more", json!("plugins"));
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
            self.set_fullscreen(false);
            return true;
        }
        let Some(prev) = self.stack.pop() else {
            return false;
        };
        let changes_view = self.begin_change(&prev.route);
        if !changes_view || prev.stale || prev.route.name != "home" {
            self.return_page = None;
        }
        let on_stage = self.in_stage();
        let stop = on_stage && self.settings["enableMiniPlayer"] == false;
        let live =
            on_stage && !stop && self.player.status.video_ready && !self.player.status.paused;
        let id = s(&self.screen.route.params["videoId"]).to_owned();
        // A detail page can have a poster before autoplay, with autoplay
        // disabled, or while a different part is playing in the mini bar.
        let cover = if changes_view
            && !id.is_empty()
            && matches!(self.screen.route.name, "detail" | "player")
        {
            let hero = self.scene.visible_media(&id, self.page_viewport());
            let poster = hero
                .as_ref()
                .and_then(|x| x.1.clone())
                .or_else(|| on_stage.then(|| self.media.poster.clone()).flatten());
            hero.map(|x| x.0)
                .or_else(|| {
                    self.media
                        .stage
                        .map(|[x, y, w, h]| Rect::from_xywh(x, y, w, h))
                })
                .zip(poster)
        } else {
            None
        };
        let closing_dialog = changes_view && crate::social_ui::is_drawer(&self.screen.route);
        if changes_view {
            if !closing_dialog {
                self.freeze_page();
            }
            self.previous = Some((self.screen.route.clone(), Instant::now()));
        }
        if stop {
            self.stop_media()
        }
        if let Some((rect, img)) = cover {
            self.media.expand(id, rect, img, true, live, None);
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
        self.reset_input();
        self.invalidate();
        if self.screen.stale {
            self.load(!self.screen.page.blocks.is_empty())
        } else {
            self.refresh = self.screen.page.refresh_ms.map(|_| Instant::now());
            if self.screen.route.name == "detail" && self.screen.page.extra["supplemented"] != true
            {
                self.supplement()
            }
        }
        true
    }
    pub(super) fn refresh_page(&mut self) {
        self.images.retry_failed();
        if self.screen.route.name == "home" {
            let p = &mut self.screen.route.params;
            p["freshIdx"] = json!(p["freshIdx"].as_u64().unwrap_or(1) + 1);
            p["page"] = json!(1);
        }
        self.load(!self.screen.stale)
    }
    fn open_prompt(&mut self, modal: Modal) {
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
        }
    }
    pub(super) fn dismiss(&mut self) {
        self.close_input_session();
        self.suggest_at = None;
        if let Some(old) = self.modal.take()
            && !self.reduced
            && self.drawer_parent.is_none()
        {
            self.popup.hide(old)
        }
        self.return_to_drawer();
        self.editor = Editor::from_route(&self.screen.route);
        self.focus = None;
        self.invalidate()
    }
    fn mutate(&mut self, key: &'static str, payload: Value) {
        if self.mutation.is_some() {
            self.notify("上一项操作正在保存，请稍候再试");
            return;
        }
        self.mutation = Some((key, payload.clone()));
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        let lib = library_route(self.screen.route.name)
            || key.starts_with("settings.")
            || key.starts_with("favorite.")
            || key.starts_with("auth.");
        self.runtime.spawn(async move {
            let res = if key == "player.downloadBatch" {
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
    pub fn dispatch(&mut self, action: Action) {
        if matches!(self.modal, Some(Modal::Menu(..) | Modal::More))
            && !matches!(action, Action::None | Action::Run("ui.dismiss", _))
        {
            self.modal = None;
            if !matches!(
                action,
                Action::Menu(_) | Action::Confirm(..) | Action::Input { .. }
            ) {
                self.return_to_drawer();
            }
            self.invalidate()
        }
        match action {
            Action::Go(r) => self.navigate(r, false),
            Action::Replace(r) => self.navigate(r, true),
            Action::Back => {
                self.back();
            }
            Action::Refresh => self.refresh_page(),
            Action::Menu(items) => {
                self.menu_id = self.menu_id.wrapping_add(1);
                self.focus = None;
                self.scene.scroll("action.menu", |s| {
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
                #[cfg(target_os = "android")]
                if self.pick_document(&submit) {
                    self.return_to_drawer();
                    return;
                }
                self.close_input_session();
                self.suggest_at = None;
                self.editor = Editor::input(initial);
                self.open_prompt(Modal::Input(label, *submit))
            }
            a @ Action::Play { .. } | a @ Action::Live { .. } => self.start_media(a),
            Action::Run(key, v) => match key {
                #[cfg(target_os = "android")]
                _ if key.starts_with("extension.") => self.extension_action(key, v),
                _ if key.starts_with("audioScenes.") => self.audio_scene(key, v),
                "player.downloadBatch" => self.mutate(key, v),
                "ui.loginHint" => self.offer(
                    "请先登录 B 站账号",
                    "去登录",
                    Action::Go(Route::root("login")),
                    3500,
                ),
                "ui.notice" => {
                    if let Some(n) = self.notice.take() {
                        self.invalidate();
                        if Instant::now() < n.expires {
                            self.dispatch(n.action)
                        }
                    }
                }
                "ui.dismiss" => self.dismiss(),
                "ui.submit" => self.submit(),
                "ui.focus" => self.focus_search(),
                "ui.clear" => {
                    self.navigate(Route::root("search"), true);
                    self.focus_search()
                }
                "ui.append" => {
                    self.error = None;
                    self.append()
                }
                "ui.more" => {
                    self.modal = Some(Modal::More);
                    self.invalidate()
                }
                "ui.dismissSessionExpired" => {
                    self.settings["sessionExpired"] = json!(false);
                    self.invalidate()
                }
                "ui.params" | "ui.watch" => {
                    let comments = v.get("commentSort").is_some()
                        || v.get("commentOffset").is_some()
                        || v.get("commentNext").is_some();
                    #[cfg(target_os = "android")]
                    let display =
                        v.get("aspectRatio").is_some() || v.get("mirrorHorizontal").is_some();
                    merge(&mut self.screen.route.params, v);
                    #[cfg(target_os = "android")]
                    if display {
                        self.player.display(
                            s(&self.screen.route.params["aspectRatio"]),
                            self.screen.route.params["mirrorHorizontal"] == true,
                        )
                    }
                    self.invalidate();
                    if comments {
                        self.supplement()
                    }
                }
                "ui.copy" | "ui.openUrl" => {
                    let result = if key == "ui.copy" {
                        copy(s(&v["text"]))
                    } else {
                        open(s(&v["url"]))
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
                    self.dispatch(Action::Menu(crate::tile_menu::buttons(&item, None)));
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
                    self.media_action(key, v)
                }
                _ => self.mutate(key, v),
            },
            Action::None => {}
        }
    }
}
#[cfg(target_os = "android")]
fn copy(text: &str) -> crate::model::Result<()> {
    crate::android::copy_text(text)
}
#[cfg(target_os = "android")]
fn open(url: &str) -> crate::model::Result<()> {
    crate::android::open_url(url)
}
#[cfg(not(target_os = "android"))]
fn copy(text: &str) -> crate::model::Result<()> {
    thread_local! {static CLIP:std::cell::RefCell<Option<arboard::Clipboard>>=const{std::cell::RefCell::new(None)};}
    CLIP.with(|c| {
        let mut clip = c.borrow_mut();
        if clip.is_none() {
            *clip = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?)
        }
        clip.as_mut()
            .unwrap()
            .set_text(text)
            .map_err(|e| e.to_string())
    })
}
#[cfg(not(target_os = "android"))]
fn open(url: &str) -> crate::model::Result<()> {
    let url = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    let host = url.host_str().unwrap_or_default();
    if url.scheme() != "https"
        || !(matches!(host, "bilibili.com" | "b23.tv" | "www.b23.tv")
            || host.ends_with(".bilibili.com"))
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("仅支持 B 站 HTTPS 链接".into());
    }
    let mut child = std::process::Command::new("xdg-open")
        .arg(url.as_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
