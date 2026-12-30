use super::*;

fn age_seconds(value: &Value) -> u64 {
    let stamp = number(value);
    let sec = if stamp >= 1_000_000_000_000 {
        stamp / 1000
    } else {
        stamp
    };
    (now_ms() / 1000).saturating_sub(sec)
}

fn ago(value: &Value) -> String {
    if number(value) == 0 {
        return String::new();
    }
    match age_seconds(value) {
        0..60 => "刚刚".into(),
        n @ 60..3600 => format!("{} 分钟前", n / 60),
        n @ 3600..86400 => format!("{} 小时前", n / 3600),
        n => format!("{} 天前", n / 86400),
    }
}

pub(super) async fn load(
    host: &Host,
    params: &Value,
    ctl: &Controller,
    plan: Value,
) -> Result<Page> {
    let data = match s(&plan["kind"]) {
        "later" => call(host, "watchLater.list", json!({})).await?,
        "downloads" => call(host, "downloads.list", json!({})).await?,
        "history" | "me" => call(host, "history.list", json!({})).await?,
        kind => {
            let method = match kind {
                "cursor" => "history.cloudList",
                "search" => "history.cloudSearch",
                _ => return Err("未知记录类型".into()),
            };
            let request = json!({"business":plan["business"],"keyword":plan["keyword"],"page":number(&plan["page"]),
                "max":params["max"],"viewAt":params["viewAt"],"cursorBusiness":params["cursorBusiness"]});
            let (history, shadow) = tokio::join!(
                call(host, method, request),
                call(host, "history.cloudShadowGet", json!({}))
            );
            let mut data = history?;
            match shadow {
                Ok(status) => data["paused"] = json!(status["paused"] == true),
                Err(_) => data["shadowError"] = json!(true),
            }
            data
        }
    };
    let params = params.clone();
    ctl.owner(move |vm| present(vm, &params, &plan, data)).await
}

fn progress(item: &Value, target: &Value) -> (String, Action) {
    let mut label = s(&target["label"]).to_owned();
    // The progress prefix includes a trailing space.
    if number(&target["time"]) > 0 {
        if !label.is_empty() {
            label.push(' ');
        }
        label.push_str(&clock(number(&target["time"])));
    }
    let open = match s(&target["type"]) {
        "article" => Action::Run("history.articleNotice", Value::Null),
        "live" => go("live", json!({"roomId":number(&target["room"])})),
        "detail" => go(
            "detail",
            json!({"videoId":target["video"],"partId":item["partId"],"startMs":number(&target["start"])}),
        ),
        _ => Action::None,
    };
    (label, open)
}

fn project_progress(item: &Value, search: bool) -> Value {
    let mut data = project(
        item,
        &[
            "videoId",
            "bvid",
            "id",
            "kid",
            "business",
            "badge",
            "roomId",
            "liveStatus",
            "epId",
            "seasonId",
            "invalid",
            "durationMs",
            "positionMs",
            "progressMs",
            "watched",
            "finished",
            "watchedAt",
        ],
    );
    if search {
        data["title"] = json!(s(&item["title"]));
        data["authorName"] = json!(s(&item["authorName"]));
    }
    data
}

// Native execution of a bounded column predicate. The library controller
// chooses all columns, operands and ordering, never the storage representation.
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Predicate {
    All,
    Contains { keys: Vec<String>, term: String },
    Include { key: String, value: Value },
    Exclude { key: String, value: Value },
}
impl Predicate {
    fn matches(&self, item: &Value) -> bool {
        match self {
            Self::All => true,
            Self::Contains { keys, term } => keys.iter().any(|key| {
                s(&item[key.as_str()])
                    .to_lowercase()
                    .contains(term.as_str())
            }),
            Self::Include { key, value } => &item[key.as_str()] == value,
            Self::Exclude { key, value } => &item[key.as_str()] != value,
        }
    }
}

pub(super) fn present(vm: &Program, params: &Value, plan: &Value, mut data: Value) -> Result<Page> {
    let kind = s(&plan["kind"]);
    let mut done = 0;
    let mut running = false;
    let predicate = plan
        .get("predicate")
        .map(|rule| serde_json::from_value::<Predicate>(rule.clone()))
        .transpose()
        .map_err(|_| "本地筛选条件无效")?;
    if let Some(items) = data["items"].as_array_mut() {
        if kind == "me" {
            items.truncate(number(&plan["recentLimit"]) as usize);
        }
        for chunk in items.chunks_mut(BATCH) {
            if let Some(filter) = &predicate
                && chunk.iter().all(|item| item["_library"].is_object())
            {
                for item in chunk {
                    let visible = filter.matches(item);
                    let policy = &mut item["_library"];
                    policy["visible"] = json!(visible);
                    done += usize::from(policy["operation"] == "play" || policy["watched"] == true);
                    running |= policy["running"] == true;
                }
                continue;
            }
            let event = if kind == "downloads" {
                json!({"op":"downloads","p":project(params,&["tab"]),"status":chunk.iter().map(|i|s(&i["status"])).collect::<Vec<_>>()})
            } else {
                let search = kind == "history" && !s(&plan["keyword"]).is_empty();
                let rows: Vec<_> = chunk.iter().map(|i| project_progress(i, search)).collect();
                json!({"op":"activity","kind":kind,"p":project(params,&["pending","filter","keyword","query"]),"items":rows})
            };
            let policies: Vec<Value> = decide(vm, event)?;
            if policies.len() != chunk.len() {
                return Err("媒体库条目数量不一致".into());
            }
            for (i, policy) in chunk.iter_mut().zip(policies) {
                done += usize::from(policy["operation"] == "play" || policy["watched"] == true);
                running |= policy["running"] == true;
                i["_library"] = policy;
            }
        }
    }
    let items = list(&data["items"]);
    if kind == "me" {
        let mut p = page("我的");
        for item in items {
            let (label, action) = progress(item, &item["_library"]["target"]);
            p.blocks
                .push(row(s(&item["title"]), label, cover(item), action, vec![]));
        }
        p.extra = json!({"recent":data["items"].take()});
        return Ok(p);
    }
    let summary: Value = decide(
        vm,
        json!({"op":"summary","kind":kind,"p":controller::params(params),"count":items.len(),"done":done,"running":running}),
    )?;
    let mut p = match kind {
        "downloads" => downloads(&data, &summary, done),
        "later" => later(&data, &summary, done),
        _ => history(vm, params, plan, &data, &summary)?,
    };
    let count = items.len();
    data["_library"] = summary;
    data["_library"]["count"] = json!(count);
    data["_library"]["done"] = json!(done);
    p.extra = data;
    Ok(p)
}

pub(super) fn history_header(cloud: bool) -> Page {
    let mut p = page("观看历史");
    p.blocks.push(Block::Buttons(vec![
        tab("本地记录", "history", Value::Null, !cloud),
        tab("B 站云端历史", "history", json!({"tab":"cloud"}), cloud),
    ]));
    p
}

fn history(
    vm: &Program,
    params: &Value,
    plan: &Value,
    data: &Value,
    summary: &Value,
) -> Result<Page> {
    let cloud = plan["kind"] != "history";
    let mut p = history_header(cloud);
    let keyword = s(&plan["keyword"]);
    let mut controls = vec![];
    let mut filters = json!({"tab":params["tab"],"business":params["business"],"keyword":"$input"});
    controls.push(Button::new(
        "搜索历史",
        prompt(
            "输入标题或 UP 主名称",
            keyword,
            replace("history", filters.clone()),
        ),
    ));
    if !keyword.is_empty() {
        filters["keyword"] = Value::Null;
        controls.push(Button::new(
            format!("清除“{keyword}”"),
            replace("history", filters),
        ));
    }
    if cloud {
        if data["shadowError"] == true {
            controls.push(Button::new("无法读取云端记录状态，重试", Action::Refresh));
        }
        let business = s(&plan["business"]);
        p.blocks.push(Block::Buttons(
            [
                ("all", "全部"),
                ("archive", "视频"),
                ("pgc", "番剧影视"),
                ("live", "直播"),
            ]
            .into_iter()
            .map(|(value, label)| {
                tab(
                    label,
                    "history",
                    json!({"tab":"cloud","business":value,"keyword":keyword}),
                    business == value,
                )
            })
            .collect(),
        ));
        if let Some(paused) = data["paused"].as_bool() {
            controls.push(
                Button::new(
                    if paused {
                        "恢复云端记录"
                    } else {
                        "暂停云端记录"
                    },
                    Action::Run("history.cloudShadowSet", json!({"paused":!paused})),
                )
                .active(paused),
            );
        }
        controls.push(Button::new(
            "清空云端历史",
            confirm(
                "清空 B 站账号下的全部观看历史？其他设备上的云端记录也会删除。",
                "history.cloudClear",
                json!({}),
            ),
        ));
    } else {
        controls.push(Button::new(
            "清空本地记录",
            confirm("清空这台设备上的全部观看记录？", "history.clear", json!({})),
        ));
    }
    p.blocks.push(Block::Buttons(controls));
    let items: Vec<_> = list(&data["items"])
        .iter()
        .filter(|i| i["_library"]["visible"] == true)
        .collect();
    if items.is_empty() {
        p.blocks.push(Block::Empty(s(&summary["empty"]).into()));
    }
    let mut group = "";
    for item in items {
        let bucket = match age_seconds(&item["watchedAt"]) {
            0..86_400 => "最近 24 小时",
            86_400..604_800 => "最近 7 天",
            _ => "更早",
        };
        if group != bucket {
            p.blocks.push(Block::Section(bucket.into()));
            group = bucket;
        }
        let (label, open) = progress(item, &item["_library"]["target"]);
        let meta = strings(&[
            first(item, &["showTitle", "authorName"]),
            &label,
            &ago(&item["watchedAt"]),
        ]);
        let remove = if item["_library"]["remove"] == "cloud" {
            confirm(
                "从 B 站云端历史中移除这条记录？",
                "history.cloudRemove",
                json!({"kid":item["kid"],"videoId":item["videoId"],"aid":item["aid"]}),
            )
        } else {
            Action::Run("history.remove", json!({"videoId":item["videoId"]}))
        };
        p.blocks.push(row(
            s(&item["title"]),
            meta,
            cover(item),
            open,
            vec![Button::new("移除", remove)],
        ));
    }
    next_page(vm, &mut p, "history", params, data, s(&plan["kind"]))?;
    Ok(p)
}

fn later(data: &Value, summary: &Value, watched: usize) -> Page {
    let mut p = page("稍后再看");
    let pending = summary["pending"] == true;
    let items = list(&data["items"]);
    let mut controls = vec![
        tab(
            &format!("全部 {}", items.len()),
            "later",
            Value::Null,
            !pending,
        ),
        tab(
            &format!("未看完 {}", items.len() - watched),
            "later",
            json!({"pending":true}),
            pending,
        ),
    ];
    if summary["clearViewed"] == true {
        controls.push(Button::new(
            "清理已看完",
            confirm(
                "从稍后再看移除所有已看完的视频？",
                "watchLater.clearViewed",
                json!({}),
            ),
        ));
    }
    if summary["clearAll"] == true {
        controls.push(Button::new(
            "清空列表",
            confirm(
                "清空 B 站稍后再看的全部视频？",
                "watchLater.clearAll",
                json!({}),
            ),
        ));
    }
    p.blocks.push(Block::Buttons(controls));
    for item in items
        .iter()
        .filter(|item| item["_library"]["visible"] == true)
    {
        let (label, open) = progress(item, &item["_library"]["target"]);
        let meta = strings(&[s(&item["creator"]), &label]);
        let remove = Action::Run(
            "watchLater.remove",
            json!({"videoId":video_id(item),"aid":item["aid"]}),
        );
        p.blocks.push(row(
            s(&item["title"]),
            meta,
            cover(item),
            open,
            vec![Button::new("移除", remove)],
        ));
    }
    if p.blocks.len() == 1 {
        p.blocks.push(Block::Empty(s(&summary["empty"]).into()));
    }
    p
}

fn dynamic_target_id(target: &Value) -> &str {
    let explicit = s(&target["dynamicId"]);
    if !explicit.is_empty() {
        return explicit;
    }
    if number(&target["replyType"]) == 17 || s(&target["oidStr"]).len() >= 17 {
        return s(&target["oidStr"]);
    }
    ""
}

fn message_jump_action(item: &Value, auto_reply: bool) -> Option<Action> {
    let target = &item["target"];
    let actor = s(&item["actorName"]);
    let excerpt = s(&item["content"]);
    let parent = number(&target["rpid"]);
    let kind = number(&target["replyType"]);
    let root = if number(&target["rootRpid"]) > 0 {
        number(&target["rootRpid"])
    } else {
        parent
    };
    let attach_focus = |params: &mut Value| {
        if parent > 0 {
            params["focusRpid"] = json!(parent);
        }
        if root > 0 {
            params["focusRootRpid"] = json!(root);
        }
        if auto_reply {
            params["autoReply"] = json!(true);
            if !actor.is_empty() {
                params["focusActor"] = json!(actor);
            }
            if !excerpt.is_empty() {
                params["focusExcerpt"] = json!(excerpt);
            }
        }
    };
    if !s(&target["bvid"]).is_empty() && s(&target["kind"]) != "other" {
        let mut params = json!({
            "videoId": target["bvid"],
            "tab": "comments",
            "watchSide": "comments",
            "watchMobile": "comments",
        });
        attach_focus(&mut params);
        return Some(go("detail", params));
    }
    if s(&target["kind"]) == "dynamic" || matches!(kind, 11 | 17) {
        let dyn_id = dynamic_target_id(target);
        if !dyn_id.is_empty() {
            let mut params = json!({"dynamicId": dyn_id});
            if !s(&target["oidStr"]).is_empty() {
                params["oidStr"] = target["oidStr"].clone();
            }
            if kind > 0 {
                params["replyType"] = json!(kind);
            }
            attach_focus(&mut params);
            return Some(go("dynamic", params));
        }
        if number(&target["oidStr"]) > 0 && matches!(kind, 11 | 17) {
            let mut params = json!({
                "oidStr": target["oidStr"],
                "replyType": kind,
            });
            attach_focus(&mut params);
            return Some(go("comments", params));
        }
    }
    if parent > 0
        && matches!(kind, 1 | 11 | 17)
        && (number(&target["oidStr"]) > 0 || number(&target["aid"]) > 0)
    {
        let mut params = json!({
            "replyType": kind,
            "oidStr": target["oidStr"],
            "aid": target["aid"],
        });
        attach_focus(&mut params);
        return Some(go("comments", params));
    }
    None
}

fn message_row(item: &Value) -> Block {
    let target = &item["target"];
    let actor = s(&item["actorName"]);
    let extra = number(&item["extraActorsCount"]);
    let who = if extra > 0 {
        format!("{actor} 等 {} 人", extra + 1)
    } else {
        actor.into()
    };
    let title = if item["kind"] == "system" {
        first(item, &["title", "actorName"]).to_owned()
    } else {
        strings(&[&who, s(&item["content"])])
    };
    let context = if item["kind"] == "system" {
        s(&item["content"])
    } else {
        s(&item["sourceExcerpt"])
    };
    let meta = strings(&[s(&target["title"]), context, &ago(&item["time"])]);
    let open = match s(&target["kind"]) {
        "dynamic" => {
            let dyn_id = dynamic_target_id(target);
            if !dyn_id.is_empty() {
                let mut params = json!({"dynamicId": dyn_id});
                if !s(&target["oidStr"]).is_empty() {
                    params["oidStr"] = target["oidStr"].clone();
                }
                if number(&target["replyType"]) > 0 {
                    params["replyType"] = target["replyType"].clone();
                }
                go("dynamic", params)
            } else if !s(&target["oidStr"]).is_empty() {
                go(
                    "comments",
                    json!({
                        "oidStr": target["oidStr"],
                        "replyType": number(&target["replyType"]).max(11),
                    }),
                )
            } else {
                Action::None
            }
        }
        "video" => detail(s(&target["bvid"])),
        _ => Action::None,
    };
    let mut buttons = vec![];
    let parent = number(&target["rpid"]);
    let kind = number(&target["replyType"]);
    if parent > 0
        && matches!(kind, 1 | 11 | 17)
        && (number(&target["oidStr"]) > 0
            || number(&target["aid"]) > 0
            || !s(&target["bvid"]).is_empty())
    {
        let root = if number(&target["rootRpid"]) > 0 {
            number(&target["rootRpid"])
        } else {
            parent
        };
        if let Some(jump) = message_jump_action(item, false) {
            buttons.push(Button::new("查看对话", jump));
        }
        if matches!(s(&item["kind"]), "reply" | "at") {
            let liked = target["liked"] == true;
            let like = json!({
                "replyType": kind,
                "oidStr": target["oidStr"],
                "aid": target["aid"],
                "videoId": target["bvid"],
                "root": root,
                "rpid": parent,
                "liked": !liked,
            });
            buttons.push(
                Button::new(
                    if liked { "已赞" } else { "点赞" },
                    Action::Run("comments.like", like),
                )
                .active(liked),
            );
            if let Some(reply_jump) = message_jump_action(item, true) {
                buttons.push(Button::new("回复", reply_jump));
            }
        }
    }
    if number(&item["actorMid"]) > 0 {
        buttons.push(Button::new(
            "个人空间",
            go("space", json!({"mid":number(&item["actorMid"])})),
        ));
    }
    row(
        title,
        meta,
        s(&item["actorAvatarResourceId"]),
        open,
        buttons,
    )
}

pub(super) async fn messages(
    host: &Host,
    params: &Value,
    account: Value,
    plan: &Value,
) -> Result<Page> {
    let mut p = page("消息");
    let kind = s(&plan["active"]);
    let method = match kind {
        "at" => "messages.at",
        "like" => "messages.like",
        "system" => "messages.system",
        "reply" => "messages.reply",
        _ => return Err("无效的消息类型".into()),
    };
    let (data, counts) = tokio::join!(
        call(
            host,
            method,
            json!({"cursorId":params["cursorId"],"cursorTime":params["cursorTime"]})
        ),
        async {
            if params["unread"].is_object() {
                Ok(params["unread"].clone())
            } else if params["cursorId"].is_null() && params["_keepUnread"] != true {
                call(host, "messages.unread", json!({})).await
            } else {
                Ok(Value::Null)
            }
        },
    );
    let data = data?;
    let counts = counts.unwrap_or_default();
    p.blocks.push(Block::Buttons(
        list(&plan["tabs"])
            .iter()
            .map(|entry| {
                let value = s(&entry["id"]);
                let label = s(&entry["label"]);
                let count = number(&counts[value]);
                let text = if count == 0 {
                    label.into()
                } else {
                    format!("{label} {count}")
                };
                tab(&text, "messages", json!({"tab":value}), value == kind)
            })
            .collect(),
    ));
    let items = list(&data["items"]);
    if items.is_empty() {
        p.blocks.push(Block::Empty("暂无消息".into()));
    }
    p.blocks.extend(items.iter().map(message_row));
    if data["hasMore"] == true
        && (data["cursorId"] != params["cursorId"] || data["cursorTime"] != params["cursorTime"])
    {
        more_page(
            &mut p,
            "更早的消息",
            "messages",
            json!({"tab":kind,"cursorId":data["cursorId"],"cursorTime":data["cursorTime"]}),
        );
    }
    p.extra = data;
    p.extra["unread"] = counts;
    p.extra["inboxUser"] = account["auth"]["user"]["id"].clone();
    Ok(p)
}

pub(crate) fn download_row(item: &Value) -> Block {
    let status = s(&item["_library"]["operation"]);
    let title = s(&item["title"]);
    let part = s(&item["partTitle"]);
    let title = if !part.is_empty() && !title.contains(part) {
        strings(&[title, part])
    } else {
        title.into()
    };
    let id = json!({"id":item["id"]});
    let done = status == "play";
    let used = number(&item["downloadedBytes"]);
    let total = number(&item["totalBytes"]);
    let mut controls = vec![];
    let detail = match status {
        "play" => bytes(total.max(used)),
        "resume" | "retry" => {
            let failed = status == "retry";
            controls.push(Button::new(
                if failed { "重试" } else { "继续" },
                Action::Run("downloads.resume", id.clone()),
            ));
            if failed {
                "下载失败".into()
            } else {
                format!("已暂停 · {}", bytes(used))
            }
        }
        _ => {
            controls.push(Button::new(
                "暂停",
                Action::Run("downloads.pause", id.clone()),
            ));
            if status == "queued" {
                "排队中".into()
            } else {
                let speed = number(&item["speedBytesPerSec"]);
                let mut progress = bytes(used);
                if total != 0 {
                    progress = format!(
                        "{}% · {progress} / {}",
                        used.saturating_mul(100).saturating_div(total).min(100),
                        bytes(total)
                    );
                }
                if speed > 0 {
                    progress.push_str(&format!(" · {}/s", bytes(speed)));
                }
                progress
            }
        }
    };
    controls.push(if item["_library"]["remove"] == "delete" {
        Button::new(
            "删除",
            confirm("删除此分集的离线文件？", "downloads.remove", id),
        )
    } else {
        Button::new(
            "取消",
            confirm("取消任务并移除已下载的部分？", "downloads.cancel", id),
        )
    });
    let quality = if item["mode"] == "audio" {
        "仅音频"
    } else {
        match number(&item["quality"]) {
            120 => "4K",
            116 => "1080P 60帧",
            112 => "1080P+",
            80 => "1080P",
            64 => "720P",
            32 => "480P",
            16 => "360P",
            _ => "视频",
        }
    };
    let action = if done {
        Action::Play {
            video_id: video_id(item).into(),
            part_id: s(&item["partId"]).into(),
            title: title.clone(),
            cover: cover(item).into(),
            start_ms: 0,
        }
    } else {
        go(
            "detail",
            json!({"videoId":video_id(item),"partId":item["partId"]}),
        )
    };
    row(
        title,
        strings(&[s(&item["creator"]), quality, &detail]),
        cover(item),
        action,
        controls,
    )
}

fn downloads(data: &Value, summary: &Value, done: usize) -> Page {
    let mut p = page("离线下载");
    let all = list(&data["items"]);
    let tab_name = s(&summary["tab"]);
    let quota = number(&data["quotaBytes"]);
    let total = number(&data["totalBytes"]);
    p.blocks.push(Block::Section(format!(
        "已用 {} / {}",
        bytes(total),
        bytes(quota)
    )));
    let mut options: Vec<Button> = list(&summary["quotaGiB"])
        .iter()
        .map(|gb| {
            let limit = number(gb) * 1024_u64.pow(3);
            Button::new(
                format!("{gb} GB"),
                Action::Run("downloads.setQuota", json!({"quotaBytes":limit})),
            )
            .active(limit == quota)
        })
        .collect();
    if summary["clearAll"] == true {
        options.push(Button::new(
            "清空下载",
            confirm(
                "清空全部下载任务及离线文件？",
                "downloads.clearAll",
                json!({}),
            ),
        ));
    }
    p.blocks.push(Block::Buttons(options));
    if total >= quota && quota > 0 {
        p.blocks.push(Block::Text(
            "离线空间已满，请删除部分下载或提高上限。".into(),
        ));
    }
    p.blocks.push(Block::Buttons(vec![
        tab("全部", "downloads", Value::Null, tab_name == "all"),
        tab(
            &format!("已完成 {done}"),
            "downloads",
            json!({"tab":"completed"}),
            tab_name == "completed",
        ),
        tab(
            &format!("未完成 {}", all.len() - done),
            "downloads",
            json!({"tab":"active"}),
            tab_name == "active",
        ),
    ]));
    p.refresh_ms = summary["refresh"].as_u64();
    let mut shown = 0;
    for item in all.iter().filter(|i| i["_library"]["visible"] == true) {
        p.blocks.push(download_row(item));
        shown += 1;
    }
    if shown == 0 {
        p.blocks.push(Block::Empty(s(&summary["empty"]).into()));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(i: &Value) -> (String, Action) {
        let vm = crate::script::Script::new().unwrap().program();
        let policies: Vec<Value> = decide(
            &vm,
            json!({"op":"activity","kind":"history","p":{},"items":[project_progress(i,false)]}),
        )
        .unwrap();
        super::progress(i, &policies[0]["target"])
    }

    #[test]
    fn history_uses_the_original_target_for_each_media_type() {
        let (_, article) = progress(&json!({"kid":"article_123","videoId":"cv123"}));
        assert!(matches!(article, Action::Run("history.articleNotice", _)));
        let (_, live) = progress(&json!({"business":"live","kid":"live_9876"}));
        assert!(matches!(live,Action::Go(r) if r.name=="live" && r.params["roomId"]==9876));
        let (_, show) = progress(
            &json!({"business":"pgc","seasonId":1234,"videoId":"BV1FIXTURE002","positionMs":5000}),
        );
        assert!(
            matches!(show,Action::Go(r) if r.params["videoId"]=="ss1234" && r.params["startMs"]==0)
        );
    }
}
