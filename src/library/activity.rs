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

pub(super) async fn recent(host: &Host) -> Result<Page> {
    let mut page = page("我的");
    let history = call(host, "history.list", json!({})).await?;
    for item in list(&history["items"]).iter().take(12) {
        let (label, action) = progress(item);
        page.blocks
            .push(row(s(&item["title"]), label, cover(item), action, vec![]));
    }
    page.extra = json!({"recent": list(&history["items"]).iter().take(12).collect::<Vec<_>>()});
    Ok(page)
}

fn progress(item: &Value) -> (String, Action) {
    let id = video_id(item);
    let business = s(&item["business"]);
    if item["invalid"] == true {
        return ("视频已失效".into(), Action::None);
    }
    let kid = s(&item["kid"]);
    if business == "live" || id.starts_with("live_") || kid.starts_with("live_") {
        let room = match number(&item["roomId"]) {
            0 => [id, kid]
                .iter()
                .find_map(|id| id.strip_prefix("live_")?.parse::<u64>().ok())
                .unwrap_or(0),
            room => room,
        };
        let label = if item["liveStatus"] == 1 {
            "直播中"
        } else {
            "直播间"
        };
        return (
            label.into(),
            if room > 0 {
                go("live", json!({"roomId":room}))
            } else {
                Action::None
            },
        );
    }
    let article = business.starts_with("article")
        || id.to_ascii_lowercase().starts_with("cv")
        || kid == "article"
        || kid.starts_with("article_")
        || kid.starts_with("article-")
        || (item["badge"] == "专栏"
            && !["BV", "av", "ep", "ss"]
                .iter()
                .any(|prefix| id.starts_with(prefix)));
    if article {
        return (
            "专栏文章".into(),
            Action::Run("history.articleNotice", Value::Null),
        );
    }
    let video = if number(&item["epId"]) > 0 {
        format!("ep{}", number(&item["epId"]))
    } else if (business == "pgc" || id.is_empty()) && number(&item["seasonId"]) > 0 {
        format!("ss{}", number(&item["seasonId"]))
    } else if id.is_empty() {
        return ("视频不可用".into(), Action::None);
    } else {
        id.to_owned()
    };
    let duration = number(&item["durationMs"]);
    let pos = number(&item["positionMs"]).max(number(&item["progressMs"]));
    let finished = item["watched"] == true
        || item["finished"] == true
        || (duration > 0 && pos > 0 && pos.saturating_add(1500) >= duration);
    let progress = if finished {
        "已看完".into()
    } else if pos > 0 {
        format!("看到 {}", clock(pos))
    } else if duration > 0 {
        clock(duration)
    } else {
        String::new()
    };
    let near_end =
        !item["progressMs"].is_null() && duration > 0 && pos.saturating_add(10_000) >= duration;
    let start = if finished || pos <= 5000 || near_end {
        0
    } else {
        pos
    };
    (
        progress,
        go(
            "detail",
            json!({"videoId":video,"partId":item["partId"],"startMs":start}),
        ),
    )
}

pub(super) async fn history(host: &Host, params: &Value) -> Result<Page> {
    let mut p = page("观看历史");
    let cloud = params["tab"] == "cloud";
    p.blocks.push(Block::Buttons(vec![
        tab("本地记录", "history", Value::Null, !cloud),
        tab("B 站云端历史", "history", json!({"tab":"cloud"}), cloud),
    ]));
    let keyword = first(params, &["keyword", "query"]);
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
    let mut paused_state = Value::Null;
    let data = if cloud {
        if login_required(&mut p, &snapshot(host).await?["auth"]) {
            return Ok(p);
        }
        let business = params["business"].as_str().unwrap_or("all");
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
        let method = if keyword.is_empty() {
            "history.cloudList"
        } else {
            "history.cloudSearch"
        };
        let request = json!({
            "business":business, "keyword":keyword,"page":number(&params["page"]).max(1),
            "max":params["max"],"viewAt":params["viewAt"],"cursorBusiness":params["cursorBusiness"],
        });
        let (history, shadow) = tokio::join!(
            call(host, method, request),
            call(host, "history.cloudShadowGet", json!({}))
        );
        if let Ok(status) = shadow {
            let paused = status["paused"] == true;
            paused_state = json!(paused);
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
        history?
    } else {
        controls.push(Button::new(
            "清空本地记录",
            confirm("清空这台设备上的全部观看记录？", "history.clear", json!({})),
        ));
        call(host, "history.list", json!({})).await?
    };
    p.blocks.push(Block::Buttons(controls));
    let keyword_lower = keyword.to_lowercase();
    let items: Vec<_> = list(&data["items"])
        .iter()
        .filter(|item| {
            cloud
                || keyword.is_empty()
                || ["title", "authorName", "videoId"]
                    .iter()
                    .any(|field| s(&item[*field]).to_lowercase().contains(&keyword_lower))
        })
        .collect();
    if items.is_empty() {
        p.blocks.push(Block::Empty(
            if keyword.is_empty() {
                "还没有观看记录"
            } else {
                "没有匹配的观看记录"
            }
            .into(),
        ));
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
        let (label, open) = progress(item);
        let meta = strings(&[
            first(item, &["showTitle", "authorName"]),
            &label,
            &ago(&item["watchedAt"]),
        ]);
        let remove = if cloud {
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
    if data["hasMore"] == true {
        if !keyword.is_empty() {
            next_page(&mut p, "history", params, true);
        } else {
            let mut next = params.clone();
            for key in ["max", "viewAt", "cursorBusiness"] {
                next[key] = data[key].clone();
            }
            if next != *params {
                more_page(&mut p, "更早的记录", "history", next);
            }
        }
    }
    p.extra = data;
    p.extra["paused"] = paused_state;
    Ok(p)
}

pub(super) async fn later(host: &Host, params: &Value) -> Result<Page> {
    let mut p = page("稍后再看");
    if login_required(&mut p, &snapshot(host).await?["auth"]) {
        return Ok(p);
    }
    let data = call(host, "watchLater.list", json!({})).await?;
    let pending = params["pending"] == true || params["filter"] == "unwatched";
    let items = list(&data["items"]);
    let watched = items.iter().filter(|item| item["watched"] == true).count();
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
    if watched > 0 {
        controls.push(Button::new(
            "清理已看完",
            confirm(
                "从稍后再看移除所有已看完的视频？",
                "watchLater.clearViewed",
                json!({}),
            ),
        ));
    }
    if !items.is_empty() {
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
        .filter(|item| !pending || item["watched"] != true)
    {
        let (label, open) = progress(item);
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
    if items.is_empty() || (pending && watched == items.len()) {
        p.blocks.push(Block::Empty(
            if pending {
                "列表里的视频都看完了"
            } else {
                "稍后再看中还没有视频"
            }
            .into(),
        ));
    }
    p.extra = data;
    Ok(p)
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

pub(super) async fn messages(host: &Host, params: &Value) -> Result<Page> {
    let mut p = page("消息");
    let account = snapshot(host).await?;
    if login_required(&mut p, &account["auth"]) {
        return Ok(p);
    }
    let kind = params["tab"].as_str().unwrap_or("reply");
    let method = match kind {
        "at" => "messages.at",
        "like" => "messages.like",
        "system" => "messages.system",
        _ => "messages.reply",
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
        [
            ("reply", "回复我的"),
            ("at", "@ 我的"),
            ("like", "收到的赞"),
            ("system", "系统通知"),
        ]
        .into_iter()
        .map(|(value, label)| {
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

fn download_row(item: &Value) -> Block {
    let status = s(&item["status"]);
    let title = s(&item["title"]);
    let part = s(&item["partTitle"]);
    let title = if !part.is_empty() && !title.contains(part) {
        strings(&[title, part])
    } else {
        title.into()
    };
    let id = json!({"id":item["id"]});
    let done = status == "completed";
    let used = number(&item["downloadedBytes"]);
    let total = number(&item["totalBytes"]);
    let mut controls = vec![];
    let detail = match status {
        "completed" => bytes(total.max(used)),
        "paused" | "failed" => {
            let failed = status == "failed";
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
    controls.push(if done {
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

pub(super) async fn downloads(host: &Host, params: &Value) -> Result<Page> {
    let mut p = page("离线下载");
    let data = call(host, "downloads.list", json!({})).await?;
    let all = list(&data["items"]);
    let done = all
        .iter()
        .filter(|item| item["status"] == "completed")
        .count();
    let tab_name = params["tab"].as_str().unwrap_or("all");
    let quota = number(&data["quotaBytes"]);
    let total = number(&data["totalBytes"]);
    p.blocks.push(Block::Section(format!(
        "已用 {} / {}",
        bytes(total),
        bytes(quota)
    )));
    let mut options: Vec<Button> = [1_u64, 2, 5, 10, 20]
        .iter()
        .map(|gb| {
            let limit = gb * 1024_u64.pow(3);
            Button::new(
                format!("{gb} GB"),
                Action::Run("downloads.setQuota", json!({"quotaBytes":limit})),
            )
            .active(limit == quota)
        })
        .collect();
    if !all.is_empty() {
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
    if all
        .iter()
        .any(|item| matches!(s(&item["status"]), "queued" | "downloading"))
    {
        p.refresh_ms = Some(1500);
    }
    let mut shown = 0;
    for item in all {
        let complete = item["status"] == "completed";
        if (tab_name == "active" && complete) || (tab_name == "completed" && !complete) {
            continue;
        }
        p.blocks.push(download_row(item));
        shown += 1;
    }
    if shown == 0 {
        p.blocks.push(Block::Empty(
            if all.is_empty() {
                "可在视频详情页下载音频或视频。"
            } else {
                "这个分类下还没有任务"
            }
            .into(),
        ));
    }
    p.extra = data;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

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
