use super::*;
use crate::app::layout_metrics as chrome;
use crate::projections::num;
use std::rc::Rc;

pub(super) struct Screen {
    pub route: Route,
    pub fields: Value,
    pub page: std::rc::Rc<Page>,
    pub offsets: Offsets,
    pub stale: bool,
}
impl Screen {
    pub(super) fn projection(&self) -> Route {
        let mut route = self.route.clone();
        merge(&mut route.params, self.fields.clone());
        route
    }
    pub(super) fn param(&self, key: &str) -> &Value {
        self.fields.get(key).unwrap_or(&self.route.params[key])
    }
    pub fn edit(&mut self) -> &mut Page {
        std::rc::Rc::make_mut(&mut self.page)
    }

    fn feed(&self, id: u64) -> Value {
        json!({"name":self.route.name,"id":id,"stale":self.stale,"category":self.page.extra["category"],
            "categories":self.page.extra["showHomeCategories"],
            "grid":!self.page.cards().is_empty()})
    }
    pub fn new(route: Route) -> Self {
        Self {
            route,
            fields: Value::Null,
            page: Default::default(),
            offsets: Offsets::new(),
            stale: true,
        }
    }
}
pub(super) enum Event {
    Decision(crate::bindings::Decision),
    Downloads(crate::download_batch::Decision),
    Loaded(u64, crate::model::Result<Page>, bool),
    Detail(u64, Box<catalog::DetailEvent>),
    Extra(u64, u64, crate::model::Result<Value>),
    DynamicExtra(u64, u64, crate::model::Result<Value>),
    FocusComment(u64, crate::model::Result<Value>),
    Chapters(u64, crate::model::Result<Value>),
    Posted(u64, u64, Value),
    Mutated(u64, u64, &'static str, crate::model::Result<String>),
    Scenes(u64, u64, u64, &'static str, crate::model::Result<Value>),
    TileFacts(u64, Value, Value),
    DownloadOptions(u64, crate::model::Result<Value>, Option<Value>),
    Snapshot(u64, Value, Value),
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

fn request_controller(send: &UiSender) -> crate::bindings::Controller {
    let tx = send.clone();
    crate::bindings::Controller::new(move |decision| tx.send(Event::Decision(decision)))
}

impl catalog::CatalogOwner for UiSender {
    async fn ask<T: Send + 'static>(
        &self,
        f: impl FnOnce(&crate::bindings::Program) -> crate::model::Result<T> + Send + 'static,
    ) -> crate::model::Result<T> {
        request_controller(self).owner(f).await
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
        library::load(host, route, &request_controller(send)).await
    } else {
        catalog::load(host, route, plan, send).await
    }
}
fn crop_stage_snapshot(pic: &sk::Picture, rect: Rect, dpr: f32) -> Option<sk::Image> {
    let scale = if dpr.is_finite() && dpr > 0.0 {
        dpr
    } else {
        1.0
    };
    let pw = (rect.width() * scale).round() as i32;
    let ph = (rect.height() * scale).round() as i32;
    if pw <= 0 || ph <= 0 || i64::from(pw) * i64::from(ph) > super::cover::MAX_PIXELS {
        return None;
    }
    let info = sk::ImageInfo::new_n32_premul((pw, ph), None);
    let props = crate::surface_props();
    let mut surface = sk::surfaces::raster(&info, None, Some(&props))?;
    let c = surface.canvas();
    c.clear(sk::Color::BLACK);
    c.scale((scale, scale));
    c.translate((-rect.left, -rect.top));
    c.draw_picture(pic, None, None);
    Some(surface.image_snapshot())
}

fn append_page(page: &mut Page, mut more: Page) {
    let previous = page.next.take();
    if previous != more.next {
        page.next = more.next.take()
    }
    page.posts.append(&mut more.posts);
    page.messages.append(&mut more.messages);
    page.activity.append(&mut more.activity);
    page.folders.videos.append(&mut more.folders.videos);
    for key in ["items", "dynamics"] {
        if let Some(items) = more.extra.get_mut(key).and_then(Value::as_array_mut) {
            if let Some(old) = page.extra[key].as_array_mut() {
                old.append(items);
            } else if page.extra[key].is_null() {
                page.extra[key] = Value::Array(std::mem::take(items));
            }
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
    page.issues.append(&mut more.issues);
    if let Some(fresh) = more.clips {
        if let Some(existing) = &mut page.clips {
            let mut keys = existing
                .iter()
                .map(|c| media_key(c).to_owned())
                .filter(|key| !key.is_empty())
                .collect::<std::collections::HashSet<_>>();
            existing.extend(
                fresh
                    .into_iter()
                    .filter(|c| media_key(c).is_empty() || keys.insert(media_key(c).to_owned())),
            );
        } else {
            page.clips = Some(fresh);
        }
    }
}
impl App {
    pub(super) fn load(&mut self, retain: bool) {
        self.load_with_hints(retain, false);
    }

    fn load_with_hints(&mut self, retain: bool, reuse_shared: bool) {
        use router::{Inbox, Source};
        let request = self.load_request(reuse_shared);
        self.cancel_requests();
        let (route, options, resources) = match request {
            Ok(request) => request,
            Err(error) => {
                self.error = Some(error.to_string());
                self.error_phase = Some(if retain {
                    crate::bindings::ui_intents::LoadFailurePhase::Refresh
                } else {
                    crate::bindings::ui_intents::LoadFailurePhase::Initial
                });
                self.retry = Some(Action::Refresh);
                self.invalidate();
                return;
            }
        };
        if options.portal {
            self.ensure_portal(false);
        }
        if !matches!(options.inbox, Inbox::None) {
            self.inbox.load_epoch = self.inbox.epoch;
            if matches!(options.inbox, Inbox::Restore) {
                self.screen.edit().extra["unread"] = self.inbox.counts.clone();
            }
        }
        if matches!(options.source, Source::Extension) {
            self.error = None;
            self.error_phase = None;
            self.retry = None;
            self.load_extension_page(&route);
            self.invalidate();
            return;
        }
        if !self.page_event("start", retain) {
            return;
        }
        self.error = None;
        self.error_phase = None;
        self.refresh = None;
        self.retry = None;
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        if let Err(e) = self.start_read() {
            self.page_event("resolved", false);
            self.error = Some(e.to_string());
            self.error_phase = Some(if retain {
                crate::bindings::ui_intents::LoadFailurePhase::Refresh
            } else {
                crate::bindings::ui_intents::LoadFailurePhase::Initial
            });
            self.retry = Some(Action::Refresh);
            return;
        }
        let revision = self.session_read.clone();
        let fetch_snapshot = options.snapshot;
        self.need_snapshot = false;
        let program = self.scene.script.program();
        let detail = matches!(options.source, Source::Detail);
        let plan = (
            matches!(options.source, Source::Library),
            catalog::plan(&program, &route, &self.settings, resources)
                .and_then(|p| p.submit(|category| self.settings_io.category(category))),
        );
        self.request = Some(
            self.runtime
                .spawn(async move {
                    if detail {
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
        if !self.page_event("append", false) {
            return;
        }
        self.error = None;
        self.error_phase = None;
        self.retry = None;
        self.invalidate();
        let (host, send, id) = (self.host.clone(), self.tx.clone(), self.generation);
        let program = self.scene.script.program();
        let plan = match program.navigation::<bool>(&json!({"op":"source","name":route.name})) {
            Ok(library) => (
                library,
                catalog::plan(&program, &route, &self.settings, Default::default())
                    .and_then(|p| p.submit(|category| self.settings_io.category(category))),
            ),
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
        self.page_event("cancel", false);
        for task in [&mut self.request, &mut self.extras] {
            if let Some(handle) = task.take() {
                handle.abort()
            }
        }
        self.error = None;
        self.error_phase = None;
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
        let is_dynamic = matches!(self.screen.route.name, "dynamic" | "article");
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
            self.screen.projection(),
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
        if extra["detail"].is_null() || !self.scene.preferences.chapters {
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
            Event::Decision(decision) => decision.resolve(&self.scene.script.program()),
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
                catalog::DetailEvent::Panel(panel) => {
                    if catalog::DetailEvent::merge_panel(self.screen.edit(), panel) {
                        self.invalidate();
                    }
                }
            },
            Event::Loaded(id, result, append) if id == self.generation => {
                let plan = match self.delivery(id, &result, append) {
                    Ok(Some(plan)) => plan,
                    Ok(None) => return,
                    Err(e) => {
                        self.page_event("resolved", false);
                        self.notify(e.to_string());
                        return;
                    }
                };
                if !self.page_event("resolved", false) {
                    return;
                }
                match result {
                    Ok(mut page) => {
                        self.error = None;
                        self.error_phase = None;
                        self.retry = None;
                        self.refresh = plan.refresh.as_ref().and_then(|ms| {
                            crate::motion::now()
                                .checked_add(Duration::from_millis(ms.parse().ok()?))
                        });
                        if append {
                            append_page(self.screen.edit(), page);
                        } else {
                            if page.extra["auth"].is_object() {
                                let login = plan.login;
                                let stamp = self.session_read.clone();
                                let plan = match self.observe_session(
                                    engine,
                                    if login { "login" } else { "page" },
                                    page.extra["auth"].clone(),
                                    &page.extra["settings"],
                                    &stamp,
                                ) {
                                    Ok(plan) => plan,
                                    Err(message) => {
                                        self.notify(message);
                                        return;
                                    }
                                };
                                if plan.stale {
                                    self.load(true);
                                    return;
                                }
                                if plan.redirect.as_deref() == Some("search") {
                                    self.need_snapshot = true;
                                    self.navigate(engine, Route::root("search"), true);
                                    return;
                                }
                                if page.extra["settings"].is_object() {
                                    page.extra["settings"] = self.settings.clone();
                                }
                            }
                            if plan.jump
                                && let Some((_, Action::Go(r))) =
                                    page.link.as_ref().and_then(|v| v.target.as_ref())
                            {
                                self.navigate(engine, r.clone(), false);
                                return;
                            }
                            let old = &self.screen.page.extra;
                            for key in &plan.copy {
                                if !old[key].is_null() {
                                    if key == "folders" {
                                        page.folders
                                            .nodes
                                            .clone_from(&self.screen.page.folders.nodes);
                                        page.folders
                                            .create
                                            .clone_from(&self.screen.page.folders.create);
                                    }
                                    page.extra[key] = old[key].clone();
                                }
                            }
                            if plan.carry_relation {
                                page.extra["detail"]["relation"] =
                                    old["detail"]["relation"].clone();
                            }
                            self.screen.page = page.into();
                            self.screen.stale = false;
                            if let Some(key) = self.tab_cache.key(&self.screen.route)
                                && plan.cache
                            {
                                self.tab_cache.insert(
                                    key,
                                    self.screen.page.clone(),
                                    self.scene.offsets(),
                                );
                            }
                            if plan.inbox {
                                self.inbox_loaded(false);
                            }
                            if plan.watch {
                                if plan.play
                                    && let Some(card) = self.screen.page.poster.as_ref()
                                {
                                    let a = card.action.clone();
                                    if !self.matches_media(&a) {
                                        self.start_media(engine, a);
                                    } else if plan.seek
                                        && let Action::Play { start_ms, .. } = a
                                    {
                                        // Use the same duration check as a fresh start.
                                        self.player.seek(start_ms);
                                    }
                                }
                                if self.in_stage() {
                                    self.queue.context(&self.screen.page.extra);
                                }
                            }
                            if plan.supplement {
                                self.supplement();
                            }
                            if plan.chapters {
                                self.fetch_chapters();
                            }
                            if plan.focus {
                                self.ensure_focus_comment();
                            }
                            if plan.live
                                && let Some(card) = self.screen.page.poster.as_ref()
                            {
                                let card_action = card.action.clone();
                                let card_title = card.title.clone();
                                let card_cover = card.cover.clone();
                                let room_id = num(&self.screen.page.extra["room"]["roomId"]);
                                let short_id = num(&self.screen.page.extra["room"]["shortId"]);
                                let event = json!({"op":"room","room":room_id.to_string(),"short":short_id.to_string(),
                                    "available":matches!(card_action,Action::Live{..})});
                                match self
                                    .scene
                                    .script
                                    .program()
                                    .player::<String>(&event)
                                    .as_deref()
                                {
                                    Ok("update") => {
                                        self.media.title = card_title;
                                        self.media.cover = card_cover;
                                        self.media.current = Some(card_action);
                                        if let Some(route) = &mut self.media.route
                                            && room_id > 0
                                        {
                                            route.params["roomId"] = json!(room_id);
                                        }
                                    }
                                    Ok("start") => self.start_media(engine, card_action),
                                    Ok("stop") => self.stop_media(),
                                    Err(e) => self.notify(e.to_string()),
                                    _ => {}
                                }
                            }
                        }
                    }
                    Err(error) => {
                        let is_append = append || plan.retry.as_deref() == Some("append");
                        self.retry = Some(if is_append {
                            run("ui.append")
                        } else {
                            Action::Refresh
                        });
                        let phase = if is_append {
                            crate::bindings::ui_intents::LoadFailurePhase::Append
                        } else if plan.initial {
                            crate::bindings::ui_intents::LoadFailurePhase::Initial
                        } else {
                            crate::bindings::ui_intents::LoadFailurePhase::Refresh
                        };
                        if plan.initial {
                            self.screen.page = Page {
                                failure: Some(error.clone()),
                                ..Default::default()
                            }
                            .into();
                        }
                        self.error = Some(error);
                        self.error_phase = Some(phase);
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
                            "detail" | "player" | "dynamic" | "article" | "comments"
                        ))
                {
                    self.discussion.receipt = Some(comment);
                }
                self.receive(
                    engine,
                    Event::Mutated(id, ticket, "comments.post", Ok(String::new())),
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
            Event::Scenes(id, job, epoch, key, result) if id == self.generation => {
                let event = json!({"type":"acceptScene","job":job,"epoch":epoch,"current":self.media.controller_epoch});
                if self.plugin_decision(&event) == Ok(json!(true)) {
                    self.receive_scene(engine, job, key, result);
                }
            }
            Event::TileFacts(id, auth, state) if id == self.generation && auth == self.auth => {
                let later_failed = state["laterFailed"] == true;
                let block_failed = state["blockFailed"] == true;
                if later_failed && block_failed {
                    self.notify("稍后再看和屏蔽状态暂不可用");
                } else if later_failed {
                    self.notify("稍后再看状态暂不可用");
                } else if block_failed {
                    self.notify("屏蔽状态暂不可用");
                }
                self.tile_menu_facts = Some((id, state));
                self.invalidate();
            }
            Event::DownloadOptions(job, result, snapshot) => {
                if let Some(snap) = snapshot {
                    self.downloads_snapshot = Some(snap);
                }
                let event =
                    json!({"op":"received","id":job,"page":self.generation,"ok":result.is_ok()});
                if !self
                    .scene
                    .script
                    .program()
                    .downloads::<bool>(&event)
                    .unwrap_or(false)
                {
                    if self.active_drawer.as_deref() == Some("download") {
                        self.invalidate();
                    }
                    return;
                }
                self.media.downloads = match result {
                    Ok(items) => json!({"downloadCandidates":items}),
                    Err(e) => json!({"downloadError":e}),
                };
                if self.active_drawer.as_deref() == Some("download") {
                    self.invalidate()
                }
            }
            #[cfg(target_os = "android")]
            Event::ScreenshotSaved(path, result) => match result {
                Ok(()) => self.save_document(path),
                Err(e) => {
                    let _ = std::fs::remove_file(path);
                    self.notify(e);
                }
            },
            Event::Snapshot(id, stamp, v) if id == self.generation => {
                match self.observe_session(
                    engine,
                    "snapshot",
                    v["auth"].clone(),
                    &v["settings"],
                    &stamp,
                ) {
                    Ok(plan) if plan.reload => self.load(false),
                    Ok(_) => (),
                    Err(e) => self.notify(e),
                }
            }
            Event::Portal(epoch, data) => {
                if self.social::<bool>(
                    json!({"type":"receivePortal","epoch":epoch,"success":data.is_ok()}),
                ) != Some(true)
                {
                    return;
                }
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
            Event::UpdateChecked(id, result) => self.handle_update_checked(engine, id, result),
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
                        let msg = if msg.is_empty() {
                            receipt.message.unwrap_or_default()
                        } else {
                            msg
                        };
                        if receipt.clear_images {
                            self.images.clear_persistent_memory();
                        }
                        if let Some(p) = payload {
                            crate::projections::card_facts::changed(&self.host, method, p);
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
                            self.clear_portal();
                        }
                        if receipt.dynamic
                            && let Some(p) = payload
                        {
                            let key = s(&p["dynamicId"]);
                            if !key.is_empty() {
                                self.project_reactions(
                                    reactions::Phase::Confirmed,
                                    true,
                                    key,
                                    p["like"] == true,
                                );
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
                                self.relation_pages(relations::Projection {
                                    phase: reactions::Phase::Confirmed,
                                    field: "following",
                                    entity: &mid,
                                    value: json!(follow),
                                    select_like: false,
                                });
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
                                if let Some(rb) = receipt.rollback {
                                    self.patch_write(rb, reactions::Phase::Rollback(ticket));
                                    self.notify(format!("操作失败，已恢复：{e}"));
                                }
                            }
                            Some(Failure::Draft) => {
                                self.send_failed();
                                self.notify(e);
                            }
                            Some(Failure::Retry) => {
                                if let Some((m, p)) = prev {
                                    self.retry_confirm_seq = self.retry_confirm_seq.wrapping_add(1).max(1);
                                    self.retry_confirm = Some((
                                        self.retry_confirm_seq,
                                        Action::Run(m, p),
                                        format!("{e}。重试？"),
                                        false,
                                    ));
                                    self.invalidate();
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
        let mut prev_search_flight = self.search_flight.take();
        if let (Some(prev), Some(dest)) = (&mut prev_search_flight, self.scene.search_rect)
            && !prev.finished()
        {
            let _ = prev.sample(dest, now);
        }
        let active_search_rect = prev_search_flight
            .as_ref()
            .filter(|f| !f.finished() && f.current.width() > 0.5 && f.current.height() > 0.5)
            .map(|f| f.current);
        let reversing_search = self.screen.route.name == "search"
            && (next.name == "search" || chrome::primary(next))
            && active_search_rect.is_some();
        self.tile_menu_facts = None;
        let search_flight_already_finished = prev_search_flight
            .as_ref()
            .is_some_and(|f| f.finished());
        let interrupted = (self.previous.is_some() && !search_flight_already_finished)
            || self.media.transition.is_some()
            || self
                .last_leave
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(120));
        self.last_leave = Some(now);
        let animate = !self.reduced && (!interrupted || gallery || reversing_search);
        let leaving_search_to_primary =
            self.screen.route.name == "search" && chrome::primary(next);
        let leaving_idle_search = self.screen.route.name == "search"
            && s(&self.screen.route.params["query"]).is_empty()
            && (next.name != "search" || !s(&next.params["query"]).is_empty());
        if animate && leaving_idle_search {
            self.leaving_search_bg = self.search_background.take();
        } else {
            self.leaving_search_bg = None;
            if next.name != "search" || !s(&next.params["query"]).is_empty() {
                self.search_background = None;
            }
        }
        let start_search_rect = active_search_rect.or(self.scene.search_rect);
        self.leaving_search_overlay = if animate && leaving_search_to_primary {
            start_search_rect.map(|rect| {
                let query = s(&self.screen.route.params["query"]).trim().to_owned();
                let idle = query.is_empty()
                    || (self.screen.route.params["literal"] != true
                        && self.screen.page.extra["link"] == true);
                let mode = if idle { "idle" } else { "results" };
                let draft = self
                    .active_input_text()
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| query.clone());
                let leaving_discovery = if idle && self.settings["showSearchDiscovery"] == true {
                    let history: Vec<String> = self.screen.page.extra["history"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .map(s)
                                .filter(|v| !v.is_empty())
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    let hot: Vec<Value> = self.screen.page.extra["hot"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .enumerate()
                                .map(|(index, item)| {
                                    let pos = num(&item["position"]);
                                    let rank = if pos == 0 { index + 1 } else { pos as usize };
                                    let kw = s(&item["keyword"]);
                                    let show_name = s(&item["showName"]);
                                    json!({
                                        "rank": rank,
                                        "keyword": kw,
                                        "showName": if show_name.is_empty() { kw } else { show_name },
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let suggestions: Vec<String> = self.suggestions["items"]
                        .as_array()
                        .or_else(|| self.suggestions.as_array())
                        .map(|arr| {
                            arr.iter()
                                .map(|v| {
                                    let term = s(&v["term"]);
                                    if !term.is_empty() {
                                        term
                                    } else {
                                        s(v)
                                    }
                                })
                                .filter(|v| !v.is_empty())
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    (!history.is_empty() || !hot.is_empty() || !suggestions.is_empty()).then(|| {
                        json!({
                            "history": history,
                            "hot": hot,
                            "suggestions": suggestions,
                        })
                    })
                } else {
                    None
                };
                let leaving_results_summary = (!idle).then(|| {
                    let active_tab = s(&self.screen.route.params["tab"]);
                    let active_tab = if active_tab.is_empty() {
                        "video"
                    } else {
                        active_tab
                    };
                    let tab_defs = [
                        ("video", "视频"),
                        ("bangumi", "番剧"),
                        ("ft", "影视"),
                        ("live", "直播"),
                        ("user", "用户"),
                    ];
                    let tabs: Vec<Value> = tab_defs
                        .into_iter()
                        .map(|(id, label)| {
                            json!({
                                "id": id,
                                "label": label,
                                "active": id == active_tab,
                            })
                        })
                        .collect();
                    json!({
                        "activeTab": active_tab,
                        "tabs": tabs,
                        "total": num(&self.screen.page.extra["total"]),
                    })
                });
                render::LeavingSearchOverlay {
                    rect,
                    mode,
                    draft,
                    placeholder: None,
                    leaving_discovery,
                    leaving_results_summary,
                }
            })
        } else {
            None
        };
        self.media.transition = None;
        self.animation = None;
        self.previous = None;
        self.leaving_dialog = None;
        self.outgoing = None;
        if animate
            && self.screen.route.name == "search"
            && (next.name == "search" || chrome::primary(next))
        {
            self.search_flight = start_search_rect.map(render::SearchFlight::new);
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
        let candidates = if !replace && route.name == "home" {
            self.retained_pages
                .iter()
                .rev()
                .filter(|(_, s)| s.route.name == "home")
                .map(|(id, s)| s.feed(*id))
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        let choice=match program.navigation::<router::Destination>(&json!({"op":"destination",
            "to":router::identity(&route),"replace":replace,"repeated":self.screen.route==route,"root":home_tab,
            "categories":self.settings["showHomeCategories"]==true,"active":self.screen.feed(0),"retained":candidates})){
            Ok(v)=>v,Err(e)=>{self.notify(e.to_string());return;}
        };
        if let Some(repeat) = choice.repeat.as_deref() {
            if self.scroll_ts_page_to_top(engine) {
                // Already scrolled TS page to top; keep existing feed content.
            } else if repeat == "focus" {
                self.focus_search()
            } else if repeat == "refresh" {
                self.refresh_page()
            }
            return;
        }
        let current_offsets = self.collect_page_offsets(engine);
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
        if matches!(new.route.name, "space" | "collection") {
            self.inherit_profile(&mut new);
        }
        if let Some(saved) = choice.id.and_then(|id| self.retained_pages.get(&id)) {
            new.page = saved.page.clone();
            new.offsets = saved.offsets.clone();
            new.route = saved.route.clone();
            new.stale = false;
        } else if choice.reuse.as_deref() == Some("following") {
            if let Some((page, offsets)) = self.restore_following_cache(&new.route) {
                new.page = page;
                new.offsets = offsets;
                new.stale = false;
            }
        } else if choice.reuse.as_deref() == Some("me") {
            if let Some((page, offsets)) = self.tab_cache.get("me") {
                new.page = page;
                new.offsets = offsets;
                new.stale = false;
            }
        }
        if new.route.name == "detail" {
            let id = s(&new.route.params["videoId"]);
            let viewport = self.page_viewport();
            let preferred = self.last_ts_click_node.take();
            let hit = self
                .scene
                .visible_media_with_preference(engine, id, viewport, preferred);
            self.media.clicked_media_instance = hit.as_ref().and_then(|h| h.instance_key.clone());
            if let Some(hit) = hit {
                let anchor = hit.anchor;
                let mut hero = hit.card;
                hero.action = Action::Play {
                    video_id: id.into(),
                    part_id: String::new(),
                    title: hero.title.clone(),
                    cover: hero.cover.clone(),
                    start_ms: 0,
                };
                std::rc::Rc::make_mut(&mut new.page).poster = Some(hero);
                if changes_view && let Some(img) = hit.image {
                    let snapshot = self.prepared_page.take().zip(self.retained).map(
                        |((mut page, _), (bg, _, _))| {
                            let c = page.canvas();
                            c.scale((self.dpr, self.dpr));
                            anchor.erase(c, bg, self.dpr);
                            page.image_snapshot()
                        },
                    );
                    if self.screen.route.name == "home"
                        && self.w > 750.
                        && !replace
                        && let Some(image) = snapshot.as_ref()
                        && let Some((bg, _, _)) = self.retained
                    {
                        self.return_page = Some(cover::ReturnPage {
                            page: std::rc::Rc::downgrade(&self.screen.page),
                            anchor,
                            image: image.clone(),
                            background: bg,
                        });
                    }
                    let mut overlay_keys: Vec<&str> = Vec::with_capacity(3);
                    if let Some(inst) = hit.instance_key.as_deref()
                        && !inst.is_empty()
                    {
                        overlay_keys.push(inst);
                    }
                    if !id.is_empty() {
                        overlay_keys.push(id);
                    }
                    if !hit.asset_key.is_empty() {
                        overlay_keys.push(hit.asset_key.as_str());
                    }
                    let _ = self.scene.script.set_cover_overlay_payload(
                        engine,
                        Some(&overlay_keys),
                        Some([anchor.rect.width(), anchor.rect.height(), anchor.radius]),
                    );
                    self.media.expand(
                        id.to_owned(),
                        anchor,
                        img,
                        media::CoverSource::Card {
                            scale: hit.scale,
                            snapshot,
                            instance_key: hit.instance_key,
                            asset_key: hit.asset_key,
                            card_size: [anchor.rect.width(), anchor.rect.height()],
                            card_radius: anchor.radius,
                        },
                    )
                }
            }
        }
        if self.in_stage()
            && !self.playback_policy.mini
            && !router::is_drawer(&new.route)
            && !matches!(new.route.name, "detail" | "player" | "plugin")
        {
            self.stop_media()
        }
        let opening_search = new.route.name == "search"
            && s(&new.route.params["query"]).is_empty()
            && chrome::primary(&self.screen.route);
        if (changes_view || opening_search) && !router::is_drawer(&new.route) {
            let ready = self.prepared_page.as_mut().and_then(|(_, pic)| pic.take());
            self.freeze_page(engine);
            if opening_search {
                self.search_background = ready
                    .map(|pic| (pic, true))
                    .or_else(|| self.outgoing.clone().map(|pic| (pic, false)));
                if changes_view {
                    let button = chrome::Dock::at(self.w, self.h, self.safe, true).search;
                    self.search_flight = Some(render::SearchFlight::new(button));
                } else {
                    self.outgoing = None;
                }
            }
        }
        self.screen.offsets = self.collect_page_offsets(engine);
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
        } else {
            self.reset_fields();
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
            self.page_event("select", false);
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
            if !self.matches_media(&early) {
                self.start_media(engine, early);
            }
        }
    }
    pub(super) fn back(&mut self, engine: &mut UiEngine) -> bool {
        use router::Back;
        let response=self.scene.script.program().navigation::<Back>(&json!({
            "op":"back","extension":self.active_drawer.as_deref() == Some("extension"),
            "modal":self.has_active_modal() || self.active_drawer.is_some(),
            "editing":self.wants_text(),"pip":self.pip,"fullscreen":self.fullscreen(),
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
                if self.scene.script.ts_overlay_open() {
                    self.dismiss_ts_overlay(engine, false);
                } else {
                    self.dismiss();
                }
                return true;
            }
            Ok(Back::Blur) => {
                if !self.blur_ts_text_input(engine) {
                    self.blur();
                }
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
        let stop = on_stage && !self.playback_policy.mini;
        let live =
            on_stage && !stop && self.player.status.video_ready && !self.player.status.paused;
        // A detail page can have a poster before autoplay, with autoplay
        // disabled, or while a different part is playing in the mini bar.
        // Fall back to `self.media.poster` or live `self.media.frame` BEFORE
        // `self.stop_media()` clears them so returning while playing never
        // drops the reverse flight or flashes to a stale static image.
        let video_visible_on_stage =
            on_stage && self.player.status.video_ready && !self.player.status.audio_only;
        let live_frame = (video_visible_on_stage && resume.is_none())
            .then(|| self.media.frame.clone())
            .flatten();
        let cover = if changes_view
            && !id.is_empty()
            && matches!(self.screen.route.name, "detail" | "player")
        {
            let viewport = self.page_viewport();
            let hero = self.scene.visible_media(engine, &id, viewport);
            let fallback_img = || {
                self.media
                    .poster
                    .clone()
                    .or_else(|| self.media.frame.clone())
            };
            let poster = if resume.is_some() {
                fallback_img()
            } else {
                hero.as_ref()
                    .and_then(|hit| hit.image.clone())
                    .or_else(|| self.media.poster.clone())
                    .or_else(|| {
                        (!self.media.cover.is_empty())
                            .then(|| self.images.request(&self.media.cover, false))
                            .flatten()
                    })
                    .or(live_frame)
            };
            let anchor = if video_visible_on_stage {
                self.media
                    .rect
                    .or(self.media.stage)
                    .map(CoverAnchor::stage)
                    .or_else(|| hero.map(|hit| hit.anchor))
            } else {
                hero.map(|hit| hit.anchor)
                    .or_else(|| self.media.rect.or(self.media.stage).map(CoverAnchor::stage))
            };
            anchor.zip(poster)
        } else {
            None
        };
        let closing_dialog = changes_view && router::is_drawer(&self.screen.route);
        if changes_view {
            if !closing_dialog {
                self.freeze_page(engine);
            }
            self.previous = Some((self.screen.route.clone(), crate::motion::now()));
        }
        let stage_snapshot = if resume.is_none()
            && let Some((anchor, _)) = &cover
            && let Some(pic) = self.outgoing.as_ref()
        {
            crop_stage_snapshot(pic, anchor.rect, self.dpr)
        } else {
            None
        };
        if stop {
            self.stop_media()
        }
        if let Some((anchor, img)) = cover {
            self.media.expand(
                id,
                anchor,
                img,
                media::CoverSource::Stage {
                    live,
                    resume,
                    stage_snapshot,
                },
            );
        } else {
            self.return_page = None;
        }
        self.cancel_requests();
        let mut old = std::mem::replace(&mut self.screen, prev);
        self.page_event("select", false);
        if closing_dialog {
            old.offsets = self.scene.offsets();
            self.leaving_dialog = Some(old);
        }
        self.offsets = Some(self.screen.offsets.clone());
        self.reset_input(engine);
        self.invalidate();
        if self.screen.stale {
            self.load(
                self.screen.page.has_projection()
                    || self.screen.page.failure.is_some()
                    || self.screen.page.extra["comments"].is_object()
                    || self.screen.page.extra["groups"].is_array()
                    || self.screen.page.extra["items"].is_array()
                    || self.screen.page.extra["profile"].is_object()
                    || self.screen.page.extra["feedLoaded"] == true
                    || self.screen.page.extra["article"].is_object(),
            )
        } else {
            self.refresh = self.screen.page.refresh_ms.map(|_| crate::motion::now());
            if self.screen.route.name == "detail" && self.screen.page.extra["supplemented"] != true
            {
                self.supplement()
            }
        }
        true
    }
    pub(super) fn current_load_failure(&self, page: &Page) -> Option<Value> {
        use crate::bindings::ui_intents::LoadFailurePhase;
        if let Some(message) = self.error.as_deref().filter(|m| !m.trim().is_empty()) {
            let phase = self.error_phase.unwrap_or_else(|| match &self.retry {
                Some(Action::Run("ui.append", _)) => LoadFailurePhase::Append,
                _ if page.failure.is_some() => LoadFailurePhase::Initial,
                _ => LoadFailurePhase::Refresh,
            });
            let retryable = self.retry.is_some()
                || matches!(phase, LoadFailurePhase::Initial | LoadFailurePhase::Refresh);
            return Some(json!({
                "phase": phase,
                "message": message,
                "retryable": retryable,
            }));
        }
        if !self.loading
            && !self.fetching
            && let Some(message) = page.failure.as_deref().filter(|m| !m.trim().is_empty())
        {
            return Some(json!({
                "phase": LoadFailurePhase::Initial,
                "message": message,
                "retryable": true,
            }));
        }
        if matches!(self.screen.route.name, "plugins" | "plugin")
            && let Some(message) = self.extensions.state["error"]
                .as_str()
                .filter(|m| !m.trim().is_empty())
        {
            let phase =
                if self.extensions.items().is_empty() && self.extensions.state["scanned"] != true {
                    LoadFailurePhase::Initial
                } else {
                    LoadFailurePhase::Refresh
                };
            return Some(json!({
                "phase": phase,
                "message": message,
                "retryable": true,
            }));
        }
        None
    }

    pub(super) fn retry_current_load(
        &mut self,
        requested_phase: Option<crate::bindings::ui_intents::LoadFailurePhase>,
    ) {
        use crate::bindings::ui_intents::LoadFailurePhase;
        if self.fetching || self.appending {
            return;
        }
        let was_append_retry = matches!(self.retry, Some(Action::Run("ui.append", _)));
        let phase = requested_phase.or(self.error_phase).unwrap_or_else(|| {
            if was_append_retry {
                LoadFailurePhase::Append
            } else if self.screen.page.failure.is_some() || !self.screen.page.has_projection() {
                LoadFailurePhase::Initial
            } else {
                LoadFailurePhase::Refresh
            }
        });
        self.error = None;
        self.error_phase = None;
        self.retry = None;
        if self.screen.route.name == "plugins" {
            self.extensions.state["error"] = Value::Null;
            self.extension_request("refresh", &json!({}));
            self.invalidate();
            return;
        }
        if self.screen.route.name == "plugin" {
            self.extensions.state["error"] = Value::Null;
            self.extensions_changed();
            self.invalidate();
            return;
        }
        match phase {
            LoadFailurePhase::Append if self.screen.page.next.is_some() => {
                self.append();
            }
            LoadFailurePhase::Initial => {
                self.images.retry_failed();
                self.tab_cache.invalidate_prefix(self.screen.route.name);
                self.load(false);
            }
            LoadFailurePhase::Refresh | LoadFailurePhase::Append => {
                self.refresh_page();
            }
        }
    }

    pub(super) fn refresh_page(&mut self) {
        let plan = self
            .scene
            .script
            .program()
            .navigation::<router::Refresh>(&json!({
                "op":"refresh","name":self.screen.route.name,"stale":self.screen.stale,
                "index":self.screen.route.params["freshIdx"].as_u64().map(|v|v.to_string()),
            }));
        let plan = match plan {
            Ok(p) => p,
            Err(e) => return self.notify(e.to_string()),
        };
        self.images.retry_failed();
        self.need_snapshot = true;
        self.tab_cache.invalidate_prefix(self.screen.route.name);
        if plan.portal {
            self.following.tabs.clear();
            self.ensure_portal(true);
        }
        if let Some(value) = plan.index {
            let Ok(index) = value.parse::<u64>() else {
                return self.notify("刷新序号无效");
            };
            self.patch_route(json!({"freshIdx":index,"page":1}));
        }
        if plan.scroll {
            let mut pos = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
            pos.insert("page", [0., 0.]);
            self.offsets = Some(pos);
        }
        self.load(plan.retain)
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

        use router::{Portal, Retry};
        let retry = self.error.as_ref().and_then(|_| match &self.retry {
            Some(Action::Run("ui.append", _)) => Some("append"),
            Some(Action::Refresh) => Some("refresh"),
            _ => None,
        });
        let plan=self.scene.script.program().navigation::<router::Reconnect>(&json!({
            "op":"reconnect","name":self.screen.route.name,"fetching":self.fetching,"appending":self.appending,
            "loading":self.loading,"retry":retry,"stale":self.screen.stale,"extra":self.extras.is_some(),
            "portalPending":self.following.loading,"portalMissing":self.following.portal.is_null(),
        }));
        match plan {
            Err(error) => self.notify(error.to_string()),
            Ok(recovery) => {
                match recovery.request {
                    Retry::None => (),
                    Retry::Replace => self.load(false),
                    Retry::Retain => self.load(true),
                    Retry::Append => {
                        if let Some(handle) = self.request.take() {
                            handle.abort();
                        }
                        self.page_event("finishAppend", false);
                        self.append();
                    }
                    Retry::Retry => {
                        self.error = None;
                        self.error_phase = None;
                        self.retry = None;
                        self.append();
                    }
                }
                if recovery.supplement {
                    self.supplement();
                }
                match recovery.portal {
                    Portal::Refresh => {
                        self.request_portal(true, true);
                    }
                    Portal::Ensure => self.ensure_portal(false),
                    Portal::None => (),
                }
            }
        }
        if self.player.on_network_changed(true) {
            self.invalidate();
        }
        true
    }
    /// Unified modal closing channel for updater modal & player drawer.
    pub(super) fn close_modal(&mut self, animate: bool) {
        let Some(commands::Close { mode, abort }) = self
            .overlay(json!({"op":"close","playing":self.media.playing(),
            "animate":animate,"reduced":self.reduced}))
        else {
            self.updater_modal = None;
            self.close_drawer();
            return;
        };
        if abort {
            self.updater.abort_download();
        }
        if matches!(mode, commands::Mode::Keep) {
            return;
        }
        self.updater_modal = None;
        self.close_drawer();
        self.invalidate();
    }
    pub(super) fn dismiss(&mut self) {
        let in_ts_text_overlay = self
            .scene
            .script
            .ts_overlay_kind()
            .is_some_and(crate::script::TsOverlayKind::is_text_input);
        if !in_ts_text_overlay {
            self.detach_ts_text_input();
            self.close_input_session();
        }
        self.close_modal(true);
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
            if self.patch_write(patch, reactions::Phase::Begin(ticket)) {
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
        if key == "settings.update" {
            if let Err(error) = self.submit_settings(
                json!({"kind":"page","generation":id,"ticket":ticket}),
                payload,
            ) {
                let _ = self.tx.send(Event::Mutated(id, ticket, key, Err(error)));
            }
            return;
        }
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
                Service::Danmaku => call(&host, key, payload).await.map(|_| String::new()),
                Service::Chat => match live_post {
                    Some(Ok(post)) => crate::live_chat::send(&host, payload, post).await,
                    Some(Err(error)) => Err(error),
                    None => Err("缺少直播弹幕请求".into()),
                },
                Service::Library => {
                    library::run(&host, key, payload, &request_controller(&send)).await
                }
                Service::Catalog => catalog::run(&host, key, payload).await,
            };
            let _ = send.send(Event::Mutated(id, ticket, key, res));
        });
    }
    pub(crate) fn dispatch(&mut self, engine: &mut UiEngine, action: Action) {
        match action {
            Action::Go(r) => self.navigate(engine, r, false),
            Action::Replace(r) => self.navigate(engine, r, true),
            Action::Back => {
                self.back(engine);
            }
            Action::Refresh => self.refresh_page(),
            Action::Menu(_) => {}
            Action::Confirm(message, next) => {
                self.retry_confirm_seq = self.retry_confirm_seq.wrapping_add(1).max(1);
                self.retry_confirm = Some((self.retry_confirm_seq, *next, message, true));
                self.invalidate();
            }
            Action::Input {
                label,
                initial,
                submit,
            } => {
                if matches!(
                    self.pick_document(engine, &submit),
                    documents::PickResult::Input
                ) {
                    self.pending_input_seq = self.pending_input_seq.wrapping_add(1).max(1);
                    self.pending_input = Some((self.pending_input_seq, label, initial, *submit));
                    self.invalidate();
                }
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
            "ready":!self.screen.stale&&!self.fetching,"loading":self.loading,"failed":self.error.is_some(),"detail":!self.screen.page.extra["detail"].is_null()});
        let plan: router::Replace = match self.scene.script.program().navigation(&event) {
            Ok(plan) => plan,
            Err(e) => {
                self.notify(e.to_string());
                return true;
            }
        };
        if plan.local.is_some() && self.apply_library_view(route) {
            return true;
        }
        if matches!(plan.mode, router::ReplaceMode::Retain) {
            let offsets = self.offsets.take().unwrap_or_else(|| self.scene.offsets());
            self.select_route(route.clone());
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
        if plan.save
            && let Some(old_key) = self.tab_cache.key(&self.screen.route)
        {
            self.tab_cache
                .insert(old_key, self.screen.page.clone(), current_offsets.clone());
        }
        let preserved_rails: Vec<(&'static str, [f32; 2])> = crate::bindings::routes::TAB_RAILS
            .iter()
            .chain(crate::bindings::routes::SEARCH_RAILS)
            .filter_map(|&k| current_offsets.get(k).copied().map(|v| (k, v)))
            .collect();

        let new_key = self.tab_cache.key(route);
        self.focus = None;
        self.hover = None;
        self.retry = None;
        self.error = None;
        self.error_phase = None;
        if let Some(key) = new_key.as_deref()
            && let Some((page, mut offsets)) = self.tab_cache.get(key)
        {
            for (k, v) in preserved_rails {
                offsets.insert(k, v);
            }
            self.select_route(route.clone());
            self.screen.page = page;
            self.screen.stale = false;
            self.offsets = Some(offsets);
            self.cancel_requests();
            if plan.inbox {
                self.inbox_loaded(true);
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
            for &key in crate::bindings::routes::TAB_RESOURCES {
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
        // Keep the matching folder targets with the rail while its body reloads.
        if transitional.extra["folders"].is_array() {
            transitional
                .folders
                .nodes
                .clone_from(&self.screen.page.folders.nodes);
            transitional
                .folders
                .create
                .clone_from(&self.screen.page.folders.create);
        }
        // The retained weekly issue resource is part of the shared header.
        // Rebind against the new address. No old result grid or active flag.
        let mut next_offsets = Offsets::new();
        for (k, v) in preserved_rails {
            next_offsets.insert(k, v);
        }
        self.select_route(route.clone());
        self.screen.page = Rc::new(transitional);
        self.screen.stale = true;
        self.offsets = Some(next_offsets);
        self.load_with_hints(false, true);
        true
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
        self.select_route(route.clone());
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
                    self.project_reactions(
                        reactions::Phase::Confirmed,
                        false,
                        &writes::decimal(&p["rpid"]),
                        p["liked"] == true,
                    );
                }
                return;
            }
            Comments => {
                if let Some(p) = payload {
                    self.comment_changed(method, p);
                }
                return;
            }
            Detail | LaterAdd | LaterDelete => payload.is_some_and(|p| {
                let vm = self.scene.script.program();
                relations::confirm(&vm, self.screen.edit(), method, p).unwrap_or(false)
            }),
            Pgc => payload.is_some_and(|p| {
                if method == "pgc.follow" && p["follow"] == false {
                    return remove_subscription(self.screen.edit(), p);
                }
                let vm = self.scene.script.program();
                relations::confirm(&vm, self.screen.edit(), method, p).unwrap_or(false)
            }),
            LaterRemove => {
                let changed = payload.is_some_and(|p| patch_later_remove(self.screen.edit(), p));
                if changed {
                    self.tab_cache.invalidate_prefix("later");
                }
                changed
            }
            History => payload.is_some_and(|p| patch_history_remove(self.screen.edit(), p)),
            Local => payload.is_some_and(|p| patch_local_favorite_remove(self.screen.edit(), p)),
            Cloud => payload.is_some_and(|p| patch_cloud_favorite_remove(self.screen.edit(), p)),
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
                if let Err(message) =
                    self.observe_session(engine, "logout", Value::Null, &Value::Null, &Value::Null)
                {
                    self.notify(message);
                    return;
                }
                self.need_snapshot = true;
                self.navigate(engine, Route::root("login"), true);
                return;
            }
            Back => self.back(engine),
            Settings => {
                self.need_snapshot = true;
                self.page_intent(router::PageIntent::SettingsSaved);
                let _ = self.queue.handle("queue.refresh", Value::Null, 0);
                false
            }
            Keyword => {
                self.page_intent(router::PageIntent::KeywordSaved);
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

    fn patch_write(&mut self, patch: writes::Patch, phase: reactions::Phase) -> bool {
        use writes::Field;
        let on = patch.value == true;
        let id = &patch.id;
        match patch.field {
            Field::Comment => self.project_reactions(phase, false, id, on),
            Field::Dynamic => self.project_reactions(phase, true, id, on),
            Field::Following | Field::Video | Field::Season | Field::Status => {
                let field = match patch.field {
                    Field::Following => "following",
                    Field::Video => "video",
                    Field::Season => "season",
                    Field::Status => "status",
                    _ => unreachable!(),
                };
                let value = if matches!(patch.field, Field::Status) {
                    json!(patch.value.as_u64().map(|n| n.to_string()))
                } else {
                    patch.value
                };
                self.relation_pages(relations::Projection {
                    phase,
                    field,
                    entity: id,
                    value,
                    select_like: false,
                })
            }
        }
    }

    fn relation_pages(&mut self, projection: relations::Projection<'_>) -> bool {
        let vm = self.scene.script.program();
        let mut changed = false;
        let mut failed = false;
        let mut apply = |page: &mut Page| match projection.page(&vm, page) {
            Ok(updated) => changed |= updated,
            Err(_) => failed = true,
        };
        apply(self.screen.edit());
        for entry in self.retained_pages.values_mut() {
            apply(entry.edit());
        }
        self.tab_cache.for_each_page_mut(apply);
        if failed {
            self.screen.stale = true;
        }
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

fn remove_subscription(page: &mut Page, payload: &Value) -> bool {
    let id = num(&payload["seasonId"]);
    if id == 0 {
        return false;
    }
    let Some(items) = page.extra["items"].as_array_mut() else {
        return false;
    };
    let Some(pos) = items.iter().position(|item| num(&item["seasonId"]) == id) else {
        return false;
    };
    items.remove(pos);
    bump_u64(&mut page.extra["total"], false);
    true
}

pub(super) fn patch_later_remove(page: &mut Page, payload: &Value) -> bool {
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
    if page.activity.len() != items.len() {
        return false;
    }
    items.remove(pos);
    page.activity.remove(pos);
    page.extra["_library"]["count"] = json!(page.activity.len());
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
    if page.activity.len() != items.len() {
        return false;
    }
    items.remove(pos);
    page.activity.remove(pos);
    page.extra["_library"]["count"] = json!(page.activity.len());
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
    if s(&page.extra["folderId"]) == folder_id {
        page.folders
            .videos
            .retain(|hit| !matches!(&hit.open, Action::Go(r) if s(&r.params["videoId"])==video_id));
    }
    true
}

fn patch_cloud_favorite_remove(page: &mut Page, payload: &Value) -> bool {
    let del_ids: Vec<u64> = payload["delFolderIds"]
        .as_array()
        .map(|a| a.iter().map(num).filter(|&v| v > 0).collect())
        .unwrap_or_default();
    let add_ids: Vec<u64> = payload["addFolderIds"]
        .as_array()
        .map(|a| a.iter().map(num).filter(|&v| v > 0).collect())
        .unwrap_or_default();
    let current_folder = num(&page.extra["folderId"]);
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
    if pos < page.folders.videos.len() {
        page.folders.videos.remove(pos);
    }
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
        if mid == 0
            || mid != num(&page.extra["profile"]["mid"])
            || page.extra["profileBlocked"] != true
        {
            return false;
        }
        page.extra["profileBlocked"] = false.into();
        return true;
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

#[cfg(test)]
#[test]
fn moderation_receipt_cannot_clear_another_profiles_banner() {
    let mut page = Page {
        extra: json!({"profile":{"mid":"9007199254740993"},"profileBlocked":true}),
        ..Default::default()
    };
    let update = |page: &mut Page, mid: &str| {
        patch_blocklist_remove(page, "space", "blocklist.removeUp", &json!({"mid":mid}))
    };
    assert!(!update(&mut page, "9007199254740992"));
    assert_eq!(page.extra["profileBlocked"], true);
    assert!(update(&mut page, "9007199254740993"));
    assert_eq!(page.extra["profileBlocked"], false);
    assert!(!update(&mut page, "9007199254740993"));
}

#[cfg(test)]
#[test]
fn favorite_receipt_preserves_invalid_siblings_and_rejects_different_folders() {
    use crate::library::FolderHit;
    let mut page = Page {
        extra: json!({"folderId":100,"items":[{"aid":1,"invalid":true},{"aid":2},{"aid":3}],"folders":[{"id":100,"mediaCount":3}]}),
        ..Page::default()
    };
    for i in 0..3 {
        page.folders.videos.push(FolderHit {
            source: i,
            private: false,
            title: format!("v{i}"),
            meta: String::new(),
            image: String::new(),
            open: Action::None,
            buttons: vec![],
        });
    }
    for id in [1, 101] {
        assert!(!patch_cloud_favorite_remove(
            &mut page,
            &json!({"aid":2,"delFolderIds":[id]})
        ));
    }
    assert!(patch_cloud_favorite_remove(
        &mut page,
        &json!({"aid":2,"delFolderIds":[100]})
    ));
    assert_eq!(page.extra["folders"][0]["mediaCount"], 2);
    assert_eq!(page.extra["items"][1]["aid"], 3);
    assert_eq!(
        page.folders
            .videos
            .iter()
            .map(|v| v.title.as_str())
            .collect::<Vec<_>>(),
        ["v0", "v2"]
    );
    assert!(!patch_cloud_favorite_remove(
        &mut page,
        &json!({"aid":2,"delFolderIds":[100]})
    ));
}
