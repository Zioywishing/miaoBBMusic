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
    delay_ms: u64,
}
#[derive(Deserialize)]
struct ReadFailure {
    retry: Option<ReplyRequest>,
    error: Option<String>,
}
#[derive(Deserialize)]
struct OpenThread {
    root: String,
    visible: Option<String>,
    request: ReplyRequest,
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
    visible: Option<String>,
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
struct Delivery {
    sending: bool,
    failed: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Changed {
    visible: Option<String>,
    back: bool,
    parent: Option<String>,
    focus_error: Option<String>,
    reload: bool,
    refresh: bool,
    retry: bool,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TsAutoReply {
    pub seq: u64,
    pub root_rpid: u64,
    pub parent_rpid: u64,
    pub name: String,
    pub quote: String,
}

#[derive(Default)]
pub(crate) struct FocusedComment {
    pub projection: crate::model::ProjectionId,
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
    pub projection: crate::model::ProjectionId,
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
#[derive(Default)]
pub(crate) struct Emotes {
    pub packages: Vec<Value>,
    pub pending: bool,
    pub error: bool,
    pub recent: Vec<Value>,
    pub used: HashMap<String, Value>,
    #[cfg(target_os = "android")]
    pub decorated: std::collections::HashSet<String>,
    pub epoch: u64,
}
pub(crate) struct Discussion {
    pub thread: Option<Replies>,
    pub focused: Option<FocusedComment>,
    pub emotes: Emotes,
    pub failed: bool,
    pub sending: bool,
    pub ts_post_status: &'static str,
    pub ts_post_seq: u64,
    pub ts_auto_reply: Option<TsAutoReply>,
    pub ts_auto_reply_seq: u64,
    pub supplement: u64,
    pub receipt: Option<Value>,
    visible: Option<String>,
    owner: Option<crate::bindings::Program>,
    epoch: u64,
    fetch: Option<AbortHandle>,
    focus_epoch: u64,
    focus_fetch: Option<AbortHandle>,
}
fn address(target: &Value) -> Value {
    let p = &target["payload"];
    json!({
        "oid":social_id(&p["oidStr"]),"kind":p["replyType"].as_u64().and_then(|n|u32::try_from(n).ok()).unwrap_or_default(),
        "aid":social_id(&p["aid"]),"video":catalog::token(&p["videoId"]),
        "root":social_id(&p["root"]),"parent":social_id(&p["parent"])})
}
impl Discussion {
    pub fn new(_engine: &mut UiEngine) -> Self {
        Self {
            thread: None,
            focused: None,
            emotes: Emotes::default(),
            failed: false,
            sending: false,
            ts_post_status: "idle",
            ts_post_seq: 0,
            ts_auto_reply: None,
            ts_auto_reply_seq: 0,
            supplement: 0,
            receipt: None,
            visible: None,
            owner: None,
            epoch: 0,
            fetch: None,
            focus_epoch: 0,
            focus_fetch: None,
        }
    }
    pub(crate) fn ts_snapshot_input(
        &self,
    ) -> crate::projections::discussion::DiscussionSnapshotInput<'_> {
        let (
            thread_root_rpid,
            thread_root,
            thread_items,
            thread_total,
            thread_loading,
            thread_has_more,
            thread_error,
            thread_highlight_rpid,
        ) = if let Some(t) = self.thread.as_ref() {
            let root = t.root();
            let root_id = root["rpid"]
                .as_u64()
                .or_else(|| t.target["root"].as_u64())
                .or_else(|| {
                    t.target["root"]
                        .as_str()
                        .and_then(|s| s.trim().parse::<u64>().ok())
                })
                .unwrap_or(0);
            let items = rows(&t.page);
            let total = t.page["total"]
                .as_u64()
                .or_else(|| root["replyCount"].as_u64())
                .unwrap_or(items.len() as u64);
            let highlight = self
                .focused
                .as_ref()
                .filter(|f| f.root_rpid == root_id)
                .map_or(0, |f| f.target_rpid);
            (
                (root_id > 0).then_some(root_id),
                root.is_object().then_some(root),
                items,
                total,
                t.loading,
                t.page["hasMore"] == true,
                t.error.as_deref(),
                highlight,
            )
        } else {
            (None, None, &[][..], 0, false, false, None, 0)
        };
        crate::projections::discussion::DiscussionSnapshotInput {
            target_key: String::new(),
            focused: self.focused.as_ref(),
            thread_root_rpid,
            thread_root,
            thread_items,
            thread_total,
            thread_loading,
            thread_has_more,
            thread_error,
            thread_highlight_rpid,
            emote_packages: &self.emotes.packages,
            recent_emotes: &self.emotes.recent,
            emotes_loading: self.emotes.pending,
            emotes_error: self.emotes.error,
            post_status: self.ts_post_status,
            post_seq: self.ts_post_seq,
            auto_reply: self.ts_auto_reply.as_ref(),
        }
    }

    pub fn teardown(&mut self, _engine: &mut UiEngine) -> Result<()> {
        self.release_account();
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
        if let Some(owner) = self.owner.take()
            && let Err(error) = owner.composer::<()>(&json!({"type":"leave"}))
        {
            eprintln!("discussion teardown: {error}");
        }
        self.close_thread();
        self.clear_focus();
        self.visible = None;
        self.receipt = None;
        self.sending = false;
        self.failed = false;
        self.ts_post_status = "idle";
        self.ts_auto_reply = None;
        self.emotes.used.clear();
    }
    pub fn release_account(&mut self) {
        self.owner = None;
        self.leave();
        self.emotes = Emotes {
            epoch: self.emotes.epoch + 1,
            ..Default::default()
        };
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
    fn composer_plan<T: serde::de::DeserializeOwned>(&mut self, input: Value) -> Option<T> {
        let owner = self.scene.script.program();
        self.discussion.owner = Some(owner.clone());
        match owner.composer(&input) {
            Ok(plan) => Some(plan),
            Err(_) => {
                self.notify("讨论操作失败，请重试");
                None
            }
        }
    }

    fn start_reply_read(&mut self, focus: bool, append: bool, plan: ReplyRequest) {
        let d = &mut self.discussion;
        let (mut req, epoch, fetch) = if focus {
            let Some(f) = &mut d.focused else { return };
            let mut req = f.target.clone();
            req["root"] = json!(f.root_rpid);
            f.loading = true;
            f.error = None;
            (req, &mut d.focus_epoch, &mut d.focus_fetch)
        } else {
            let Some(t) = &mut d.thread else { return };
            t.loading = true;
            t.error = None;
            (t.target.clone(), &mut d.epoch, &mut d.fetch)
        };
        if let Some(task) = fetch.take() {
            task.abort();
        }
        req["page"] = json!(plan.page);
        req["pageSize"] = json!(plan.page_size);
        *epoch = epoch.wrapping_add(1);
        let (host, tx, id) = (self.host.clone(), self.tx.clone(), *epoch);
        *fetch = Some(
            self.runtime
                .spawn(async move {
                    if plan.delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(plan.delay_ms)).await;
                    }
                    let result = catalog::video_replies(&host, req, plan.read).await;
                    tx.send(if focus {
                        Event::FocusComment(id, result)
                    } else {
                        Event::Replies(id, append, result)
                    });
                })
                .abort_handle(),
        );
        self.invalidate();
    }

    fn reply_read_failed(&mut self, focus: bool, append: bool, error: String) {
        // Project only known protocol and transport markers, never raw errors or URLs.
        let lower = error.to_lowercase();
        let markers: Vec<_> = [
            "12006",
            "-404",
            "12022",
            "没有该评论",
            "不存在",
            "已删除",
            "429",
            "403",
            "412",
            "-352",
            "风控",
            "频繁",
            "登录",
            "拒绝",
            "关闭评论",
            "游标",
            "timeout",
            "timed out",
            "超时",
            "connection reset",
            "connection closed",
            "502 bad gateway",
            "503 service unavailable",
            "504 gateway timeout",
        ]
        .into_iter()
        .filter(|key| lower.contains(*key))
        .collect();
        let plan = self.composer_plan::<ReadFailure>(json!({"type":"readError",
            "lane":if focus {"focus"} else {"thread"}, "markers":markers}));
        if let Some(ReadFailure {
            retry: Some(request),
            ..
        }) = plan
        {
            self.start_reply_read(focus, append, request);
            return;
        }
        let error = plan.and_then(|p| p.error).unwrap_or(error);
        if focus {
            self.discussion.focus_fetch = None;
            if let Some(f) = &mut self.discussion.focused {
                f.loading = false;
                f.error = Some(error);
            }
        } else {
            self.discussion.fetch = None;
            if let Some(t) = &mut self.discussion.thread {
                t.loading = false;
                t.error = Some(error);
            }
        }
        self.invalidate();
    }

    pub(super) fn ensure_focus_comment(&mut self) {
        let route = &self.screen.projection();
        let extra = &self.screen.page.extra;
        let mut input = catalog::discussion_input(route, extra);
        let p = &route.params;
        input["type"] = json!("focus");
        input["dismissed"] = json!(p["watchFocusDismissed"] == true);
        input["auto"] = json!(p["autoReply"] == true);
        input["current"] = json!(self.discussion.focused.as_ref().map(|f| f.key.as_str()));
        let Some(Some(plan)) = self.composer_plan::<Option<FocusPlan>>(input) else {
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
        self.discussion.focused = Some(FocusedComment {
            key: plan.key,
            target,
            root_rpid,
            target_rpid,
            loading: true,
            auto_reply: plan.auto,
            ..Default::default()
        });
        self.start_reply_read(true, false, plan.request);
    }

    pub(super) fn focus_comment_received(&mut self, id: u64, result: crate::model::Result<Value>) {
        if id != self.discussion.focus_epoch {
            return;
        }
        let Some(f) = self.discussion.focused.as_mut().filter(|f| f.loading) else {
            return;
        };
        let data = match result {
            Ok(data) => data,
            Err(error) => return self.reply_read_failed(true, false, error),
        };
        self.discussion.focus_fetch = None;
        f.loading = false;
        let decision=self.scene.script.program().composer::<FocusResult>(&json!({
            "type":"focused","root":f.root_rpid.to_string(),"target":social_id(&json!(f.target_rpid)),
            "replies":reply_ids(&data),"hasRoot":data["root"].is_object(),
            "page":page_number(&data),"more":data["hasMore"]==true,
            "auto":f.auto_reply,"fired":f.auto_reply_fired,
            "signedIn":self.auth["status"]=="authenticated",
            "editing":self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Composer)
        }));
        let Ok(plan) = decision else {
            f.error = Some("定位评论失败，请重试".into());
            self.invalidate();
            return;
        };
        f.error = plan.error;
        if f.error.is_some() {
            self.invalidate();
            return;
        }
        f.root = data["root"].is_object().then(|| data["root"].clone());
        f.replies = rows(&data).to_vec();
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
            self.discussion.visible = plan.visible;
            self.discussion.thread = Some(Replies {
                target,
                original,
                page: data,
                ..Default::default()
            });
        }
        if let Some(target) = composer {
            self.discussion.ts_auto_reply_seq =
                self.discussion.ts_auto_reply_seq.wrapping_add(1).max(1);
            let root_rpid = target["payload"]["root"].as_u64().unwrap_or(0);
            let parent_rpid = target["payload"]["parent"].as_u64().unwrap_or(root_rpid);
            self.discussion.ts_auto_reply = Some(TsAutoReply {
                seq: self.discussion.ts_auto_reply_seq,
                root_rpid,
                parent_rpid,
                name: s(&target["name"]).to_owned(),
                quote: s(&target["quote"]).to_owned(),
            });
        }
        self.invalidate();
    }

    fn request_replies(&mut self, append: bool) {
        if let Some(Some(request)) =
            self.composer_plan::<Option<ReplyRequest>>(json!({"type":"replies","append":append}))
        {
            self.start_reply_read(false, append, request);
        }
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
        let mut data = match result {
            Ok(data) => data,
            Err(error) => return self.reply_read_failed(false, append, error),
        };
        self.discussion.fetch = None;
        t.loading = false;
        let input = json!({"type":"replyPage","append":append,"more":data["hasMore"]==true,
            "page":page_number(&data),"incoming":reply_ids(&data)});
        let Ok(plan) = self.scene.script.program().composer::<ReplyPage>(&input) else {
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
        self.invalidate()
    }
    pub(super) fn thread_back(&mut self) {
        let Some(visible) = self.composer_plan::<Option<String>>(json!({"type":"back"})) else {
            return;
        };
        self.discussion.visible = visible;
        self.discussion.close_thread();
        self.focus = None;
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
        if self.scene.script.ts_overlay_kind() == Some(crate::script::TsOverlayKind::Composer)
            || matches!(
                self.screen.route.name,
                "comments" | "dynamic" | "article" | "detail" | "player"
            )
        {
            self.invalidate()
        }
    }
    fn project_delivery(&mut self, state: Delivery) {
        self.discussion.failed = state.failed;
        self.discussion.sending = state.sending;
    }
    pub(super) fn send_failed(&mut self) {
        self.discussion.sending = false;
        self.discussion.ts_post_status = "failed";
        if let Some(state) = self.composer_plan::<Delivery>(json!({"type":"sendFailed"})) {
            self.project_delivery(state);
        }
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
        let input = json!({"type":"posted","sending":self.discussion.sending,"id":social_id(id),"root":social_id(root),
            "standalone":self.screen.route.name=="comments","main":page["items"].is_array(),
            "exists":matches(&page["pinned"])||rows(page).iter().any(matches),
            "preview":preview(&page["pinned"])||rows(page).iter().any(preview),
            "focus":focus.map(|f|f.root_rpid.to_string()).unwrap_or_default(),
            "inFocus":focus.is_some_and(|f|f.replies.iter().any(matches)),
            "thread":thread.map(|t|social_id(&t.target["root"])).unwrap_or_default(),
            "loaded":thread.is_some_and(|t|t.page["items"].is_array()),
            "inThread":thread.is_some_and(|t|rows(&t.page).iter().any(matches))});
        let Some(plan) = self.composer_plan::<Posted>(input) else {
            self.discussion.sending = false;
            self.discussion.ts_post_status = "sent";
            self.discussion.ts_post_seq = self.discussion.ts_post_seq.saturating_add(1);
            return;
        };
        self.discussion.sending = false;
        self.discussion.ts_post_status = "sent";
        self.discussion.ts_post_seq = self.discussion.ts_post_seq.saturating_add(1);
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
            self.page_intent(router::PageIntent::ClearCursor);
            self.refresh_comments();
        }
    }
    pub(super) fn comment_changed(&mut self, method: &str, payload: &Value) {
        if method == "comments.post" {
            self.apply_posted(payload);
            return;
        }
        let remove = method == "comments.delete";
        let id = social_id(&payload["rpid"]);
        let main = update_list(&mut self.screen.edit().extra["comments"], payload, remove);
        let mut focus = String::new();
        let mut focus_child = false;
        if let Some(f) = &mut self.discussion.focused {
            if let Some(row) = &mut f.root {
                focus = social_id(&row["rpid"]);
                update_row(row, payload, remove);
            }
            for row in &mut f.replies {
                focus_child |= update_row(row, payload, remove);
            }
            if remove && focus_child {
                f.replies.retain(Value::is_object);
            }
        }
        let mut thread_child = false;
        if let Some(t) = &mut self.discussion.thread {
            update_row(&mut t.original, payload, remove);
            thread_child = update_list(&mut t.page, payload, remove);
        }
        let Some(plan) = self.composer_plan::<Changed>(json!({
            "type":"changed","id":id,"remove":remove,"focus":focus,
            "main":main,"focusChild":focus_child,"threadChild":thread_child,
            "standalone":self.screen.route.name=="comments"
        })) else {
            return;
        };
        let d = &mut self.discussion;
        d.visible = plan.visible;
        if let Some(error) = plan.focus_error
            && let Some(f) = &mut d.focused
        {
            f.root = None;
            f.error = Some(error);
        }
        if let Some(parent) = plan.parent {
            if focus_child
                && focus == parent
                && let Some(row) = d.focused.as_mut().and_then(|f| f.root.as_mut())
            {
                bump(&mut row["replyCount"], false);
            }
            if thread_child
                && let Some(t) = &d.thread
                && social_id(&t.target["root"]) == parent
            {
                update_parent(
                    &mut self.screen.edit().extra["comments"],
                    &t.target["root"],
                    payload,
                    None,
                );
            }
        }
        if plan.back {
            self.thread_back();
            return;
        }
        if plan.reload {
            self.load(true);
            return;
        }
        if plan.retry {
            self.request_replies(false);
        }
        if plan.refresh {
            self.page_intent(router::PageIntent::ClearCursor);
            self.refresh_comments();
        }
    }
    pub(super) fn watch_action(&mut self, _engine: &mut UiEngine, key: &str, v: Value) {
        match key {
            "watch.tab" => {
                let name = s(&v["tab"]);
                self.page_intent(router::PageIntent::WatchTab { tab: name });
                self.focus = None;
            }
            "watch.threadBack" => self.thread_back(),
            "watch.replies" => self.request_replies(v == true),
            "watch.retryEmotes" => self.load_emotes(),
            "watch.retryFocus" => {
                self.discussion.clear_focus();
                self.ensure_focus_comment();
            }
            "watch.dismissFocus" => {
                self.discussion.clear_focus();
                self.page_intent(router::PageIntent::DismissFocus);
            }
            _ => return,
        }
        self.invalidate()
    }

    pub(super) fn ts_open_thread(&mut self, root_rpid: u64, highlight_rpid: Option<u64>) {
        let Some(root_item) = crate::projections::discussion::find_comment_by_rpid(
            &self.screen.page,
            self.discussion.focused.as_ref(),
            self.discussion.thread.as_ref().map(Replies::root),
            self.discussion
                .thread
                .as_ref()
                .map_or(&[][..], |t| rows(&t.page)),
            root_rpid,
        )
        .cloned() else {
            return;
        };
        let mut target = if self.screen.page.extra["comments"]["oidStr"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
        {
            json!({
                "oidStr": self.screen.page.extra["comments"]["oidStr"],
                "replyType": self.screen.page.extra["comments"]["replyType"].as_u64().unwrap_or(1).max(1),
            })
        } else if self.screen.page.extra["article"].is_object() {
            let article = &self.screen.page.extra["article"];
            let oid = article["commentIdStr"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| article["id"].as_str())
                .unwrap_or_default();
            json!({
                "oidStr": oid,
                "replyType": article["commentType"].as_u64().unwrap_or(17).max(1),
            })
        } else {
            let p = &self.screen.route.params;
            let oid = p["oidStr"]
                .as_str()
                .or_else(|| p["commentIdStr"].as_str())
                .or_else(|| p["dynamicId"].as_str())
                .unwrap_or_default();
            json!({
                "oidStr": oid,
                "replyType": p["replyType"].as_u64().or_else(|| p["commentType"].as_u64()).unwrap_or(17).max(1),
            })
        };
        target["root"] = json!(root_rpid);
        if let Some(hl) = highlight_rpid
            && let Some(f) = self.discussion.focused.as_mut()
            && f.root_rpid == root_rpid
        {
            f.target_rpid = hl;
        }
        let v = json!({
            "payload": target,
            "original": root_item,
        });
        let Some(OpenThread {
            root,
            visible,
            request,
        }) = self.composer_plan(json!({ "type": "thread", "address": address(&v) }))
        else {
            return;
        };
        if root != root_rpid.to_string() {
            self.thread_back();
            return;
        }
        self.discussion.visible = visible;
        self.discussion.thread = Some(Replies {
            target,
            original: root_item,
            ..Default::default()
        });
        self.focus = None;
        self.start_reply_read(false, false, request);
    }

    pub(super) fn ts_request_replies(&mut self, append: bool) {
        self.request_replies(append);
    }

    pub(super) fn ts_load_emotes(&mut self) {
        self.load_emotes();
    }

    pub(super) fn ts_set_comment_sort(&mut self, order: &'static str) {
        let current = s(&self.screen.route.params["commentSort"]);
        let effective = if current.is_empty() { "hot" } else { current };
        if effective == order {
            return;
        }
        self.patch_route(json!({ "commentSort": order }));
        self.page_intent(router::PageIntent::ClearCursor);
        self.refresh_comments();
        self.invalidate();
    }

    pub(super) fn ts_post_comment(
        &mut self,
        mut target: Value,
        message: String,
        root_rpid: Option<u64>,
        parent_rpid: Option<u64>,
    ) {
        if self.discussion.sending || self.mutation.is_some() {
            return;
        }
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(root) = root_rpid.filter(|&v| v > 0) {
            target["root"] = json!(root);
        }
        if let Some(parent) = parent_rpid.filter(|&v| v > 0) {
            target["parent"] = json!(parent);
        }
        // TS `CommentComposer` already formats reply prefixes; do not prepend
        // Chinese reply prefixes in Rust.
        target["message"] = json!(trimmed);
        self.discussion.sending = true;
        self.discussion.failed = false;
        self.discussion.ts_post_status = "sending";
        self.mutate("comments.post", target);
    }

    pub(super) fn ts_record_recent_emote(&mut self, text: &str) {
        let token = text.trim();
        if token.is_empty() {
            return;
        }
        let matched = self
            .discussion
            .emotes
            .packages
            .iter()
            .flat_map(|pkg| pkg["emotes"].as_array().into_iter().flatten())
            .chain(self.discussion.emotes.recent.iter())
            .find(|item| s(&item["text"]) == token)
            .cloned();
        let Some(v) = matched else {
            return;
        };
        let recent = &self.discussion.emotes.recent;
        let input = json!({
            "type": "recent",
            "size": recent.len(),
            "match": recent.iter().position(|i| s(&i["text"]) == token),
        });
        let Some(indices) = self.social::<Vec<usize>>(input) else {
            return;
        };
        let e = &mut self.discussion.emotes;
        e.used.insert(token.to_owned(), v.clone());
        let mut items = vec![v];
        items.extend(indices.into_iter().filter_map(|i| e.recent.get(i).cloned()));
        e.recent = items;
        self.invalidate();
    }
}
