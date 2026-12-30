//! Public catalog screens. All server and storage access goes through the same
//! NativeHost as the other clients. A route holds the complete selection so
//! going back restores pagination, filters and the selected part.
use crate::model::*;
use serde_json::{Value, json};
use std::collections::HashSet;

mod browse;
pub(crate) use browse::{DiscoveryCache, FeedPlan, LoadPlan, feed_input, plan, token};
mod comments;
pub(crate) use comments::{CommentQuery, comment_query, discussion_input, id as social_id};
use serde::{Deserialize, de::DeserializeOwned};

/// Every page has at most one outstanding decision. Dropping an aborted
/// request also closes its response channel before the VM is entered.
pub(crate) trait SocialOwner {
    async fn decide<T: DeserializeOwned + Send>(&self, input: Value) -> Result<T>;
}

#[cfg(test)]
impl SocialOwner for crate::bindings::Program {
    async fn decide<T: DeserializeOwned + Send>(&self, input: Value) -> Result<T> {
        self.social(&input).map_err(|e| e.to_string())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReadPolicy {
    timeout_ms: u64,
    retry_ms: Option<u64>,
}

// Only idempotent page reads qualify. Never resubmit a post, bypass a
// service rejection, or spin on an exhausted cursor.
fn transient_page_error(e: &str) -> bool {
    let e = e.to_lowercase();
    !["429", "403", "412", "-352", "-412", "风控", "频繁", "登录"]
        .iter()
        .any(|k| e.contains(k))
        && [
            "timeout",
            "timed out",
            "超时",
            "connection reset",
            "connection closed",
            "502 bad gateway",
            "503 service unavailable",
            "504 gateway timeout",
        ]
        .iter()
        .any(|k| e.contains(k))
}
async fn read_discussion(
    host: &Host,
    method: &str,
    payload: &Value,
    policy: &ReadPolicy,
) -> Result<Value> {
    if !matches!(method, "comments.list" | "comments.replies") {
        return Err("无效的评论读取操作".into());
    }
    let read = || async {
        tokio::time::timeout(
            std::time::Duration::from_millis(policy.timeout_ms),
            call(host, method, payload.clone()),
        )
        .await
        .map_err(|_| "加载超时，请重试".to_owned())?
    };
    match read().await {
        Err(e) if policy.retry_ms.is_some() && transient_page_error(&e) => {
            tokio::time::sleep(std::time::Duration::from_millis(
                policy.retry_ms.unwrap_or_default(),
            ))
            .await;
            read().await
        }
        result => result,
    }
}
pub(crate) async fn video_replies(
    host: &Host,
    payload: Value,
    policy: ReadPolicy,
) -> Result<Value> {
    let (data, blocked) = tokio::join!(
        read_discussion(host, "comments.replies", &payload, &policy),
        Blocklist::read(host)
    );
    let mut page = data?;
    blocked?.filter_comments(&mut page);
    Ok(page)
}
mod groups;
mod social;
pub(crate) use social::{apply_dynamic_supplement, dynamic_supplement, following_portal};
#[cfg(test)]
mod tests;
mod video;
#[cfg(test)]
use browse::search_jump;
pub(crate) use video::{
    DetailEvent, apply_detail_supplement, build_cloud_resume_payload, detail_panel,
    detail_supplement, fetch_detail,
};

pub(crate) async fn load(
    host: &Host,
    route: &Route,
    plan: Result<LoadPlan>,
    owner: &impl SocialOwner,
) -> Result<Page> {
    let plan = plan?;
    match route.name {
        "home" | "ranking" | "search" | "following" | "space" | "collection" | "groups"
        | "dynamic" | "comments" | "live" => browse::load(host, route, plan, owner).await,
        "image" => Ok(Page::default()),
        _ => Err(format!("无法打开页面 {}", route.name)),
    }
}

/// Only mutations explicitly produced by these pages are accepted here.
pub async fn run(host: &Host, method: &str, payload: Value) -> Result<String> {
    let message = match method {
        "video.interact" => match s(&payload["action"]) {
            "like" => "已点赞",
            "unlike" => "已取消点赞",
            "coin" => "已投币",
            "triple" => "已一键三连",
            "follow" => "已关注",
            "unfollow" => "已取消关注",
            _ => return Err("未知的视频操作".into()),
        },
        "dynamic.like" => {
            if yes(&payload["like"]) {
                "已点赞"
            } else {
                "已取消点赞"
            }
        }
        "comments.like" => {
            if yes(&payload["liked"]) {
                "已点赞"
            } else {
                "已取消点赞"
            }
        }
        "comments.post" => {
            if s(&payload["message"]).is_empty() {
                return Err("请输入评论内容".into());
            }
            "评论已发送"
        }
        "comments.delete" => "评论已删除",
        "watchLater.add" => "已加入稍后再看",
        "watchLater.remove" => "已移出稍后再看",
        "downloads.start" => "已加入下载列表",
        "pgc.follow" => {
            if yes(&payload["follow"]) {
                "已追看"
            } else {
                "已取消追看"
            }
        }
        "pgc.updateFollowStatus" | "pgc.followStatusUpdate" => "已更新追看状态",
        "relation.setUserTags" => "已更新关注分组",
        "relation.createTag" => "已创建分组",
        "relation.renameTag" => "已重命名分组",
        "relation.deleteTag" => "已删除分组",
        "search.history.remove" => "已移除搜索记录",
        "search.history.clear" => "已清空搜索记录",
        "blocklist.addUp" => "已屏蔽此 UP 主",
        "blocklist.removeUp" => "已取消屏蔽",
        _ => return Err("不支持的操作".into()),
    };
    let result = call(host, method, payload).await?;
    Ok(s(&result["message"]).if_empty(message).to_owned())
}

fn page(title: impl Into<String>) -> Page {
    Page {
        title: title.into(),
        ..Page::default()
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default().trim()
}

fn num(v: &Value) -> u64 {
    v.as_u64().or_else(|| s(v).parse().ok()).unwrap_or_default()
}

fn yes(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

trait Fallback {
    fn if_empty<'a>(&'a self, default: &'a str) -> &'a str;
}
impl Fallback for str {
    fn if_empty<'a>(&'a self, default: &'a str) -> &'a str {
        if self.is_empty() { default } else { self }
    }
}

fn count(value: &Value) -> String {
    let n = num(value);
    let (base, unit) = match n {
        100_000_000.. => (100_000_000, "亿"),
        10_000.. => (10_000, "万"),
        _ => return n.to_string(),
    };
    let text = format!("{:.1}", n as f64 / base as f64);
    format!("{}{unit}", text.trim_end_matches(".0"))
}

fn clock(ms: u64) -> String {
    let secs = ms / 1000;
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ")
}

fn go(name: &'static str, params: Value) -> Action {
    Action::Go(Route::new(name, params))
}

fn confirm(message: impl Into<String>, action: Action) -> Action {
    Action::Confirm(message.into(), Box::new(action))
}

fn input(label: &str, initial: &str, action: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: initial.into(),
        submit: Box::new(action),
    }
}

fn merge(base: &Value, changes: Value) -> Value {
    let mut map = base.as_object().cloned().unwrap_or_default();
    if let Value::Object(updates) = changes {
        for (key, value) in updates {
            if value.is_null() {
                map.remove(&key);
            } else {
                map.insert(key, value);
            }
        }
    }
    Value::Object(map)
}

fn replace(route: &Route, changes: Value) -> Action {
    Action::Replace(Route::new(route.name, merge(&route.params, changes)))
}

/// Reset all page cursors when the user changes a filter. A comment offset
/// is opaque and can contain data which is only meaningful for one sort.
fn filter(route: &Route, changes: Value) -> Action {
    let mut reset = json!({"page":null,"offset":null,"next":null,"cursor":null,"freshIdx":null});
    if changes["board"].is_string() && changes["board"] != route.params["board"] {
        reset["weeklyNumber"] = Value::Null;
        reset["weeklyName"] = Value::Null;
    }
    let params = merge(&route.params, reset);
    Action::Replace(Route::new(route.name, merge(&params, changes)))
}

fn tabs(route: &Route, key: &str, options: &[(&str, &str)]) -> Block {
    let numeric = route.params[key].as_i64().map(|n| n.to_string());
    let selected = numeric
        .as_deref()
        .unwrap_or_else(|| s(&route.params[key]).if_empty(options[0].0));
    Block::Buttons(
        options
            .iter()
            .map(|&(id, label)| {
                Button::new(label, filter(route, json!({(key):id}))).active(id == selected)
            })
            .collect(),
    )
}

fn pager(page: &mut Page, route: &Route, data: &Value) {
    let n = num(&route.params["page"]).max(1);
    let mut buttons = Vec::new();
    if n > 1 {
        buttons.push(Button::new(
            "上一页",
            replace(route, json!({"page":n-1,"cursor":null})),
        ));
    }
    if yes(&data["hasMore"]) || !s(&data["nextCursor"]).is_empty() {
        let mut next = json!({"page": n.saturating_add(1)});
        if !s(&data["nextCursor"]).is_empty() {
            next["cursor"] = data["nextCursor"].clone();
        }
        let target = Route::new(route.name, merge(&route.params, next));
        page.next = Some(target.clone());
        buttons.push(Button::new("下一页", Action::Replace(target)));
    }
    if !buttons.is_empty() {
        if n > 1 {
            buttons.insert(
                0,
                Button::new(format!("第 {n} 页"), Action::None).active(true),
            );
        }
        page.blocks.push(Block::Buttons(buttons));
    }
}

fn unavailable(page: &mut Page, what: &str, error: String) {
    page.blocks.push(Block::Row {
        title: format!("{what}加载失败"),
        meta: error,
        image: String::new(),
        action: Action::Refresh,
        buttons: vec![Button::new("重试", Action::Refresh)],
    });
}

fn space_action(mid: &Value) -> Action {
    if num(mid) > 0 {
        go("space", json!({"mid":num(mid)}))
    } else {
        Action::None
    }
}

fn follow_button(mid: &Value, following: bool) -> Button {
    let action = if following { "unfollow" } else { "follow" };
    let run = Action::Run("video.interact", json!({"targetMid":mid,"action":action}));
    if following {
        Button::new("已关注", confirm("确定取消关注这位 UP 主？", run)).active(true)
    } else {
        Button::new("关注", run)
    }
}

fn clip_card(item: &Value) -> Card {
    let id = s(&item["bvid"])
        .if_empty(s(&item["id"]))
        .if_empty(s(&item["videoId"]));
    let mut target = json!({"videoId":id,"authorId":item["authorId"],"tile":item});
    if !s(&item["partId"]).is_empty() {
        target["partId"] = item["partId"].clone();
    }
    let duration = num(&item["durationMs"]);
    let views = if item["playCount"].is_number() {
        format!("{} 播放", count(&item["playCount"]))
    } else {
        String::new()
    };
    Card {
        title: s(&item["title"]).if_empty(id).to_owned(),
        meta: join(&[s(&item["creator"]), &views, s(&item["editorialNote"])]),
        cover: s(&item["coverResourceId"])
            .if_empty(s(&item["coverUrl"]))
            .to_owned(),
        badge: if duration > 0 {
            clock(duration)
        } else {
            String::new()
        },
        action: if id.is_empty() {
            Action::None
        } else {
            go("detail", target)
        },
    }
}

fn grid(page: &mut Page, cards: Vec<Card>, empty: &str) {
    page.blocks.push(if cards.is_empty() {
        Block::Empty(empty.to_owned())
    } else {
        Block::Grid(cards)
    });
}

// Compile each keyword once per page. Do not let a bad legacy regex hide
// otherwise valid rules or make an entire feed fail to open.
#[derive(Default)]
struct Blocklist {
    creators: HashSet<u64>,
    keywords: Vec<regex::Regex>,
}

impl Blocklist {
    async fn read(host: &Host) -> Result<Self> {
        let data = call(host, "blocklist.get", json!({})).await?;
        let creators = items(&data["ups"])
            .iter()
            .map(|u| num(&u["mid"]))
            .filter(|id| *id != 0)
            .collect();
        let keywords = items(&data["keywords"])
            .iter()
            .filter_map(|rule| {
                let raw = s(&rule["pattern"]);
                if raw.is_empty() {
                    return None;
                }
                let pattern = if yes(&rule["isRegex"]) {
                    raw.to_owned()
                } else {
                    regex::escape(raw)
                };
                regex::RegexBuilder::new(&pattern)
                    .case_insensitive(true)
                    .size_limit(1024 * 1024)
                    .build()
                    .ok()
            })
            .collect();
        Ok(Self { creators, keywords })
    }

    fn hides(&self, mid: &Value, text: &str) -> bool {
        self.creators.contains(&num(mid))
            || (!text.is_empty() && self.keywords.iter().any(|re| re.is_match(text)))
    }

    fn clips(&self, page: &mut Page, data: &Value) {
        let cards = items(&data["items"])
            .iter()
            .filter(|item| !self.hides(&item["authorId"], s(&item["title"])))
            .map(clip_card)
            .collect();
        grid(page, cards, "暂无可显示的视频");
    }

    fn filter_comments(&self, data: &mut Value) {
        let visible = |item: &Value| !self.hides(&item["memberMid"], s(&item["message"]));
        for key in ["root", "pinned"] {
            if data[key].is_object() && !visible(&data[key]) {
                data[key] = Value::Null;
            } else if let Some(replies) = data
                .get_mut(key)
                .and_then(|c| c.get_mut("repliesPreview"))
                .and_then(Value::as_array_mut)
            {
                replies.retain(visible);
            }
        }
        if let Some(comments) = data["items"].as_array_mut() {
            comments.retain(visible);
            for comment in comments {
                if let Some(replies) = comment["repliesPreview"].as_array_mut() {
                    replies.retain(visible);
                }
            }
        }
    }
}
