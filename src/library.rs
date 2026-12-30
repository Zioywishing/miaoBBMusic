//! Native library screens. The host remains the source of truth for both
//! local records and Bilibili data. Route params contain the current view,
//! never session credentials or signed upstream media URLs.
use crate::model::*;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bindings::Program;
mod controller;
use controller::{BATCH, decide, project};
pub(crate) use controller::{Controller, Decision};
mod account;
mod activity;
mod favorites;
mod picker;
mod preferences;
mod selection;
pub(crate) use activity::download_row;
pub(crate) use favorites::cloud_edit_buttons;
pub(crate) use picker::Picker;
#[cfg(test)]
mod tests;

pub(crate) async fn load(host: &Host, route: &Route, ctl: &Controller) -> Result<Page> {
    let params = &route.params;
    match route.name {
        "settings" => return preferences::load(host, params, ctl).await,
        "plugins" | "plugin" => return Ok(page("插件管理")),
        "login" => return account::load(host, ctl).await,
        _ => {}
    }
    let mut event =
        json!({"op":"request","name":route.name,"p":controller::params(params),"status":null});
    let mut plan: Value = ctl.decide(event.clone()).await?;
    let mut core = Value::Null;
    if plan["kind"] == "snapshot" {
        core = snapshot(host).await?;
        event["status"] = json!(s(&core["auth"]["status"]));
        plan = ctl.decide(event).await?;
    }
    let access = plan["access"].clone();
    let mut result = match s(&plan["kind"]) {
        "gate" => {
            let mut p = match route.name {
                "favorites" => favorites::header(params),
                "history" => activity::history_header(true),
                "later" => page("稍后再看"),
                _ => page("消息"),
            };
            p.extra = json!({"auth":core["auth"],"authRequired":true});
            p.blocks.push(Block::Empty("登录 B 站后即可查看。".into()));
            p.blocks.push(Block::Buttons(vec![
                Button::new("扫码登录", go("login", Value::Null)).active(true),
            ]));
            Ok(p)
        }
        "messages" => activity::messages(host, params, core).await,
        "local" | "folders" | "timeline" | "followed" => {
            favorites::load(host, params, ctl, plan, core).await
        }
        "me" | "history" | "cursor" | "search" | "later" | "downloads" => {
            activity::load(host, params, ctl, plan).await
        }
        _ => Err("找不到这个页面".into()),
    }?;
    if result.extra.is_object() {
        result.extra["_access"] = access;
    }
    Ok(result)
}

pub(crate) fn local_view(
    vm: &Program,
    from: &Route,
    to: &Route,
    current: &Page,
) -> Result<Option<(Page, bool)>> {
    let data = &current.extra;
    let guard: Value = decide(
        vm,
        json!({"op":"local","name":to.name,"from":controller::params(&from.params),
        "to":controller::params(&to.params),"items":data["items"].is_array(),"days":!list(&data["days"]).is_empty(),"tree":data["favorites"].is_object()}),
    )?;
    if guard["apply"] != true {
        return Ok(None);
    }
    let plan = &guard;
    let page = match s(&plan["kind"]) {
        "local" | "timeline" => favorites::present(vm, &to.params, plan, data.clone())?,
        "history" | "later" | "downloads" => {
            let mut columns = data.clone();
            // Compact snapshots may retain titles only in the original rows.
            // Join them before filtering so subsequent switches also have them.
            if let Some(items) = columns["items"].as_array_mut() {
                let titles = current.blocks.iter().filter_map(|b| match b {
                    Block::Row { title, .. } => Some(title),
                    _ => None,
                });
                for (item, title) in items
                    .iter_mut()
                    .filter(|item| item["_library"]["visible"] != false)
                    .zip(titles)
                {
                    if item["title"].is_null() {
                        item["title"] = json!(title);
                    }
                }
            }
            activity::present(vm, &to.params, plan, columns)?
        }
        _ => return Ok(None),
    };
    Ok(Some((page, guard["reset"] == true)))
}

pub(crate) async fn run(
    host: &Host,
    method: &str,
    payload: Value,
    ctl: &Controller,
) -> Result<String> {
    match method {
        "history.articleNotice" => return Ok("专栏暂不支持在应用内直接播放，可在网页端阅读".into()),
        "favorite.applySelection" => return selection::apply_selection(host, payload, ctl).await,
        "cloudFavorites.importLocal" => return selection::import_local(host, payload, ctl).await,
        "blocklist.addUp" if number(&payload["mid"]) == 0 => {
            return Err("请输入有效的 UP 主 UID".into());
        }
        "blocklist.addKeyword" if payload["isRegex"] == true => {
            regex::Regex::new(s(&payload["pattern"])).map_err(|_| "请输入有效的正则表达式")?;
        }
        "auth.startQrLogin" | "auth.pollQrLogin" | "auth.logout" => {
            return account::change(host, method, &payload, ctl).await;
        }
        "library.importJson" | "library.exportJson" | "library.exportM3u8" => {
            return preferences::backup(host, method, payload).await;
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
        "settings.update" => "设置已保存",
        "queue.clearSaved" => "已清空保存的队列",
        _ => "已更新",
    };
    Ok(message.into())
}

pub(crate) fn access(vm: &Program, route: &Route, status: &str) -> Result<Value> {
    let p = project(
        &route.params,
        &["tab", "readOnly", "subscribed", "folderId"],
    );
    decide(
        vm,
        json!({"op":"access","name":route.name,"p":p,"status":status}),
    )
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

fn next_page(
    vm: &Program,
    page: &mut Page,
    name: &'static str,
    params: &Value,
    data: &Value,
    kind: &str,
) -> Result<()> {
    let keys = ["max", "viewAt", "cursorBusiness"];
    let changed = keys.iter().any(|&k| params[k] != data[k]);
    let next: Option<String> = decide(
        vm,
        json!({"op":"next","p":project(params,&["page"]),"more":data["hasMore"]==true,"changed":changed,"kind":kind}),
    )?;
    if let Some(value) = next {
        let mut route = params.clone();
        if value == "cursor" {
            for key in keys {
                route[key] = data[key].clone();
            }
            more_page(page, "更早的记录", name, route);
        } else {
            route["page"] = json!(value.parse::<u64>().map_err(|_| "无效页码")?);
            more_page(page, "下一页", name, route);
        }
    }
    Ok(())
}

fn more_page(page: &mut Page, label: &str, name: &'static str, params: Value) {
    let route = Route::new(name, params);
    page.next = Some(route.clone());
    page.blocks
        .push(Block::Buttons(vec![Button::new(label, Action::Go(route))]));
}
