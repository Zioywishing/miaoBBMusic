//! Video-local replies and drafts. Thread requests do not navigate the player.
//! Only the emote catalogue and recents survive leaving a video (per account).
use super::*;
use crate::catalog::social_id;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyRequest {
    page: u32,
    page_size: u32,
    read: catalog::ReadPolicy,
}
#[derive(Deserialize)]
struct FocusPlan {
    key: String,
    target: Value,
    root: String,
    focus: String,
    auto: bool,
    #[serde(flatten)]
    request: ReplyRequest,
}
#[derive(Deserialize)]
struct FocusResult {
    error: Option<String>,
    thread: bool,
    compose: bool,
    parent: Option<String>,
    index: Option<isize>,
}
#[derive(Deserialize)]
struct ReplyPage {
    error: Option<String>,
    indices: Vec<usize>,
}
#[derive(Deserialize)]
struct DraftPlan {
    key: String,
    keep: bool,
}
#[derive(Deserialize)]
struct SendPlan {
    submit: bool,
    prefix: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Posted {
    reload: bool,
    refresh: bool,
    retry: bool,
    main: bool,
    parent: bool,
    focus: bool,
    thread: bool,
    preview_limit: usize,
}

fn rows(data: &Value) -> &[Value] {
    data["items"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
fn page_number(data: &Value) -> u32 {
    data["page"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or_default()
}
fn reply_ids(data: &Value) -> Vec<String> {
    rows(data)
        .iter()
        .map(|item| social_id(&item["rpid"]))
        .collect()
}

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
}
#[derive(Clone, Copy, PartialEq, serde::Serialize)]
struct Availability {
    #[serde(rename = "type")]
    event: &'static str,
    route: &'static str,
    thread: bool,
    pending: bool,
    failed: bool,
    more: bool,
    host: bool,
    sorted: bool,
    cursor: bool,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Next {
    None,
    Replies,
    Append,
    Panel,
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
    availability: Option<(Availability, Next)>,
    epoch: u64,
    fetch: Option<AbortHandle>,
    focus_epoch: u64,
    focus_fetch: Option<AbortHandle>,
}
fn draft_input(target: &Value, save: bool, text: bool) -> Value {
    let p = &target["payload"];
    json!({"type":"draft","save":save,"text":text,
        "oid":social_id(&p["oidStr"]),"kind":p["replyType"].as_u64().and_then(|n|u32::try_from(n).ok()).unwrap_or_default(),
        "aid":social_id(&p["aid"]),"video":catalog::token(&p["videoId"]),
        "root":social_id(&p["root"]),"parent":social_id(&p["parent"])})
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
            availability: None,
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
        self.availability = None;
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
fn update_parent(page: &mut Value, root: &Value, child: &Value, preview: Option<usize>) {
    let apply = |row: &mut Value| {
        if !row.is_object() || row["rpid"] != *root {
            return;
        }
        bump(&mut row["replyCount"], preview.is_some());
        if let Some(items) = row["repliesPreview"].as_array_mut() {
            items.retain(|item| item["rpid"] != child["rpid"]);
            if let Some(limit) = preview {
                items.insert(0, child.clone());
                items.truncate(limit);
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
fn prepend(page: &mut Value, comment: Value) {
    if let Some(list) = page["items"].as_array_mut() {
        list.insert(0, comment);
        bump(&mut page["total"], true);
    }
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

    pub(super) fn ensure_focus_comment(&mut self) {
        let route = &self.screen.route;
        let extra = &self.screen.page.extra;
        let mut input = catalog::discussion_input(route, extra);
        let p = &route.params;
        input["type"] = json!("focus");
        input["dismissed"] = json!(p["watchFocusDismissed"] == true);
        input["auto"] = json!(p["autoReply"] == true);
        input["current"] = json!(self.discussion.focused.as_ref().map(|f| f.key.as_str()));
        let Some(Some(plan)) = self.social::<Option<FocusPlan>>(input) else {
            return;
        };
        let Ok(root_rpid) = plan.root.parse::<u64>() else {
            self.notify("无效的评论定位");
            return;
        };
        let target_rpid = plan.focus.parse::<u64>().unwrap_or_default();
        let target = if plan.target["video"] == true {
            let source = if self.screen.page.extra["detail"].is_object() {
                &self.screen.page.extra["detail"]
            } else {
                &self.screen.route.params
            };
            let video = source.get("bvid").unwrap_or(&source["videoId"]);
            json!({"videoId":video,"aid":source["aid"]})
        } else {
            plan.target
        };
        self.discussion.clear_focus();
        let epoch = self.discussion.focus_epoch;
        self.discussion.focused = Some(FocusedComment {
            key: plan.key,
            target: target.clone(),
            root_rpid,
            target_rpid,
            loading: true,
            auto_reply: plan.auto,
            ..Default::default()
        });
        let mut req = target;
        req["root"] = json!(root_rpid);
        req["page"] = json!(plan.request.page);
        req["pageSize"] = json!(plan.request.page_size);
        let (host, tx) = (self.host.clone(), self.tx.clone());
        self.discussion.focus_fetch = Some(
            self.runtime
                .spawn(async move {
                    let result = catalog::video_replies(&host, req, plan.request.read).await;
                    let _ = tx.send(Event::FocusComment(epoch, result));
                })
                .abort_handle(),
        );
        self.invalidate();
    }

    pub(super) fn focus_comment_received(&mut self, id: u64, result: crate::model::Result<Value>) {
        if id != self.discussion.focus_epoch {
            return;
        }
        let Some(f) = self.discussion.focused.as_mut().filter(|f| f.loading) else {
            return;
        };
        self.discussion.focus_fetch = None;
        f.loading = false;
        let missing = result.as_ref().is_err_and(|e| {
            ["12006", "-404", "12022", "没有该评论", "不存在", "已删除"]
                .iter()
                .any(|key| e.contains(key))
        });
        let data = result.as_ref().ok().unwrap_or(&Value::Null);
        let decision=self.scene.script.program().social::<FocusResult>(&json!({
            "type":"focused","root":f.root_rpid.to_string(),"target":social_id(&json!(f.target_rpid)),
            "replies":reply_ids(data),"hasRoot":data["root"].is_object(),"missing":missing,
            "failed":result.is_err(),"auto":f.auto_reply,"fired":f.auto_reply_fired,
            "signedIn":self.auth["status"]=="authenticated","editing":self.discussion.composer.is_some()
        }));
        let Ok(plan) = decision else {
            f.error = Some("定位评论失败，请重试".into());
            self.invalidate();
            return;
        };
        f.error = plan.error.or_else(|| result.as_ref().err().cloned());
        if f.error.is_some() {
            self.invalidate();
            return;
        }
        f.root = data["root"].is_object().then(|| data["root"].clone());
        f.replies = rows(data).to_vec();
        let mut target = f.target.clone();
        target["root"] = json!(f.root_rpid);
        let mut composer = None;
        if plan.compose {
            let Some(parent) = plan.parent.and_then(|v| v.parse::<u64>().ok()) else {
                f.error = Some("回复目标无效".into());
                self.invalidate();
                return;
            };
            f.auto_reply_fired = true;
            let matched = if plan.thread {
                plan.index.and_then(|i| f.replies.get(i as usize))
            } else {
                f.root.as_ref()
            };
            let (name, quote) = if let Some(item) = matched {
                let mut text = s(&item["message"]).replace(['\n', '\r'], " ");
                if text.is_empty() && item["pictures"].as_array().is_some_and(|a| !a.is_empty()) {
                    text = "[图片]".into();
                }
                (s(&item["memberName"]), text)
            } else {
                let p = &self.screen.route.params;
                (s(&p["focusActor"]), s(&p["focusExcerpt"]).to_owned())
            };
            let mut payload = target.clone();
            payload["parent"] = json!(parent);
            composer = Some(json!({"name":name,"quote":quote,"payload":payload}));
        }
        if plan.thread {
            let original = f.root.clone().unwrap_or_default();
            self.discussion.close_thread();
            self.discussion.thread = Some(Replies {
                target,
                original,
                page: result.unwrap_or_default(),
                ..Default::default()
            });
        }
        if let Some(target) = composer {
            self.begin_comment(target)
        } else {
            self.invalidate()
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
        let route = self.screen.route.name;
        let extra = &self.screen.page.extra;
        let data = &extra["comments"];
        let thread = self.discussion.thread.as_ref();
        let (near, pending, failed, more) = if let Some(t) = thread {
            (
                near_end("watch-thread"),
                t.loading,
                t.error.is_some(),
                t.page["hasMore"] == true,
            )
        } else if route == "comments" {
            (
                near_end("comments-list"),
                self.fetching || self.appending,
                self.error.is_some(),
                self.screen.page.next.is_some(),
            )
        } else {
            (
                near_end("watch-side-comments")
                    || near_end("watch-mobile-comments")
                    || near_end("dynamic-side-comments")
                    || near_end("dynamic-mobile-comments"),
                self.extras.is_some(),
                extra["commentsMoreError"].is_string() || extra["commentsError"].is_string(),
                data["isEnd"] == false,
            )
        };
        if !near {
            return;
        }
        let state = Availability {
            event: "page",
            route,
            thread: thread.is_some(),
            pending,
            failed,
            more,
            host: extra["detail"].is_object() || extra["article"].is_object(),
            sorted: (extra["commentSort"] == "time")
                == (self.screen.route.params["commentSort"] == "time"),
            cursor: data["next"].as_u64().is_some_and(|v| v > 0)
                || !s(&data["nextOffset"]).is_empty(),
        };
        // Idle frames only compare scalar lane facts. Cursor values stay native.
        let next = match self.discussion.availability {
            Some((last, action)) if last == state => action,
            _ => {
                let Ok(action) = self.scene.script.program().social::<Next>(&state) else {
                    self.discussion.availability = Some((state, Next::None));
                    self.notify("评论分页失败，请手动重试");
                    return;
                };
                self.discussion.availability = Some((state, action));
                action
            }
        };
        match next {
            Next::None => {}
            Next::Replies => self.request_replies(true),
            Next::Append => self.append(),
            Next::Panel => {
                self.fetch_comment_page(data["next"].clone(), data["nextOffset"].clone())
            }
        }
    }

    fn request_replies(&mut self, append: bool) {
        let Some(thread) = self.discussion.thread.as_ref() else {
            return;
        };
        let input = json!({"type":"replies","append":append,"loading":thread.loading,
            "more":thread.page["hasMore"]==true,"page":page_number(&thread.page)});
        let Some(Some(plan)) = self.social::<Option<ReplyRequest>>(input) else {
            return;
        };
        let Some(t) = self.discussion.thread.as_mut() else {
            return;
        };
        if let Some(task) = self.discussion.fetch.take() {
            task.abort()
        }
        t.loading = true;
        t.error = None;
        let mut req = t.target.clone();
        req["page"] = json!(plan.page);
        req["pageSize"] = json!(plan.page_size);
        self.discussion.epoch += 1;
        let (host, tx, epoch) = (self.host.clone(), self.tx.clone(), self.discussion.epoch);
        self.discussion.fetch = Some(
            self.runtime
                .spawn(async move {
                    let _ = tx.send(Event::Replies(
                        epoch,
                        append,
                        catalog::video_replies(&host, req, plan.read).await,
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
        if !t.loading {
            return;
        }
        self.discussion.fetch = None;
        t.loading = false;
        match result {
            Ok(mut data) => {
                let input = json!({"type":"replyPage","append":append,"previous":page_number(&t.page),
                    "page":page_number(&data),"existing":if append{reply_ids(&t.page)}else{vec![]},
                    "incoming":reply_ids(&data)});
                let Ok(plan) = self.scene.script.program().social::<ReplyPage>(&input) else {
                    t.error = Some("回复列表加载失败，请重试".into());
                    self.invalidate();
                    return;
                };
                if let Some(error) = plan.error {
                    t.error = Some(error);
                    self.invalidate();
                    return;
                }
                if append
                    && let Some(old) = t.page["items"].as_array_mut()
                    && let Some(new) = data["items"].as_array_mut()
                {
                    if plan.indices.iter().any(|&i| i >= new.len()) {
                        t.error = Some("回复列表数据无效".into());
                        self.invalidate();
                        return;
                    }
                    old.extend(plan.indices.into_iter().map(|i| new[i].take()));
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
        if self.social::<bool>(
            json!({"type":"emotes","pending":self.discussion.emotes.pending,
            "loaded":!self.discussion.emotes.packages.is_empty()}),
        ) != Some(true)
        {
            return;
        }
        let e = &mut self.discussion.emotes;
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
        let Some(DraftPlan { key, .. }) = self.social(draft_input(&target, false, false)) else {
            return;
        };
        self.close_input_session();
        let grid = target.get_mut("grid").is_some_and(|v| v.take() == true);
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
        let plan = if let Some(target) = self.discussion.composer.as_ref() {
            let input = draft_input(target, save, !self.editor.text.trim().is_empty());
            let Some(plan) = self.social::<DraftPlan>(input) else {
                return;
            };
            Some(plan)
        } else {
            None
        };
        let d = &mut self.discussion;
        if let (Some(target), Some(DraftPlan { key, keep })) = (d.composer.take(), plan) {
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
            if keep {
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
        let mut payload = target["payload"].clone();
        let name = s(&target["name"]).to_owned();
        let Some(plan) =
            self.social::<SendPlan>(json!({"type":"send","pending":self.discussion.sending,
            "busy":self.mutation.is_some(),"text":!self.editor.text.trim().is_empty(),
            "root":social_id(&payload["root"]),"parent":social_id(&payload["parent"])}))
        else {
            return;
        };
        if !plan.submit {
            return;
        }
        let msg = self.editor.text.trim();
        payload["message"] = if plan.prefix {
            json!(format!("回复 @{name}：{msg}"))
        } else {
            json!(msg)
        };
        self.discussion.sending = true;
        self.discussion.failed = false;
        self.mutate("comments.post", payload)
    }
    fn apply_posted(&mut self, payload: &Value) {
        let posted = self.discussion.receipt.take().unwrap_or_default();
        let root = &payload["root"];
        let id = &posted["rpid"];
        let page = &self.screen.page.extra["comments"];
        let focus = self.discussion.focused.as_ref();
        let thread = self.discussion.thread.as_ref();
        let matches = |row: &Value| row["rpid"] == *id;
        let preview = |row: &Value| {
            row["rpid"] == *root
                && row["repliesPreview"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(matches))
        };
        let input = json!({"type":"posted","id":social_id(id),"root":social_id(root),
            "standalone":self.screen.route.name=="comments","main":page["items"].is_array(),
            "exists":matches(&page["pinned"])||rows(page).iter().any(matches),
            "preview":preview(&page["pinned"])||rows(page).iter().any(preview),
            "focus":focus.map(|f|f.root_rpid.to_string()).unwrap_or_default(),
            "inFocus":focus.is_some_and(|f|f.replies.iter().any(matches)),
            "thread":thread.map(|t|social_id(&t.target["root"])).unwrap_or_default(),
            "loaded":thread.is_some_and(|t|t.page["items"].is_array()),
            "inThread":thread.is_some_and(|t|rows(&t.page).iter().any(matches))});
        if self.discussion.sending {
            self.close_comment(false);
        }
        let Some(plan) = self.social::<Posted>(input) else {
            return;
        };
        if plan.reload {
            self.load(true);
            return;
        }
        if plan.main {
            prepend(&mut self.screen.edit().extra["comments"], posted.clone());
        }
        if plan.parent {
            update_parent(
                &mut self.screen.edit().extra["comments"],
                root,
                &posted,
                Some(plan.preview_limit),
            );
        }
        if plan.focus
            && let Some(f) = self.discussion.focused.as_mut()
        {
            if let Some(row) = f.root.as_mut() {
                bump(&mut row["replyCount"], true);
                if let Some(items) = row["repliesPreview"].as_array_mut() {
                    items.retain(|v| v["rpid"] != *id);
                    items.insert(0, posted.clone());
                    items.truncate(plan.preview_limit);
                }
            }
            f.replies.insert(0, posted.clone());
        }
        if plan.thread
            && let Some(t) = self.discussion.thread.as_mut()
        {
            prepend(&mut t.page, posted);
        }
        if plan.retry {
            self.request_replies(false)
        }
        if plan.refresh {
            merge(
                &mut self.screen.route.params,
                json!({"commentNext":null,"commentOffset":null}),
            );
            self.refresh_comments();
        }
    }
    pub(super) fn comment_changed(&mut self, method: &str, payload: &Value) {
        if method == "comments.post" {
            self.apply_posted(payload);
            return;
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
        {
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
                        update_parent(page, &t.target["root"], payload, None);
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
                let recent = &self.discussion.emotes.recent;
                let input = json!({"type":"recent","size":recent.len(),"match":recent.iter().position(|i|i["text"]==v["text"])});
                let Some(indices) = self.social::<Vec<usize>>(input) else {
                    return;
                };
                let e = &mut self.discussion.emotes;
                e.used.insert(token.clone(), v.clone());
                let mut items = vec![v];
                items.extend(indices.into_iter().filter_map(|i| e.recent.get(i).cloned()));
                e.recent = items;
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
