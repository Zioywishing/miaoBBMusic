//! Video-local replies and drafts. Thread requests do not navigate the player.
//! Only the emote catalogue and recents survive leaving a video (per account).
use super::*;
use lim_ui_core::UiEngine;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct FocusedComment {
    pub key: String,
    pub target: Value,
    pub root_rpid: u64,
    pub target_rpid: u64,
    pub loading: bool,
    pub error: Option<String>,
    pub root: Option<Value>,
    pub replies: Vec<Value>,
    pub auto_reply: bool,
    pub auto_reply_fired: bool,
}

#[derive(Default)]
pub(crate) struct Replies {
    pub target: Value,
    pub original: Value,
    pub page: Value,
    pub error: Option<String>,
    pub loading: bool,
}
impl Replies {
    pub fn root(&self) -> &Value {
        if self.page["root"].is_object() {
            &self.page["root"]
        } else {
            &self.original
        }
    }
}
pub(crate) struct Draft {
    pub target: Value,
    pub text: String,
    pub caret: usize,
}
#[derive(Default)]
pub(crate) struct Emotes {
    pub packages: Vec<Value>,
    pub selected: usize,
    pub pending: bool,
    pub error: bool,
    pub recent: Vec<Value>,
    pub shown: Vec<Value>,
    pub used: HashMap<String, Value>,
    pub decorated: std::collections::HashSet<String>,
    pub epoch: u64,
}
impl Emotes {
    pub fn before(&self, text: &str, caret: usize) -> Option<usize> {
        self.used
            .keys()
            .filter(|s| text[..caret].ends_with(s.as_str()))
            .map(|s| caret - s.len())
            .min()
    }
    pub fn after(&self, text: &str, caret: usize) -> Option<usize> {
        self.used
            .keys()
            .filter(|s| text[caret..].starts_with(s.as_str()))
            .map(|s| caret + s.len())
            .max()
    }
    pub fn remember(&mut self, item: Value) {
        let text = s(&item["text"]).to_owned();
        self.used.insert(text, item.clone());
        self.recent.retain(|v| v["text"] != item["text"]);
        self.recent.insert(0, item);
        self.recent.truncate(10);
    }
}
pub(crate) struct Discussion {
    pub tabs: crate::tabs::Motion,
    pub panel: crate::tabs::Motion,
    pub closing: Option<Draft>,
    pub thread: Option<Replies>,
    pub focused: Option<FocusedComment>,
    pub composer: Option<Value>,
    pub emotes: Emotes,
    pub grid: bool,
    pub failed: bool,
    pub sending: bool,
    pub supplement: u64,
    pub receipt: Option<Value>,
    pub waiting_ime: Option<Instant>,
    pub drafts: HashMap<String, Draft>,
    pub last: Option<String>,
    epoch: u64,
    fetch: Option<AbortHandle>,
    focus_epoch: u64,
    focus_fetch: Option<AbortHandle>,
}
fn draft_key(target: &Value) -> String {
    format!(
        "{}:{}",
        target["payload"]["root"], target["payload"]["parent"]
    )
}
impl Discussion {
    pub fn new(engine: &mut UiEngine) -> Self {
        Self {
            tabs: crate::tabs::Motion::new(engine),
            panel: crate::tabs::Motion::new(engine),
            closing: None,
            thread: None,
            focused: None,
            composer: None,
            emotes: Emotes::default(),
            grid: false,
            failed: false,
            sending: false,
            supplement: 0,
            receipt: None,
            waiting_ime: None,
            drafts: HashMap::new(),
            last: None,
            epoch: 0,
            fetch: None,
            focus_epoch: 0,
            focus_fetch: None,
        }
    }
    pub fn teardown(&mut self, engine: &mut UiEngine) -> Result<()> {
        self.reset();
        self.tabs.teardown(engine)?;
        self.panel.teardown(engine)?;
        Ok(())
    }
    pub fn close_thread(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        if let Some(task) = self.fetch.take() {
            task.abort();
        }
        self.thread = None;
    }
    pub fn clear_focus(&mut self) {
        self.focus_epoch = self.focus_epoch.wrapping_add(1);
        if let Some(task) = self.focus_fetch.take() {
            task.abort();
        }
        self.focused = None;
    }
    pub fn leave(&mut self) {
        self.close_thread();
        self.clear_focus();
        self.tabs.stop();
        self.panel.stop();
        self.closing = None;
        self.drafts.clear();
        self.last = None;
        self.composer = None;
        self.receipt = None;
        self.grid = false;
        self.sending = false;
        self.failed = false;
        self.waiting_ime = None;
        self.emotes.used.clear();
    }
    pub fn reset(&mut self) {
        self.leave();
        self.emotes = Emotes {
            epoch: self.emotes.epoch + 1,
            ..Default::default()
        };
    }
    pub fn draft(&self) -> Option<&Draft> {
        let key = self.last.as_ref()?;
        let draft = self.drafts.get(key)?;
        if let Some(thread) = &self.thread
            && draft.target["payload"]["root"] != thread.target["root"]
        {
            return None;
        }
        Some(draft)
    }
}
// Apply only confirmed mutations to loaded rows. Starting over from page
// one here discards the opaque cursor and can move a reader by many screens.
fn bump(v: &mut Value, up: bool) {
    let count = v.as_u64().unwrap_or(0);
    *v = json!(if up {
        count.saturating_add(1)
    } else {
        count.saturating_sub(1)
    });
}
fn update_row(item: &mut Value, payload: &Value, delete: bool) -> bool {
    if !item.is_object() || item["rpid"] != payload["rpid"] {
        return false;
    }
    if delete {
        *item = Value::Null;
    } else if item["liked"] != payload["liked"] {
        item["liked"] = payload["liked"].clone();
        bump(&mut item["likeCount"], payload["liked"] == true);
    }
    true
}
pub(super) fn patch_comments_like(page: &mut Value, payload: &Value) -> bool {
    update_list(page, payload, false)
}

fn update_list(page: &mut Value, payload: &Value, delete: bool) -> bool {
    if !page.is_object() {
        return false;
    }
    let mut changed = false;
    for key in ["root", "pinned"] {
        if let Some(row) = page.get_mut(key) {
            changed |= update_row(row, payload, delete);
        }
    }
    if let Some(list) = page["items"].as_array_mut() {
        for row in list.iter_mut() {
            changed |= update_row(row, payload, delete);
        }
        if delete {
            list.retain(Value::is_object);
        }
    }
    if changed && delete {
        bump(&mut page["total"], false);
    }
    changed
}
fn update_parent(page: &mut Value, root: &Value, child: &Value, delete: bool) {
    let apply = |row: &mut Value| {
        if !row.is_object() || row["rpid"] != *root {
            return;
        }
        bump(&mut row["replyCount"], !delete);
        if let Some(items) = row["repliesPreview"].as_array_mut() {
            items.retain(|item| item["rpid"] != child["rpid"]);
            if !delete {
                items.insert(0, child.clone());
                items.truncate(2);
            }
        }
    };
    if let Some(item) = page.get_mut("pinned") {
        apply(item);
    }
    if let Some(items) = page.get_mut("items").and_then(Value::as_array_mut) {
        items.iter_mut().for_each(apply);
    }
}
fn insert_comment(page: &mut Value, comment: Value) -> bool {
    let Some(list) = page.get_mut("items").and_then(Value::as_array_mut) else {
        return false;
    };
    if !list.iter().any(|v| v["rpid"] == comment["rpid"]) {
        list.insert(0, comment);
        bump(&mut page["total"], true);
    }
    true
}
fn has_continuation(data: &Value) -> bool {
    data["next"].as_u64().is_some_and(|v| v > 0) || !s(&data["nextOffset"]).is_empty()
}
impl App {
    pub(super) fn patch_discussion_like(&mut self, payload: &Value) -> bool {
        let mut changed = false;
        if let Some(t) = self.discussion.thread.as_mut() {
            changed |= update_row(&mut t.original, payload, false);
            changed |= update_list(&mut t.page, payload, false);
        }
        if let Some(f) = self.discussion.focused.as_mut() {
            if let Some(root) = f.root.as_mut() {
                changed |= update_row(root, payload, false);
            }
            for reply in &mut f.replies {
                changed |= update_row(reply, payload, false);
            }
        }
        changed
    }

    pub(super) fn active_comment_target(&self) -> Option<Value> {
        let extra = &self.screen.page.extra;
        let comments = &extra["comments"];
        let p = &self.screen.route.params;
        if !s(&comments["oidStr"]).is_empty() {
            return Some(json!({
                "oidStr": comments["oidStr"],
                "replyType": comments["replyType"].as_u64().unwrap_or(1).max(1),
            }));
        }
        match self.screen.route.name {
            "detail" | "player" if extra["detail"].is_object() => Some(json!({
                "videoId": extra["detail"]["bvid"],
                "aid": extra["detail"]["aid"],
            })),
            "dynamic" => {
                let art = &extra["article"];
                let oid = if !s(&art["commentIdStr"]).is_empty() {
                    s(&art["commentIdStr"])
                } else if !s(&p["oidStr"]).is_empty() {
                    s(&p["oidStr"])
                } else if !s(&p["commentIdStr"]).is_empty() {
                    s(&p["commentIdStr"])
                } else if !s(&art["id"]).is_empty() {
                    s(&art["id"])
                } else {
                    s(&p["dynamicId"])
                };
                if oid.is_empty() {
                    return None;
                }
                let ty = art["commentType"]
                    .as_u64()
                    .filter(|&v| v > 0)
                    .or_else(|| p["replyType"].as_u64().filter(|&v| v > 0))
                    .or_else(|| p["commentType"].as_u64().filter(|&v| v > 0))
                    .unwrap_or(17);
                Some(json!({"oidStr": oid, "replyType": ty}))
            }
            "comments" => {
                if !s(&p["oidStr"]).is_empty() {
                    Some(json!({
                        "oidStr": p["oidStr"],
                        "replyType": p["replyType"].as_u64().unwrap_or(1).max(1),
                    }))
                } else if !s(&p["videoId"]).is_empty() || p["aid"].as_u64().is_some_and(|v| v > 0) {
                    Some(json!({
                        "videoId": p["videoId"],
                        "aid": p["aid"],
                    }))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(super) fn ensure_focus_comment(&mut self) {
        if !matches!(
            self.screen.route.name,
            "detail" | "player" | "dynamic" | "comments"
        ) {
            return;
        }
        let p = &self.screen.route.params;
        if p["watchFocusDismissed"] == true {
            return;
        }
        let parse_u64 = |v: &Value| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .unwrap_or(0)
        };
        let target_rpid = parse_u64(&p["focusRpid"]);
        let focus_root = parse_u64(&p["focusRootRpid"]);
        let root_rpid = if focus_root > 0 {
            focus_root
        } else {
            target_rpid
        };
        if root_rpid == 0 {
            return;
        }
        let Some(target) = self.active_comment_target() else {
            return;
        };
        let key = format!(
            "{}:{}:{}:{}:{}",
            self.screen.route.name,
            target["oidStr"]
                .as_str()
                .or_else(|| target["videoId"].as_str())
                .unwrap_or_default(),
            target["replyType"].as_u64().unwrap_or(1),
            root_rpid,
            target_rpid,
        );
        if self
            .discussion
            .focused
            .as_ref()
            .is_some_and(|f| f.key == key && (f.loading || f.root.is_some() || f.error.is_some()))
        {
            return;
        }
        let auto_reply = p["autoReply"] == true;
        if let Some(task) = self.discussion.focus_fetch.take() {
            task.abort();
        }
        self.discussion.focus_epoch = self.discussion.focus_epoch.wrapping_add(1);
        let epoch = self.discussion.focus_epoch;
        self.discussion.focused = Some(FocusedComment {
            key,
            target: target.clone(),
            root_rpid,
            target_rpid,
            loading: true,
            error: None,
            root: None,
            replies: Vec::new(),
            auto_reply,
            auto_reply_fired: false,
        });
        let mut req = target;
        req["root"] = json!(root_rpid);
        req["page"] = json!(1);
        req["pageSize"] = json!(20);
        let (host, tx) = (self.host.clone(), self.tx.clone());
        self.discussion.focus_fetch = Some(
            self.runtime
                .spawn(async move {
                    let _ = tx.send(Event::FocusComment(
                        epoch,
                        catalog::video_replies(&host, req).await,
                    ));
                })
                .abort_handle(),
        );
        self.invalidate();
    }

    pub(super) fn focus_comment_received(&mut self, id: u64, result: crate::model::Result<Value>) {
        if id != self.discussion.focus_epoch {
            return;
        }
        self.discussion.focus_fetch = None;
        let Some(f) = self.discussion.focused.as_mut() else {
            return;
        };
        f.loading = false;
        let mut open_composer: Option<Value> = None;
        match result {
            Ok(data) => {
                let root = data["root"].is_object().then(|| data["root"].clone());
                let replies = data["items"].as_array().cloned().unwrap_or_default();
                let target_rpid = f.target_rpid;
                let root_rpid = f.root_rpid;
                let target = f.target.clone();
                if root.is_none() && replies.is_empty() {
                    f.error = Some("原评论已被删除或不可见".into());
                } else {
                    f.root = root.clone();
                    f.replies = replies.clone();
                    f.error = None;
                    // For a child reply inside a thread, open the inline thread
                    // panel pre-seeded with the fetched root and replies so the
                    // target reply is visible immediately.
                    if target_rpid > 0 && target_rpid != root_rpid {
                        let mut thread_target = target.clone();
                        thread_target["root"] = json!(root_rpid);
                        self.discussion.thread = Some(Replies {
                            target: thread_target,
                            original: root.clone().unwrap_or(Value::Null),
                            page: data,
                            error: None,
                            loading: false,
                        });
                    }
                    if f.auto_reply
                        && !f.auto_reply_fired
                        && self.auth["status"] == "authenticated"
                        && self.discussion.composer.is_none()
                    {
                        f.auto_reply_fired = true;
                        let matched = if target_rpid > 0 && target_rpid != root_rpid {
                            replies
                                .iter()
                                .find(|r| r["rpid"].as_u64() == Some(target_rpid))
                                .cloned()
                        } else {
                            root.clone()
                        };
                        let parent = if target_rpid > 0 {
                            target_rpid
                        } else {
                            root_rpid
                        };
                        let mut payload = target;
                        payload["root"] = json!(root_rpid);
                        payload["parent"] = json!(parent);
                        let (name, quote) = if let Some(item) = matched {
                            let text = s(&item["message"]).replace(['\n', '\r'], " ");
                            let q = if text.is_empty()
                                && item["pictures"]
                                    .as_array()
                                    .is_some_and(|a| !a.is_empty())
                            {
                                "[图片]".into()
                            } else {
                                text
                            };
                            (s(&item["memberName"]).to_owned(), q)
                        } else {
                            (
                                s(&self.screen.route.params["focusActor"]).to_owned(),
                                s(&self.screen.route.params["focusExcerpt"]).to_owned(),
                            )
                        };
                        open_composer = Some(json!({
                            "name": name,
                            "quote": quote,
                            "payload": payload,
                        }));
                    }
                }
            }
            Err(e) => {
                let lowered = e.to_lowercase();
                let missing = ["12006", "-404", "12022", "没有该评论", "不存在", "已删除"]
                    .iter()
                    .any(|k| lowered.contains(k));
                f.error = Some(if missing {
                    "原评论已被删除或不可见".into()
                } else {
                    e
                });
            }
        }
        if let Some(target) = open_composer {
            self.begin_comment(target);
        } else {
            self.invalidate();
        }
    }

    // Inspect the actual mounted scroll lane. Its maximum already accounts for
    // a pinned header, composer, bottom inset and partially visible rows.
    pub(super) fn page_discussion(&mut self) {
        if self.rebuild
            || self.loading
            || self.modal.is_some()
            || self.discussion.composer.is_some()
            || self.discussion.sending
            || self.mutation.is_some()
            || self.previous.is_some()
            || !matches!(
                self.screen.route.name,
                "detail" | "player" | "dynamic" | "comments"
            )
            || self.fullscreen()
        {
            return;
        }
        let near_end = |id| {
            self.scene.lanes.get(id).is_some_and(|lane| {
                let remaining = lane.state.max_offset()[1] - lane.state.offset()[1];
                remaining <= (lane.state.viewport_size()[1] * 0.55).clamp(96., 540.)
            })
        };
        if let Some(t) = &self.discussion.thread {
            if !t.loading
                && t.error.is_none()
                && t.page["hasMore"] == true
                && near_end("watch-thread")
            {
                self.request_replies(true);
            }
            return;
        }
        if self.screen.route.name == "comments" {
            if !self.fetching
                && !self.appending
                && self.screen.page.next.is_some()
                && near_end("comments-list")
            {
                self.append();
            }
            return;
        }
        let comment_lane_near = near_end("watch-side-comments")
            || near_end("watch-mobile-comments")
            || near_end("dynamic-side-comments")
            || near_end("dynamic-mobile-comments");
        if self.extras.is_some() || !comment_lane_near {
            return;
        }
        let extra = &self.screen.page.extra;
        let data = &extra["comments"];
        let has_host = if self.screen.route.name == "dynamic" {
            extra["article"].is_object()
        } else {
            !extra["detail"].is_null()
        };
        if data["isEnd"] != false
            || extra["commentsMoreError"].is_string()
            || extra["commentsError"].is_string()
            || !has_host
            || (extra["commentSort"] == "time")
                != (self.screen.route.params["commentSort"] == "time")
            || !has_continuation(data)
        {
            return;
        }
        // Pass cursors to the request, never to persistent navigation state.
        self.fetch_comment_page(data["next"].clone(), data["nextOffset"].clone());
    }

    fn request_replies(&mut self, append: bool) {
        let Some(t) = self.discussion.thread.as_mut() else {
            return;
        };
        if append && (t.loading || t.page["hasMore"] != true) {
            return;
        }
        if let Some(task) = self.discussion.fetch.take() {
            task.abort();
        }
        t.loading = true;
        t.error = None;
        let mut req = t.target.clone();
        req["page"] = json!(if append {
            t.page["page"].as_u64().unwrap_or(1) + 1
        } else {
            1
        });
        req["pageSize"] = json!(20);
        self.discussion.epoch += 1;
        let (host, tx, epoch) = (self.host.clone(), self.tx.clone(), self.discussion.epoch);
        self.discussion.fetch = Some(
            self.runtime
                .spawn(async move {
                    let _ = tx.send(Event::Replies(
                        epoch,
                        append,
                        catalog::video_replies(&host, req).await,
                    ));
                })
                .abort_handle(),
        );
        self.invalidate();
    }
    pub(super) fn replies_received(
        &mut self,
        id: u64,
        append: bool,
        result: crate::model::Result<Value>,
    ) {
        if id != self.discussion.epoch {
            return;
        }
        let Some(t) = self.discussion.thread.as_mut() else {
            return;
        };
        self.discussion.fetch = None;
        t.loading = false;
        match result {
            Ok(mut data) => {
                if append
                    && data["page"].as_u64().unwrap_or(0) <= t.page["page"].as_u64().unwrap_or(0)
                {
                    t.error = Some("未取得下一页回复".into());
                    self.invalidate();
                    return;
                }
                if append
                    && let Some(old) = t.page["items"].as_array_mut()
                    && let Some(new) = data["items"].as_array_mut()
                {
                    let mut seen: std::collections::HashSet<_> =
                        old.iter().map(|v| v["rpid"].to_string()).collect();
                    old.extend(new.drain(..).filter(|v| seen.insert(v["rpid"].to_string())));
                    std::mem::swap(old, new);
                }
                t.page = data;
            }
            Err(e) => t.error = Some(e),
        }
        self.invalidate()
    }
    pub(super) fn thread_back(&mut self) {
        self.discussion.close_thread();
        self.discussion.tabs.slide(self.reduced, [-16., 0.]);
        self.focus = None;
        self.hover = None;
        self.invalidate()
    }
    fn load_emotes(&mut self) {
        let e = &mut self.discussion.emotes;
        if e.pending || !e.packages.is_empty() {
            return;
        }
        e.pending = true;
        e.error = false;
        e.epoch += 1;
        let (host, tx, id) = (self.host.clone(), self.tx.clone(), e.epoch);
        self.runtime.spawn(async move {
            let _ = tx.send(Event::Emotes(
                id,
                call(&host, "comments.emotePanel", json!({"business":"reply"})).await,
            ));
        });
    }
    pub(super) fn emotes_received(&mut self, id: u64, result: crate::model::Result<Value>) {
        let e = &mut self.discussion.emotes;
        if id != e.epoch {
            return;
        }
        e.pending = false;
        if let Ok(mut panel) = result
            && let Some(list) = panel["packages"].as_array_mut()
        {
            for package in list.iter_mut() {
                let tag = |v: &mut Value| {
                    if let Some(url) = v.as_str()
                        && url.starts_with("https://")
                    {
                        *v = json!(format!("emote:{url}"));
                    }
                };
                tag(&mut package["iconUrl"]);
                if let Some(items) = package["emotes"].as_array_mut() {
                    for item in items {
                        tag(&mut item["url"]);
                    }
                }
            }
            e.packages = list
                .drain(..)
                .filter(|v| v["emotes"].as_array().is_some_and(|a| !a.is_empty()))
                .collect();
        }
        e.error = e.packages.is_empty();
        if self.discussion.composer.is_some() && self.discussion.grid {
            self.invalidate()
        }
    }
    pub(super) fn show_grid(&mut self, grid: bool) {
        let d = &mut self.discussion;
        // A hardware keyboard can keep the IME hidden. Limit how long the
        // replacement panel reserves its height when switching back to text.
        d.waiting_ime = (self.platform.uses_native_editor()
            && !grid
            && self.keyboard.height == 0.
            && (d.grid || self.keyboard.last > 0.))
            .then(|| crate::motion::now() + Duration::from_millis(380));
        d.grid = grid;
        if grid {
            d.panel.slide(self.reduced, [0., 14.]);
            let mut pos = self.scene.offsets();
            pos.remove("comment.emotes");
            pos.remove("comment.packs");
            self.offsets = Some(pos);
            d.emotes.selected = 0;
            d.emotes.shown.clone_from(&d.emotes.recent);
            self.load_emotes();
        }
        self.editor.active = true;
        self.invalidate();
    }
    fn begin_comment(&mut self, mut target: Value) {
        self.close_input_session();
        let grid = target.get_mut("grid").is_some_and(|v| v.take() == true);
        let key = draft_key(&target);
        let draft = self.discussion.drafts.remove(&key);
        let mut editor = Editor::input(String::new());
        if let Some(d) = draft {
            editor.text = d.text;
            editor.cursor = d.caret;
        }
        self.editor = editor;
        self.focus = None;
        self.discussion.closing = None;
        self.discussion.composer = Some(target);
        self.discussion.failed = false;
        self.modal = Some(Modal::Input("发表评论".into(), run("watch.send")));
        // Warm the catalogue while typing. Images are requested only when
        // mounted, and opening the grid joins a pending load or retries it.
        if !grid {
            self.load_emotes();
        }
        self.show_grid(grid);
    }
    pub(super) fn close_comment(&mut self, save: bool) {
        let d = &mut self.discussion;
        if let Some(target) = d.composer.take() {
            if !self.reduced
                && let Some(modal) = self.modal.take()
            {
                self.popup.hide(modal);
                if self.popup.closing().is_some() {
                    d.closing = Some(Draft {
                        target: target.clone(),
                        text: self.editor.text.clone(),
                        caret: self.editor.cursor,
                    });
                }
            }
            let key = draft_key(&target);
            if save && !self.editor.text.trim().is_empty() {
                d.drafts.insert(
                    key.clone(),
                    Draft {
                        target,
                        text: std::mem::take(&mut self.editor.text),
                        caret: self.editor.cursor,
                    },
                );
                d.last = Some(key);
            } else if d.last.as_ref() == Some(&key) {
                d.last = None;
            }
        }
        if d.closing.is_none() {
            d.grid = false;
            self.popup.cancel();
        }
        d.waiting_ime = None;
        d.failed = false;
        d.sending = false;
        self.modal = None;
        d.panel.stop();
        self.close_input_session();
        self.editor = Editor::default();
        self.focus = None;
        self.invalidate();
    }
    pub(super) fn send_comment(&mut self) {
        let Some(target) = self.discussion.composer.as_ref() else {
            return;
        };
        if self.discussion.sending || self.mutation.is_some() || self.editor.text.trim().is_empty()
        {
            return;
        }
        let mut payload = target["payload"].clone();
        let msg = self.editor.text.trim();
        payload["message"] = if !payload["root"].is_null() && payload["parent"] != payload["root"] {
            json!(format!("回复 @{}：{}", s(&target["name"]), msg))
        } else {
            json!(msg)
        };
        self.discussion.sending = true;
        self.discussion.failed = false;
        self.mutate("comments.post", payload)
    }
    pub(super) fn comment_changed(&mut self, method: &str, payload: &Value) {
        if method == "comments.post" && self.discussion.sending {
            self.close_comment(false);
        }
        if method == "comments.delete" {
            self.discussion.drafts.retain(|_, draft| {
                let p = &draft.target["payload"];
                p["parent"] != payload["rpid"] && p["root"] != payload["rpid"]
            });
        }
        let page = &mut self.screen.edit().extra["comments"];
        let thread = &mut self.discussion.thread;
        let focused = &mut self.discussion.focused;
        if method == "comments.post" {
            if let Some(posted) = self
                .discussion
                .receipt
                .take()
                .filter(|item| item["rpid"].as_u64().is_some_and(|id| id > 0))
            {
                let root = &payload["root"];
                if root.is_null() {
                    if insert_comment(page, posted) {
                        return;
                    }
                } else {
                    update_parent(page, root, &posted, false);
                    if let Some(f) = focused
                        && f.root_rpid == root.as_u64().unwrap_or(0)
                    {
                        if let Some(f_root) = f.root.as_mut() {
                            bump(&mut f_root["replyCount"], true);
                            if let Some(items) = f_root["repliesPreview"].as_array_mut() {
                                items.retain(|item| item["rpid"] != posted["rpid"]);
                                items.insert(0, posted.clone());
                                items.truncate(2);
                            }
                        }
                        if !f.replies.iter().any(|v| v["rpid"] == posted["rpid"]) {
                            f.replies.insert(0, posted.clone());
                        }
                    }
                    if let Some(t) = thread
                        && &t.target["root"] == root
                        && !insert_comment(&mut t.page, posted)
                    {
                        self.request_replies(false);
                    }
                    return;
                }
            }
        } else {
            let delete = method == "comments.delete";
            let mut updated = update_list(page, payload, delete);
            if let Some(f) = focused {
                if let Some(f_root) = f.root.as_mut()
                    && update_row(f_root, payload, delete)
                {
                    if delete {
                        f.root = None;
                        f.error = Some("原评论已删除".into());
                    }
                    updated = true;
                }
                let before_len = f.replies.len();
                for row in &mut f.replies {
                    updated |= update_row(row, payload, delete);
                }
                if delete {
                    f.replies.retain(Value::is_object);
                    if f.replies.len() != before_len
                        && let Some(f_root) = f.root.as_mut()
                    {
                        bump(&mut f_root["replyCount"], false);
                    }
                }
            }
            if let Some(t) = thread {
                if delete && t.target["root"] == payload["rpid"] {
                    self.thread_back();
                    return;
                }
                updated |= update_row(&mut t.original, payload, delete);
                if update_list(&mut t.page, payload, delete) {
                    if delete {
                        update_parent(page, &t.target["root"], payload, true);
                    }
                    updated = true;
                }
            }
            if updated {
                return;
            }
        }
        // Recover via a fresh server page if a receipt did not include a
        // renderable comment or arrived after its target was unloaded.
        if self.screen.route.name == "comments" {
            self.load(true);
            return;
        }
        if self.discussion.thread.is_some() {
            self.request_replies(false);
        }
        merge(
            &mut self.screen.route.params,
            json!({"commentNext":null,"commentOffset":null}),
        );
        self.refresh_comments()
    }
    pub(super) fn watch_action(&mut self, engine: &mut UiEngine, key: &str, v: Value) {
        match key {
            "watch.tab" => {
                let at = |k: &str| {
                    [
                        v[k][0].as_f64().unwrap_or(4.) as f32,
                        v[k][1].as_f64().unwrap_or(24.) as f32,
                    ]
                };
                self.discussion
                    .tabs
                    .start(engine, self.reduced, at("from"), at("to"));
                let name = s(&v["tab"]);
                if name == "queue"
                    && let Some(params) = self.screen.route.params.as_object_mut()
                {
                    params.remove("watchSection");
                    self.scene.watch.inline_episode.reset();
                }
                merge(
                    &mut self.screen.route.params,
                    json!({"watchSide":name,"watchMobile":name}),
                );
                self.focus = None;
                self.hover = None;
            }
            "watch.thread" => {
                self.discussion.thread = Some(Replies {
                    target: v["payload"].clone(),
                    original: v["original"].clone(),
                    ..Default::default()
                });
                self.discussion.tabs.slide(self.reduced, [20., 0.]);
                self.focus = None;
                self.hover = None;
                self.request_replies(false);
            }
            "watch.threadBack" => self.thread_back(),
            "watch.replies" => self.request_replies(v == true),
            "watch.compose" => self.begin_comment(v),
            "watch.grid" => self.show_grid(!self.discussion.grid),
            "watch.retryEmotes" => self.load_emotes(),
            "watch.package" => {
                self.discussion.panel.slide(self.reduced, [0., 6.]);
                self.discussion.emotes.selected = v.as_u64().unwrap_or(0) as usize;
                let mut pos = self.scene.offsets();
                pos.remove("comment.emotes");
                self.offsets = Some(pos);
            }
            "watch.emote" => {
                if self.discussion.sending {
                    return;
                }
                let token = s(&v["text"]).to_owned();
                if token.is_empty() {
                    return;
                }
                self.discussion.emotes.remember(v);
                self.text(&token);
                self.sync_native_programmatic_edit();
            }
            "watch.erase" => {
                self.key(engine, Key::Backspace);
                self.sync_native_programmatic_edit();
            }
            "watch.retryFocus" => {
                self.discussion.clear_focus();
                self.ensure_focus_comment();
            }
            "watch.dismissFocus" => {
                self.discussion.clear_focus();
                merge(
                    &mut self.screen.route.params,
                    json!({"watchFocusDismissed": true}),
                );
            }
            "watch.send" => self.send_comment(),
            _ => return,
        }
        self.invalidate()
    }
}
