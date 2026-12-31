//! Owner-thread delivery of data-only events. TS owns pending requests, receipt
//! eligibility and debounce revisions. Render projections never enter Tokio.
use super::*;
use serde::Deserialize;

#[derive(Default, Deserialize)]
pub(super) struct Inbox {
    pub counts: Value,
    pub epoch: u64,
    #[serde(skip)]
    pub load_epoch: u64,
    pub pending: bool,
    watch: Option<u64>,
}
#[derive(Deserialize)]
struct Suggestions {
    page: u64,
    term: String,
    items: Vec<String>,
    index: Option<usize>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Effects {
    delay_ms: Option<u64>,
    inbox: Option<Inbox>,
    retry: Option<String>,
    suggestions: Option<Suggestions>,
    #[serde(default)]
    clear_suggestions: bool,
}

impl App {
    pub(super) fn program_event(&mut self, event: Value) {
        let vm = self.scene.script.program();
        if vm.dispatch_batch::<()>(&event).is_err() {
            eprintln!("MiaoBili: application event failed ({})", s(&event["type"]));
            self.notify("应用操作失败，请重试");
            return;
        }
        self.drain_effects();
    }

    fn drain_effects(&mut self) {
        let Ok(effects) = self.scene.script.program().take_effects::<Effects>(&()) else {
            self.notify("应用操作失败，请重试");
            return;
        };
        self.tasks.flush(
            &self.scene.script.port,
            &self.host,
            self.runtime.handle(),
            &self.wake,
        );
        if let Some(ms) = effects.delay_ms {
            self.suggest_at = Some(crate::motion::now() + Duration::from_millis(ms));
        }
        if let Some(visible) = effects.inbox {
            self.publish_counts(visible.epoch, visible.counts);
            self.inbox.pending = visible.pending;
            self.inbox.watch = visible.watch;
        }
        if let Some(error) = effects.retry {
            self.offer(error, "重试", run("ui.retrySystem"), 5000)
        }
        if effects.clear_suggestions {
            self.suggestions = Value::Null;
        }
        if let Some(Suggestions {
            page,
            term,
            items,
            index,
        }) = effects.suggestions
        {
            self.publish_suggestions(
                page,
                &term,
                json!({"_suggestions":items,"_activeSuggestion":index}),
            );
        }
    }

    pub(super) fn search_projection(&self, mut route: Route) -> Route {
        if route.name == "search" {
            merge(&mut route.params, self.suggestions.clone());
        }
        route
    }
    pub(super) fn publish_suggestions(&mut self, page: u64, term: &str, items: Value) {
        let active_text = self.active_input_text();
        let text_matches = active_text.as_deref() == Some(term)
            || (self.editor.active && self.editor.text == term)
            || (!self.search_suggest_query.is_empty() && self.search_suggest_query == term);
        if page == self.generation
            && self.screen.route.name == "search"
            && !self.has_active_modal()
            && !self.is_composing()
            && text_matches
        {
            self.suggestions = items;
            self.invalidate();
        }
    }

    pub(super) fn reset_account_views(&mut self) {
        // The session owner already advanced the epochs and detached the
        // requests. Retire native resources without issuing a second reset.
        self.operation = None;
        self.optimistic = None;
        self.mutation = None;
        self.release_document();
        self.media.downloads = Value::Null;
        self.live_chat.disconnect();
        self.scene.chat_scroll = None;
        self.following.clear();
        self.discussion.release_account();
        self.scene.discussion_plan = Default::default();
        self.suggest_at = None;
        self.search_suggest_query.clear();
        self.search_suggest_composing = false;
        self.search_suggest_synced = false;
        self.search_suggest_direct = false;
        self.tile_menu_facts = None;
        self.drain_effects();
        self.read_at = crate::motion::now();
    }
    pub(super) fn publish_counts(&mut self, epoch: u64, counts: Value) {
        if epoch < self.inbox.epoch {
            return;
        }
        self.inbox.epoch = epoch;
        if self.inbox.counts == counts {
            return;
        }
        self.inbox.counts = counts;
        self.scene.composition.invalidate();
        for screen in std::iter::once(&mut self.screen).chain(self.retained_pages.values_mut()) {
            if screen.route.name == "messages" && !screen.stale {
                screen.edit().extra["unread"] = self.inbox.counts.clone();
            }
        }
        self.invalidate();
    }
    pub(super) fn inbox_loaded(&mut self, cached: bool) {
        let page = &self.screen.page.extra;
        let owner = !page["inboxUser"].is_null() && page["inboxUser"] == self.auth["user"]["id"];
        let p = &self.screen.route.params;
        self.program_event(
            json!({"type":"loaded","page":self.generation,"epoch":self.inbox.load_epoch,
            "owner":owner,"cached":cached,
            "channel":p["tab"].as_str().filter(|v|v.len()<=32),"continued":!p["cursorId"].is_null(),
            "unread":if cached{&Value::Null}else{&page["unread"]}}),
        );
        if owner && self.screen.page.extra["unread"] != self.inbox.counts {
            self.screen.edit().extra["unread"] = self.inbox.counts.clone();
        }
    }

    pub(super) fn acknowledge_visible_messages(&mut self) {
        if self.inbox.watch != Some(self.generation)
            || self.screen.route.name != "messages"
            || self.previous.is_some()
            || self.has_active_modal()
            || self.pip
            || self.loading
        {
            return;
        }
        let page = &self.screen.page.extra;
        let user = &page["inboxUser"];
        self.program_event(json!({"type":"visible","page":self.generation,
            "owner":!user.is_null() && user==&self.auth["user"]["id"], "cursor":page["readCursor"],
            "user":user.as_str().map(str::to_owned).unwrap_or_else(||user.to_string()),
            "hasItems":page["items"].as_array().is_some_and(|items|!items.is_empty())}));
    }
}
