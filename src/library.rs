//! Native library screens. The host remains the source of truth for both
//! local records and Bilibili data. Route params contain the current view,
//! never session credentials or signed upstream media URLs.
use crate::model::*;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bindings::Program;
mod controller;
use crate::bindings::Controller;
use controller::{BATCH, decide, project};
mod account;
mod activity;
pub(crate) use activity::{ActivityBinding, activity_rows, me_recent_items};
#[cfg(test)]
pub(crate) fn present_activity_for_test(
    vm: &Program,
    params: &Value,
    plan: &Value,
    data: Value,
) -> Result<Page> {
    activity::present(vm, params, plan, data)
}
mod messages;
pub(crate) use messages::MessageBinding;
mod favorites;
mod picker;
mod preferences;
mod selection;
pub(crate) use favorites::{FolderHit, Folders, MenuSlot, ScheduleSlot};
pub(crate) use picker::Picker;
#[cfg(test)]
pub(crate) mod tests;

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
                "history" => page("观看历史"),
                "later" => page("稍后再看"),
                _ => page("消息"),
            };
            p.extra = json!({"auth":core["auth"],"authRequired":true});
            Ok(p)
        }
        "messages" => messages::load(host, params, core, &plan["inbox"], ctl).await,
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
        "history" | "later" | "downloads" => activity::present(vm, &to.params, plan, data.clone())?,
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
        "settings.update" => return Err("设置写入必须由会话提交".into()),
        "history.articleNotice" => {
            return ctl.decide(json!({"op":"completion","method":method})).await;
        }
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
        "downloads.remove" if payload["batch"].is_array() => {
            let entries = list(&payload["batch"]);
            let mut removed = 0usize;
            for entry in entries {
                let id = s(&entry["id"]);
                if id.is_empty() {
                    continue;
                }
                let rpc = if s(&entry["method"]) == "downloads.cancel" {
                    "downloads.cancel"
                } else {
                    "downloads.remove"
                };
                call(host, rpc, json!({"id": id})).await?;
                removed += 1;
            }
            return Ok(if removed > 0 {
                format!("已删除 {removed} 项离线任务")
            } else {
                String::new()
            });
        }
        _ => {}
    }
    let result = call(host, method, payload).await?;
    ctl.decide(json!({"op":"completion","method":method,
         "paused":result["paused"].as_bool(),"resumed":result["resumed"].as_bool(),
         "removed":result["removed"].as_bool(),"liked":result["liked"].as_bool(),
         "cleared":bytes(number(&result["clearedBytes"]))}))
        .await
}

fn page(title: impl Into<String>) -> Page {
    Page {
        title: title.into(),
        ..Page::default()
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

pub(crate) fn bytes(n: u64) -> String {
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

// Only small display/status facts cross into the owner. Never forward a
// resource URL or copy full titles for a batch of cards.
fn resource_facts(item: &Value) -> Value {
    let title = s(&item["title"]);
    json!({
        "invalid":item["invalid"] == true,
        "hasVideo":!video_id(item).is_empty(),
        "hasBvid":!s(&item["bvid"]).is_empty(),
        "shortTitle":(title.len() <= 64).then_some(title)
    })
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
        } else {
            route["page"] = json!(value.parse::<u64>().map_err(|_| "无效页码")?);
        }
        page.next = Some(Route::new(name, route));
    }
    Ok(())
}
