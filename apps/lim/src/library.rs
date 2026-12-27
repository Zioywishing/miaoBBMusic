//! Native library screens. The host remains the source of truth for both
//! local records and Bilibili data. Route params contain the current view,
//! never session credentials or signed upstream media URLs.
use crate::model::*;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

mod account;
mod activity;
mod favorites;
mod plugins;
mod preferences;
#[cfg(test)]
mod tests;

pub async fn load(host: &Host, route: &Route) -> Result<Page> {
    let params = &route.params;
    match route.name {
        "favorites" => favorites::load(host, params).await,
        "me" => activity::recent(host).await,
        "history" => activity::history(host, params).await,
        "later" => activity::later(host, params).await,
        "messages" => activity::messages(host, params).await,
        "downloads" => activity::downloads(host, params).await,
        "settings" => preferences::load(host, params).await,
        "plugins" | "plugin" => plugins::load(host, route).await,
        "login" => account::load(host).await,
        _ => Err("找不到这个页面".into()),
    }
}

pub async fn run(host: &Host, method: &str, payload: Value) -> Result<String> {
    match method {
        "history.articleNotice" => return Ok("专栏暂不支持在应用内直接播放，可在网页端阅读".into()),
        "favorite.applySelection" => return favorites::apply_selection(host, payload).await,
        "cloudFavorites.importLocal" => return favorites::import_local(host, payload).await,
        "blocklist.addUp" if number(&payload["mid"]) == 0 => {
            return Err("请输入有效的 UP 主 UID".into());
        }
        "blocklist.addKeyword" if payload["isRegex"] == true => {
            regex::Regex::new(s(&payload["pattern"])).map_err(|_| "请输入有效的正则表达式")?;
        }
        "auth.startQrLogin" | "auth.pollQrLogin" | "auth.logout" => {
            return account::change(host, method).await;
        }
        "library.importJson" | "library.exportJson" | "library.exportM3u8" => {
            return preferences::backup(host, method, payload).await;
        }
        "plugins.addRepository" | "plugins.subscribe" => {
            return plugins::repository(host, method, payload).await;
        }
        _ => {}
    }
    let result = call(host, method, payload).await?;
    let message = match method {
        "cache.clear" | "downloads.clearAll" => {
            return Ok(format!("已清理 {}", bytes(number(&result["clearedBytes"]))));
        }
        "favorite.createFolder" | "cloudFavorites.create" => "已创建收藏夹",
        "favorite.addVideo" => "已加入收藏夹",
        "favorite.removeVideo" => "已移出收藏夹",
        "favorite.renameNode" | "cloudFavorites.edit" => "已更新收藏夹",
        "favorite.deleteNode" | "cloudFavorites.delete" => "已删除收藏夹",
        "cloudFavorites.subscribe" => "已订阅收藏夹",
        "cloudFavorites.unsubscribe" => "已取消订阅",
        "cloudFavorites.cleanInvalid" => "已清理失效视频",
        "cloudFavorites.moveResources" => "已移动视频",
        "cloudFavorites.copyResources" => "已复制视频",
        "cloudFavorites.deal" => "已更新 B 站收藏",
        "history.remove" | "history.cloudRemove" => "已移除观看记录",
        "history.clear" | "history.cloudClear" => "已清空观看记录",
        "history.cloudShadowSet" if result["paused"] == true => "已暂停云端记录",
        "history.cloudShadowSet" => "已恢复云端记录",
        "watchLater.clearViewed" => "已清理看完的视频",
        "watchLater.clearAll" => "已清空稍后再看",
        "watchLater.add" => "已加入稍后再看",
        "watchLater.remove" => "已从稍后再看移除",
        "blocklist.addUp" => "已屏蔽 UP 主",
        "blocklist.removeUp" => "已取消屏蔽 UP 主",
        "blocklist.addKeyword" => "已保存屏蔽词",
        "blocklist.removeKeyword" => "已移除屏蔽词",
        "downloads.pause" if result["paused"] == false => "任务状态已变化",
        "downloads.resume" if result["resumed"] == false => "任务状态已变化",
        "downloads.cancel" | "downloads.remove" if result["removed"] == false => "下载任务已移除",
        "downloads.pause" => "已暂停下载",
        "downloads.resume" => "已继续下载",
        "downloads.cancel" => "已取消下载",
        "downloads.remove" => "已删除下载",
        "downloads.setQuota" => "已设置下载空间上限",
        "pgc.follow" => "已更新追番追剧列表",
        "pgc.followStatusUpdate" => "已更新观看状态",
        "comments.post" => "已发送回复",
        "comments.like" if result["liked"] == true => "已点赞",
        "comments.like" => "已取消点赞",
        "plugins.import" => "已导入插件",
        "plugins.uninstall" => "已卸载插件",
        "plugins.activatePending" => "已启用新版本",
        "plugins.downloadUpdate" => "已下载更新",
        "plugins.setEnabled" => "已更新插件状态",
        "settings.update" => "设置已保存",
        "queue.clearSaved" => "已清空保存的队列",
        _ => "已更新",
    };
    Ok(message.into())
}

fn page(title: impl Into<String>) -> Page {
    Page {
        title: title.into(),
        ..Page::default()
    }
}

fn row(
    title: impl Into<String>,
    meta: impl Into<String>,
    image: &str,
    action: Action,
    buttons: Vec<Button>,
) -> Block {
    Block::Row {
        title: title.into(),
        meta: meta.into(),
        image: image.into(),
        action,
        buttons,
    }
}

fn go(name: &'static str, params: Value) -> Action {
    Action::Go(Route::new(name, params))
}

fn replace(name: &'static str, params: Value) -> Action {
    Action::Replace(Route::new(name, params))
}

fn prompt(label: impl Into<String>, initial: &str, submit: Action) -> Action {
    Action::Input {
        label: label.into(),
        initial: initial.into(),
        submit: Box::new(submit),
    }
}

fn confirm(message: impl Into<String>, method: &'static str, payload: Value) -> Action {
    Action::Confirm(message.into(), Box::new(Action::Run(method, payload)))
}

fn tab(label: &str, name: &'static str, params: Value, active: bool) -> Button {
    Button::new(label, replace(name, params)).active(active)
}

fn strings(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("").trim()
}

fn first<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|key| s(&v[*key]))
        .find(|s| !s.is_empty())
        .unwrap_or("")
}

fn number(v: &Value) -> u64 {
    v.as_u64().or_else(|| s(v).parse().ok()).unwrap_or_default()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn clock(ms: u64) -> String {
    let sec = ms / 1000;
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    }
}

fn bytes(n: u64) -> String {
    const K: u64 = 1024;
    let (scale, unit) = if n >= K.pow(3) {
        (K.pow(3), "GB")
    } else if n >= K.pow(2) {
        (K.pow(2), "MB")
    } else if n >= K {
        (K, "KB")
    } else {
        return format!("{n} B");
    };
    if n.is_multiple_of(scale) {
        format!("{} {unit}", n / scale)
    } else {
        format!("{:.1} {unit}", n as f64 / scale as f64)
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn video_id(v: &Value) -> &str {
    first(v, &["videoId", "id", "bvid"])
}

fn cover(v: &Value) -> &str {
    first(v, &["coverResourceId", "coverUrl", "coverId"])
}

fn detail(id: &str) -> Action {
    if id.is_empty() {
        Action::None
    } else {
        go("detail", json!({ "videoId": id }))
    }
}

async fn snapshot(host: &Host) -> Result<Value> {
    call(host, "app.getCoreSnapshot", json!({})).await
}

fn login_required(page: &mut Page, auth: &Value) -> bool {
    if auth["status"] == "authenticated" {
        return false;
    }
    page.extra = json!({"auth":auth,"authRequired":true});
    page.blocks
        .push(Block::Empty("登录 B 站后即可查看。".into()));
    page.blocks.push(Block::Buttons(vec![
        Button::new("扫码登录", go("login", Value::Null)).active(true),
    ]));
    true
}

fn next_page(page: &mut Page, name: &'static str, params: &Value, more: bool) {
    if more {
        let mut next = params.clone();
        next["page"] = json!(number(&params["page"]).max(1).saturating_add(1));
        more_page(page, "下一页", name, next);
    }
}

fn more_page(page: &mut Page, label: &str, name: &'static str, params: Value) {
    let route = Route::new(name, params);
    page.next = Some(route.clone());
    page.blocks
        .push(Block::Buttons(vec![Button::new(label, Action::Go(route))]));
}
