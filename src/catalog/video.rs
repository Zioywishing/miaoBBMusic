use super::*;

pub(super) async fn detail(host: &Host, route: &Route) -> Result<Page> {
    let p = &route.params;
    let requested_id = s(&p["videoId"]);
    if requested_id.is_empty() {
        return Err("缺少视频编号".into());
    }
    let (detail, core, history) = tokio::join!(
        call(
            host,
            "video.getDetail",
            json!({"videoId":requested_id,"deferRelation":true})
        ),
        call(host, "app.getCoreSnapshot", json!({})),
        call(host, "history.list", json!({})),
    );
    let data = detail?;
    let core = core?;
    let settings = &core["settings"];
    let pgc = &data["pgc"];
    let bvid = s(&data["bvid"]).if_empty(requested_id);
    // An episode may share its canonical BV with a UGC upload. Retain the
    // episode identity for playback, and use the actual BV for interactions.
    let playback_id = if num(&pgc["epId"]) > 0 {
        format!("ep{}", num(&pgc["epId"]))
    } else {
        bvid.to_owned()
    };
    let history = history.unwrap_or_default();
    let previous = items(&history["items"]).iter().find(|item| {
        let id = s(&item["videoId"]);
        id == requested_id || id == bvid || id == playback_id
    });
    let parts = items(&data["parts"]);
    let requested = num(&p["partId"]);
    let explicit = parts
        .iter()
        .position(|part| requested != 0 && num(&part["id"]) == requested)
        .or_else(|| {
            num(&p["partNumber"])
                .checked_sub(1)
                .and_then(|n| usize::try_from(n).ok())
        });
    let auto_resume =
        yes(&settings["resumePlayback"]) && explicit.is_none() && p["startMs"].is_null();
    // Defer the authenticated cloud checkpoint so it runs in parallel with
    // media.resolve (playurl) inside the playback resolver instead of blocking
    // detail load serially before playurl even starts.
    let read_cloud = auto_resume
        && core["auth"]["status"] == "authenticated"
        && settings["syncCloudHistory"] != false
        && !pgc.is_object()
        && !yes(&data["offline"])
        && num(&p["partId"]) == 0
        && num(&p["partNumber"]) == 0;
    let local_val = previous.unwrap_or(&Value::Null);
    let resume = if auto_resume {
        resume_candidate(&data, local_val, &core["auth"], settings, &Value::Null)
    } else {
        None
    };
    // A recent valid local seek (< 60s) always outranks cloud progress, so
    // playback can start immediately without waiting on video.cloudProgress.
    let local_fresh_wins = resume.is_some() && is_fresh_local_seek(local_val);
    let cloud_resume_pending = read_cloud && !local_fresh_wins;
    let selected = explicit
        .filter(|&i| i < parts.len())
        .or_else(|| resume.map(|r| r.0))
        .unwrap_or(0);
    let part = parts
        .get(selected)
        .ok_or_else(|| "这个视频暂无可播放的分 P".to_string())?;
    let part_id = s(&part["id"]);
    let start_ms = resume.map_or_else(|| num(&p["startMs"]), |r| r.1);
    let duration_ms = num(&part["durationMs"]);
    let start_ms = if duration_ms > 0 && start_ms >= duration_ms {
        0
    } else {
        start_ms
    };
    let mut out = page(if pgc.is_object() {
        "剧集详情"
    } else {
        "视频详情"
    });
    let favorite = contains_video(&core["favorites"], bvid);
    let keep_supplement = yes(&p["_keepSupplement"]);
    let relation_loaded = data["relation"].is_object()
        || yes(&data["offline"])
        || core["auth"]["status"] != "authenticated"
        || pgc.is_object();
    out.extra = json!({
        "detail":data,"videoId":playback_id,"partId":part_id,"startMs":start_ms,"auth":core["auth"],
        "settings":settings, "resume":previous, "autoResume":auto_resume, "favorite":favorite,
        "cloudProgress":Value::Null,"progressChecked":local_fresh_wins,
        "cloudResumePending":cloud_resume_pending,"relationLoaded":relation_loaded
    });
    if !keep_supplement {
        out.extra["supplemented"] = json!(false);
        out.extra["related"] = json!([]);
        out.extra["tags"] = json!([]);
        out.extra["chapters"] = json!([]);
    }
    let mut hero = clip_card(&data);
    let play = |ms| Action::Play {
        video_id: playback_id.clone(),
        part_id: part_id.to_owned(),
        title: s(&data["title"]).to_owned(),
        cover: s(&data["coverResourceId"]).to_owned(),
        start_ms: ms,
    };
    let part_name = if parts.len() > 1 {
        format!("P{}  {}", selected + 1, s(&part["title"]))
    } else {
        String::new()
    };
    let views = format!("{} 播放", count(&data["playCount"]));
    let danmaku = if data["danmakuCount"].is_number() {
        format!("{} 弹幕", count(&data["danmakuCount"]))
    } else {
        String::new()
    };
    let resume_time =
        if start_ms > 0 && (yes(&settings["showResumePrompt"]) || !p["startMs"].is_null()) {
            format!("从 {} 继续", clock(start_ms))
        } else {
            String::new()
        };
    hero.meta = join(&[&views, &danmaku, &part_name, &resume_time]);
    hero.badge = if yes(&data["offline"]) {
        "离线缓存".into()
    } else if yes(&pgc["isPreview"]) {
        "试看".into()
    } else if duration_ms > 0 {
        clock(duration_ms)
    } else {
        hero.badge
    };
    hero.action = play(start_ms);
    out.blocks.push(Block::Hero(hero));

    let can_interact = !yes(&data["offline"]) && pgc["canInteract"].as_bool().unwrap_or(true);
    let mut author_buttons = Vec::new();
    if num(&data["authorId"]) > 0
        && !pgc.is_object()
        && !yes(&data["offline"])
        && num(&core["auth"]["user"]["id"]) != num(&data["authorId"])
    {
        author_buttons.push(follow_button(
            &data["authorId"],
            yes(&data["relation"]["following"]),
        ));
    }
    if !s(&data["creator"]).is_empty() {
        out.blocks.push(Block::Row {
            title: s(&data["creator"]).to_owned(),
            meta: if pgc.is_object() {
                join(&[s(&pgc["publishStatus"]), s(&pgc["badge"])])
            } else {
                bvid.to_owned()
            },
            image: s(&data["authorAvatar"]).into(),
            action: space_action(&data["authorId"]),
            buttons: author_buttons,
        });
    }
    if pgc.is_object() && !yes(&data["offline"]) {
        pgc_buttons(&mut out, pgc);
    }

    let mut actions = Vec::new();
    if start_ms > 0 {
        actions.push(Button::new("从头播放", play(0)));
    }
    if can_interact {
        interactions(&mut actions, &data, bvid);
    }
    actions.push(
        Button::new("收藏", go("favorites", json!({"pick":bvid})))
            .active(favorite || yes(&data["relation"]["favorited"])),
    );
    if can_interact {
        actions.push(Button::new(
            "稍后再看",
            Action::Run("watchLater.add", json!({"videoId":bvid,"aid":data["aid"]})),
        ));
        if settings["showComments"] != false {
            actions.push(Button::new(
                format!("评论 {}", count(&data["stats"]["reply"])),
                go("comments", json!({"videoId":bvid,"aid":data["aid"]})),
            ));
        }
    }
    out.blocks.push(Block::Buttons(actions));

    if parts.len() > 1 {
        out.blocks
            .push(Block::Section(format!("选集  ·  {} 个分 P", parts.len())));
        let options = parts
            .iter()
            .enumerate()
            .map(|(i, item)| {
                Button::new(
                    format!("P{}  {}", i + 1, s(&item["title"])),
                    replace(
                        route,
                        json!({"partId":item["id"],"partNumber":null,"startMs":0}),
                    ),
                )
                .active(i == selected)
            })
            .collect();
        out.blocks.push(Block::Buttons(options));
    }

    if yes(&data["offline"]) {
        out.blocks
            .push(Block::Text("当前使用本机已缓存的视频。".into()));
        return Ok(out);
    }
    let mut options = vec![("info", "简介")];
    if data["season"].is_object() {
        options.push(("season", if pgc.is_object() { "剧集" } else { "合集" }));
    }
    if settings["showRelated"] != false && !pgc.is_object() {
        options.push(("related", "相关推荐"));
    }
    if yes(&settings["showVideoChapters"]) {
        options.push(("chapters", "章节"));
    }
    if !pgc.is_object() {
        options.push(("summary", "AI 总结"));
    }
    options.push(("download", "下载"));
    out.blocks.push(tabs(route, "tab", &options));
    let target =
        json!({"videoId":bvid,"aid":data["aid"],"partId":part_id,"upMid":data["authorId"]});
    match s(&p["tab"]) {
        "related" => {
            let (related, blocked) =
                tokio::join!(call(host, "video.related", target), Blocklist::read(host));
            match related {
                Ok(data) => blocked?.clips(&mut out, &data),
                Err(error) => unavailable(&mut out, "相关推荐", error),
            }
        }
        "season" => season(&mut out, &data, &playback_id),
        "download" => downloads(&mut out, route, &data, part, &playback_id),
        "chapters" => match call(host, "video.chapters", target).await {
            Ok(data) => {
                let chapters = items(&data["chapters"]);
                if chapters.is_empty() {
                    out.blocks.push(Block::Empty("此视频没有章节信息".into()));
                }
                for chapter in chapters {
                    let ms = num(&chapter["fromMs"]);
                    out.blocks.push(Block::Row {
                        title: s(&chapter["title"]).to_owned(),
                        meta: clock(ms),
                        image: s(&chapter["imgUrl"]).to_owned(),
                        action: play(ms),
                        buttons: vec![],
                    });
                }
            }
            Err(error) => unavailable(&mut out, "章节", error),
        },
        "summary" => match call(host, "video.aiSummary", target).await {
            Ok(data) if !s(&data["summary"]).is_empty() => {
                out.extra["summary"] = data.clone();
                out.blocks.push(Block::Text(s(&data["summary"]).into()));
                for point in items(&data["outline"]) {
                    let ms = num(&point["timestamp"]).saturating_mul(1000);
                    out.blocks.push(Block::Row {
                        title: s(&point["title"]).to_owned(),
                        meta: clock(ms),
                        image: String::new(),
                        action: play(ms),
                        buttons: vec![],
                    });
                }
            }
            Ok(data) => {
                out.extra["summary"] = data;
                out.blocks.push(Block::Empty("此视频暂无 AI 总结".into()));
            }
            Err(error) => {
                out.extra["summaryError"] = json!(error);
                unavailable(&mut out, "AI 总结", error);
            }
        },
        _ => {
            if !s(&data["description"]).is_empty() {
                out.blocks.push(Block::Text(s(&data["description"]).into()));
            }
            if pgc.is_object() {
                season(&mut out, &data, &playback_id);
            }
            if !items(&data["staff"]).is_empty() {
                out.blocks.push(Block::Section("联合创作".into()));
                for staff in items(&data["staff"]) {
                    out.blocks.push(Block::Row {
                        title: s(&staff["name"]).into(),
                        meta: s(&staff["title"]).into(),
                        image: s(&staff["avatarUrl"]).into(),
                        action: space_action(&staff["mid"]),
                        buttons: vec![],
                    });
                }
            }
            if !pgc.is_object() {
                if yes(&p["tags"]) {
                    match call(host, "video.tags", target).await {
                        Ok(tags) => {
                            let labels: Vec<_> = items(&tags["tags"])
                                .iter()
                                .filter_map(|item| {
                                    let name = s(&item["tagName"]);
                                    (!name.is_empty()).then(|| {
                                        Button::new(name, go("search", json!({"query":name})))
                                    })
                                })
                                .collect();
                            if labels.is_empty() {
                                out.blocks.push(Block::Empty("暂无标签".into()));
                            } else {
                                out.blocks.push(Block::Buttons(labels));
                            }
                        }
                        Err(error) => unavailable(&mut out, "标签", error),
                    }
                } else {
                    out.blocks.push(Block::Buttons(vec![Button::new(
                        "查看标签",
                        replace(route, json!({"tags":true})),
                    )]));
                }
            }
        }
    }
    Ok(out)
}

fn contains_video(folder: &Value, bvid: &str) -> bool {
    items(&folder["videoIds"]).iter().any(|id| id == bvid)
        || items(&folder["children"])
            .iter()
            .any(|child| contains_video(child, bvid))
}

fn is_fresh_local_seek(local: &Value) -> bool {
    let position = num(&local["positionMs"]);
    if position <= 5_000 {
        return false;
    }
    let timestamp = num(&local["watchedAt"]);
    if timestamp == 0 {
        return false;
    }
    let watched = if timestamp < 1_000_000_000_000 {
        timestamp * 1_000
    } else {
        timestamp
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    now.saturating_sub(watched) < 60_000
}

// These are the same guard intervals used for the manual resume prompt.
// A new local seek wins over a stale server position for one minute.
fn resume_candidate(
    data: &Value,
    local: &Value,
    auth: &Value,
    settings: &Value,
    cloud: &Value,
) -> Option<(usize, u64)> {
    let parts = items(&data["parts"]);
    if parts.is_empty() {
        return None;
    }
    let lookup = |cid: &Value| parts.iter().position(|p| num(&p["id"]) == num(cid));
    let valid = |idx: usize, pos: u64| {
        let ms = num(&parts[idx]["durationMs"]);
        let duration = if ms == 0 {
            num(&data["durationMs"])
        } else {
            ms
        };
        pos >= 5_000 && (duration == 0 || pos < duration.saturating_sub(10_000))
    };
    let index = lookup(&local["partId"]).unwrap_or(0);
    let position = num(&local["positionMs"]);
    if auth["status"] == "authenticated" && settings["syncCloudHistory"] != false {
        let pgc = &data["pgc"];
        let (remote, pos, done) = if pgc.is_object() {
            (
                Some(0),
                num(&pgc["lastTimeMs"]),
                yes(&pgc["lastFinished"])
                    || num(&pgc["lastEpId"]) == 0
                    || pgc["lastEpId"] != pgc["epId"],
            )
        } else {
            (
                lookup(&cloud["cid"]),
                num(&cloud["positionMs"]),
                yes(&cloud["finished"]),
            )
        };
        let timestamp = num(&local["watchedAt"]);
        let watched = if timestamp < 1_000_000_000_000 {
            timestamp * 1_000
        } else {
            timestamp
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let fresh = watched > 0 && now.saturating_sub(watched) < 60_000;
        let ahead = remote.is_some_and(|idx| idx != index) || pos > position.saturating_add(10_000);
        if !done && valid(remote.unwrap_or(0), pos) && (position <= 5_000 || (!fresh && ahead)) {
            return Some((remote.unwrap_or(0), pos));
        }
    }
    valid(index, position).then_some((index, position))
}

fn interactions(actions: &mut Vec<Button>, data: &Value, bvid: &str) {
    let liked = yes(&data["relation"]["liked"]);
    let coined = num(&data["relation"]["coined"]);
    let interact = |action: &str| {
        Action::Run(
            "video.interact",
            json!({"videoId":bvid,"action":action,"multiply":1,"selectLike":false}),
        )
    };
    let label = if liked { "已赞" } else { "点赞" };
    actions.push(
        Button::new(
            format!("{label} {}", count(&data["stats"]["like"])),
            interact(if liked { "unlike" } else { "like" }),
        )
        .active(liked),
    );
    if coined < 2 {
        actions.push(Button::new(
            format!("投币 {}", count(&data["stats"]["coin"])),
            confirm("为这个视频投 1 枚硬币？", interact("coin")),
        ));
        actions.push(Button::new(
            "一键三连",
            confirm(
                "点赞、收藏并投币，最多将使用 2 枚硬币。确认三连？",
                interact("triple"),
            ),
        ));
    } else {
        actions.push(Button::new("已投 2 枚硬币", Action::None).active(true));
    }
}

fn pgc_buttons(out: &mut Page, pgc: &Value) {
    let id = num(&pgc["seasonId"]);
    if id == 0 {
        return;
    }
    let followed = yes(&pgc["following"]);
    let run = Action::Run("pgc.follow", json!({"seasonId":id,"follow":!followed}));
    let mut choices = vec![if followed {
        Button::new("已追看", confirm("取消追看本季？", run)).active(true)
    } else {
        Button::new("追看本季", run)
    }];
    if followed {
        for (status, label) in [(1, "想看"), (2, "在看"), (3, "看过")] {
            choices.push(
                Button::new(
                    label,
                    Action::Run(
                        "pgc.updateFollowStatus",
                        json!({"seasonId":id,"status":status}),
                    ),
                )
                .active(num(&pgc["followStatus"]) == status),
            );
        }
    }
    out.blocks.push(Block::Buttons(choices));
}

fn season(out: &mut Page, data: &Value, current: &str) {
    let season = &data["season"];
    let seasons = items(&data["pgc"]["seasons"]);
    if seasons.len() > 1 {
        out.blocks.push(Block::Buttons(
            seasons
                .iter()
                .map(|entry| {
                    let id = num(&entry["seasonId"]);
                    Button::new(
                        s(&entry["seasonTitle"]),
                        go("detail", json!({"videoId":format!("ss{id}")})),
                    )
                    .active(id == num(&season["seasonId"]))
                })
                .collect(),
        ));
    }
    for section in items(&season["sections"]) {
        let title = s(&section["title"]).if_empty(s(&season["title"]));
        if !title.is_empty() {
            out.blocks.push(Block::Section(title.to_owned()));
        }
        for ep in items(&section["episodes"]) {
            let id = if yes(&ep["isPgc"]) && num(&ep["epId"]) > 0 {
                format!("ep{}", num(&ep["epId"]))
            } else {
                s(&ep["videoId"]).to_owned()
            };
            if id.is_empty() {
                continue;
            }
            let label = if id == current { "当前" } else { "" };
            out.blocks.push(Block::Row {
                title: s(&ep["title"]).into(),
                meta: join(&[label, &clock(num(&ep["durationMs"])), s(&ep["badge"])]),
                image: s(&ep["coverResourceId"]).into(),
                action: go("detail", json!({"videoId":id,"partId":ep["partId"]})),
                buttons: vec![],
            });
        }
    }
}

fn downloads(out: &mut Page, route: &Route, data: &Value, part: &Value, id: &str) {
    out.blocks.push(tabs(
        route,
        "quality",
        &[
            ("80", "1080P"),
            ("64", "720P"),
            ("32", "480P"),
            ("16", "360P"),
        ],
    ));
    let quality = num(&route.params["quality"]);
    let action = |mode| {
        Action::Run(
            "downloads.start",
            json!({
                "videoId":id,"partId":part["id"],"mode":mode,"quality":if quality == 0 {80} else {quality},
                "title":data["title"],"durationMs":part["durationMs"],"creator":data["creator"],
                "partTitle":part["title"],"authorId":data["authorId"],"aid":data["aid"],"coverUrl":data["coverResourceId"]
            }),
        )
    };
    out.blocks.push(Block::Row {
        title: s(&part["title"]).if_empty(s(&data["title"])).into(),
        meta: clock(num(&part["durationMs"])),
        image: String::new(),
        action: Action::None,
        buttons: vec![
            Button::new("下载视频", action("video")),
            Button::new("仅下载音频", action("audio")),
        ],
    });
    out.blocks.push(Block::Buttons(vec![Button::new(
        "查看下载列表",
        Action::Go(Route::root("downloads")),
    )]));
}

// Only the embedded watch list accumulates pages. Standalone comment and
// reply screens have their own navigation/cursor policy in comments.rs.
fn append_watch_comments(previous: &mut Value, page: &mut Value) {
    if !previous.is_object() || !page.is_object() {
        return;
    }
    // oidStr can exceed JavaScript's safe integer range. Never convert it
    // through a number or combine comments from different reply targets.
    if previous["oidStr"] != page["oidStr"] || previous["replyType"] != page["replyType"] {
        return;
    }
    if previous["pinned"].is_object() {
        page["pinned"] = previous["pinned"].take();
    }
    let mut seen = HashSet::new();
    if let Some(pinned) = page.get("pinned").filter(|v| v.is_object()) {
        seen.insert(num(&pinned["rpid"]));
    }
    let mut combined = match previous["items"].take() {
        Value::Array(items) => items,
        _ => Vec::new(),
    };
    if let Value::Array(mut new) = page["items"].take() {
        combined.append(&mut new);
    }
    // Keep stable order across overlapping server pages. The new response
    // owns total, next, nextOffset and isEnd even if all its rows repeat.
    combined.retain(|item| seen.insert(num(&item["rpid"])));
    page["items"] = Value::Array(combined);
}

pub(super) fn set_watch_comments(
    extra: &mut Value,
    response: Result<Option<Value>>,
    append: bool,
    blocked: &Blocklist,
) {
    if let Some(fields) = extra.as_object_mut() {
        fields.remove("commentsError");
        fields.remove("commentsMoreError");
    }
    match response {
        Ok(Some(mut page)) => {
            if append {
                let previous = &mut extra["comments"];
                let same_target = previous["oidStr"] == page["oidStr"]
                    && previous["replyType"] == page["replyType"];
                // Match the cursor the adapter will actually consume. Some
                // responses advance a counter but repeat the same opaque token.
                let cursor = |p: &Value| {
                    if s(&p["nextOffset"]).trim().is_empty() {
                        json!(num(&p["next"]))
                    } else {
                        p["nextOffset"].clone()
                    }
                };
                let current = cursor(previous);
                let next = cursor(&page);
                let mut used = previous
                    .get("_recentCursors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                used.push(current);
                let stalled =
                    same_target && page["isEnd"] == false && (used.contains(&next) || next == 0);
                if same_target && page["isEnd"] == false {
                    if stalled {
                        page["next"] = previous["next"].clone();
                        page["nextOffset"] = previous["nextOffset"].clone();
                        used.pop();
                    }
                    used.drain(..used.len().saturating_sub(8));
                    page["_recentCursors"] = Value::Array(used);
                }
                append_watch_comments(previous, &mut page);
                if stalled {
                    // A repeated cursor is retryable, never turn it into
                    // an endlessly pending or automatically repeating load.
                    extra["commentsMoreError"] = json!("未取得下一页评论");
                }
            }
            // Re-check the entire displayed list, including cached replies,
            // against the current blocklist.
            blocked.filter_comments(&mut page);
            extra["comments"] = page;
        }
        Ok(None) => extra["comments"] = Value::Null,
        Err(error) if append => {
            blocked.filter_comments(&mut extra["comments"]);
            extra["commentsMoreError"] = json!(error);
        }
        Err(error) => {
            extra["comments"] = Value::Null;
            extra["commentsError"] = json!(error);
        }
    }
}

/// Fetch independent secondary panels only after the cover and local resume
/// point are available. Each optional panel has its own failure state.
pub async fn detail_supplement(host: &Host, route: &Route, extra: &Value) -> Result<Value> {
    let data = &extra["detail"];
    if !data.is_object() || route.name != "detail" {
        return Err("缺少视频详情".into());
    }
    let mut result = extra.clone();
    result["supplemented"] = json!(true);
    if yes(&data["offline"]) {
        return Ok(result);
    }
    let p = &route.params;
    let settings = &extra["settings"];
    let bvid = s(&data["bvid"]).if_empty(s(&extra["videoId"]));
    let payload = json!({"videoId":bvid,"partId":extra["partId"],"aid":data["aid"]});
    let cloud_target = merge(&payload, json!({"partId":data["parts"][0]["id"]}));
    let sort = if p["commentSort"] == "time" {
        "time"
    } else {
        "hot"
    };
    let sort_changed = (extra["comments"].is_object() || extra["commentSort"].is_string())
        && s(&extra["commentSort"]).if_empty("hot") != sort;
    let has_cursor = num(&p["commentNext"]) > 0 || !s(&p["commentOffset"]).is_empty();
    let append = !sort_changed && has_cursor && extra["comments"].is_object();
    let mut comments = merge(&payload, json!({"sort":sort}));
    // Offsets are opaque and tied to a sort order. A stale cursor carried
    // over by a route must never skip the first page of the new sort.
    if !sort_changed && has_cursor {
        comments = merge(
            &comments,
            json!({"next":p["commentNext"],"offset":p["commentOffset"]}),
        );
    }
    result["commentSort"] = json!(sort);
    let cloud = extra["auth"]["status"] == "authenticated"
        && settings["syncCloudHistory"] != false
        && !data["pgc"].is_object()
        && num(&p["partId"]) == 0
        && num(&p["partNumber"]) == 0
        && p["startMs"].is_null();
    let can_interact = data["pgc"]["canInteract"] != false;
    let focus_rpid = {
        let root = num(&p["focusRootRpid"]);
        if root > 0 {
            root
        } else {
            num(&p["focusRpid"])
        }
    };
    let focus_comment = focus_rpid != 0;
    if !append && !sort_changed && focus_comment {
        comments["seekRpid"] = json!(focus_rpid);
    }
    let comment_request = panel(
        host,
        "comments.list",
        &comments,
        (settings["showComments"] != false || focus_comment) && can_interact,
    );
    let retry_panel = s(&p["_retryPanel"]);
    let retry_fresh = !retry_panel.is_empty()
        && !p["_retryNonce"].is_null()
        && p["_retryNonce"] != extra["_retryHandled"];
    if yes(&extra["supplemented"]) && (append || sort_changed || p["_refreshComments"] == true) {
        // Paging the rail must not restart unrelated requests or change
        // the current part when a different cloud position has arrived.
        let (page, blocked) = tokio::join!(comment_request, Blocklist::read(host));
        match blocked {
            Ok(blocked) => set_watch_comments(&mut result, page, append, &blocked),
            // No unfiltered new rows may be published if the blocklist read fails.
            Err(error) if append => result["commentsMoreError"] = json!(error),
            Err(error) => {
                result["comments"] = Value::Null;
                result["commentsError"] = json!(error);
            }
        }
        return Ok(result);
    }
    if retry_fresh {
        result["_retryHandled"] = p["_retryNonce"].clone();
        match retry_panel {
            "comments" => {
                let (page, blocked) = tokio::join!(comment_request, Blocklist::read(host));
                match blocked {
                    Ok(blocked) => set_watch_comments(&mut result, page, false, &blocked),
                    Err(error) => {
                        result["comments"] = Value::Null;
                        result["commentsError"] = json!(error);
                    }
                }
                return Ok(result);
            }
            "related" => {
                let (related, blocked) = tokio::join!(
                    panel(
                        host,
                        "video.related",
                        &payload,
                        settings["showRelated"] != false
                    ),
                    Blocklist::read(host),
                );
                if let Some(obj) = result.as_object_mut() {
                    obj.remove("relatedError");
                }
                match (related, blocked) {
                    (Ok(Some(mut value)), Ok(blocked)) => {
                        if let Some(list) = value["items"].as_array_mut() {
                            list.retain(|entry| {
                                !blocked.hides(&entry["authorId"], s(&entry["title"]))
                            });
                        }
                        result["related"] = value["items"].take();
                    }
                    (Ok(None), Ok(_)) => result["related"] = json!([]),
                    (Err(error), _) | (_, Err(error)) => result["relatedError"] = json!(error),
                }
                return Ok(result);
            }
            "tags" => {
                if let Some(obj) = result.as_object_mut() {
                    obj.remove("tagsError");
                }
                match panel(host, "video.tags", &payload, can_interact).await {
                    Ok(Some(mut value)) => result["tags"] = value["tags"].take(),
                    Ok(None) => result["tags"] = json!([]),
                    Err(error) => result["tagsError"] = json!(error),
                }
                return Ok(result);
            }
            "summary" => {
                let target = merge(&payload, json!({"upMid": data["authorId"]}));
                if let Some(obj) = result.as_object_mut() {
                    obj.remove("summaryError");
                }
                match panel(host, "video.aiSummary", &target, !data["pgc"].is_object()).await {
                    Ok(Some(value)) => result["summary"] = value,
                    Ok(None) => result["summary"] = Value::Null,
                    Err(error) => result["summaryError"] = json!(error),
                }
                return Ok(result);
            }
            _ => {}
        }
    }
    if yes(&extra["supplemented"])
        && extra["_chaptersPartId"] != extra["partId"]
        && !s(&extra["partId"]).is_empty()
    {
        if yes(&settings["showVideoChapters"]) {
            match panel(host, "video.chapters", &payload, true).await {
                Ok(Some(mut value)) => {
                    result["chapters"] = value["chapters"].take();
                    if let Some(map) = result.as_object_mut() {
                        map.remove("chaptersError");
                    }
                }
                Ok(None) => result["chapters"] = json!([]),
                Err(error) => result["chaptersError"] = json!(error),
            }
        } else {
            result["chapters"] = json!([]);
        }
        result["_chaptersPartId"] = extra["partId"].clone();
        return Ok(result);
    }
    let need_relation = !yes(&extra["relationLoaded"])
        && !data["relation"].is_object()
        && extra["auth"]["status"] == "authenticated"
        && !data["pgc"].is_object();
    let relation_target = json!({"videoId":bvid,"authorId":data["authorId"]});
    let (related, comments, tags, chapters, progress, relation, blocked) = tokio::join!(
        panel(
            host,
            "video.related",
            &payload,
            settings["showRelated"] != false
        ),
        comment_request,
        panel(host, "video.tags", &payload, can_interact),
        panel(
            host,
            "video.chapters",
            &payload,
            yes(&settings["showVideoChapters"])
        ),
        async {
            if yes(&extra["progressChecked"]) {
                if let Some(error) = extra["cloudProgressError"].as_str() {
                    Err(error.to_string())
                } else {
                    Ok(Some(json!({"progress":extra["cloudProgress"]})))
                }
            } else {
                panel(host, "video.cloudProgress", &cloud_target, cloud).await
            }
        },
        panel(host, "video.relation", &relation_target, need_relation),
        Blocklist::read(host),
    );
    let blocked = blocked?;
    if need_relation {
        if let Ok(Some(mut value)) = relation
            && value["relation"].is_object()
        {
            result["detail"]["relation"] = value["relation"].take();
        }
        result["relationLoaded"] = json!(true);
    }
    set_watch_comments(&mut result, comments, append, &blocked);
    for (key, field, response) in [
        ("related", "items", related),
        ("tags", "tags", tags),
        ("chapters", "chapters", chapters),
        ("cloudProgress", "progress", progress),
    ] {
        let err_key = format!("{key}Error");
        if let Some(obj) = result.as_object_mut() {
            obj.remove(&err_key);
        }
        match response {
            Ok(Some(mut value)) => {
                if key == "related"
                    && let Some(list) = value["items"].as_array_mut()
                {
                    list.retain(|entry| !blocked.hides(&entry["authorId"], s(&entry["title"])));
                }
                result[key] = value[field].take();
            }
            Ok(None) => {
                result[key] = if matches!(key, "related" | "tags" | "chapters") {
                    json!([])
                } else {
                    Value::Null
                }
            }
            Err(error) => result[err_key] = json!(error),
        }
    }
    // A checkpoint already used for autoplay must not be re-evaluated
    // after the local seek's freshness window expires during panel loading.
    if yes(&extra["autoResume"])
        && !yes(&extra["progressChecked"])
        && result["cloudProgress"].is_object()
        && let Some((idx, ms)) = resume_candidate(
            data,
            &extra["resume"],
            &extra["auth"],
            settings,
            &result["cloudProgress"],
        )
    {
        let part = &data["parts"][idx]["id"];
        result["startMs"] = json!(ms);
        result["partId"] = part.clone();
        if part != &extra["partId"] && yes(&settings["showVideoChapters"]) {
            // The server can point to a different part with its own chapters.
            let target = merge(&payload, json!({"partId":part}));
            result["chapters"] = json!([]);
            match panel(host, "video.chapters", &target, true).await {
                Ok(Some(mut data)) => {
                    result["chapters"] = data["chapters"].take();
                    if let Some(map) = result.as_object_mut() {
                        map.remove("chaptersError");
                    }
                }
                Err(error) => result["chaptersError"] = json!(error),
                Ok(None) => {}
            }
        }
    }
    result["_chaptersPartId"] = result["partId"].clone();
    Ok(result)
}

/// Update the pending play action without seeking any already-running player.
/// The caller checks the navigation generation before applying a response.
pub fn apply_detail_supplement(page: &mut Page, mut extra: Value) {
    if page.extra["videoId"] != extra["videoId"] || !extra["detail"].is_object() {
        return;
    }
    if page.extra["partId"] == extra["partId"] {
        for key in ["summary", "summaryError"] {
            if extra.get(key).is_none_or(Value::is_null)
                && let Some(existing) = page.extra.get(key).filter(|v| !v.is_null())
            {
                extra[key] = existing.clone();
            }
        }
    }
    // Preserve optimistic/committed user interaction mutations made while supplement was in flight.
    if yes(&page.extra["_relationDirty"]) {
        let mut merged = page.extra["detail"]["relation"].clone();
        if let (Some(dst), Some(src)) = (
            merged.as_object_mut(),
            extra["detail"]["relation"].as_object(),
        ) {
            for (k, v) in src {
                dst.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        extra["detail"]["relation"] = merged;
        extra["_relationDirty"] = json!(true);
        if page.extra["watchLater"].is_boolean() {
            extra["watchLater"] = page.extra["watchLater"].clone();
        }
        if page.extra["favorite"].is_boolean() {
            extra["favorite"] = page.extra["favorite"].clone();
        }
        if page.extra["detail"]["stats"].is_object() {
            extra["detail"]["stats"] = page.extra["detail"]["stats"].clone();
        }
    } else if extra["detail"]["relation"].is_object() {
        let rel = &extra["detail"]["relation"];
        let favorite = yes(&extra["favorite"]) || yes(&rel["favorited"]);
        let liked = yes(&rel["liked"]);
        let following = yes(&rel["following"]);
        let coined = num(&rel["coined"]);
        let bvid = s(&extra["detail"]["bvid"]).if_empty(s(&extra["videoId"]));
        for block in &mut page.blocks {
            match block {
                Block::Row { buttons, .. } => {
                    for button in buttons {
                        if let Action::Run("video.interact", p) = &mut button.action
                            && matches!(s(&p["action"]), "follow" | "unfollow")
                        {
                            button.label = if following { "已关注" } else { "关注" }.into();
                            button.active = following;
                            p["action"] = json!(if following { "unfollow" } else { "follow" });
                        }
                    }
                }
                Block::Buttons(buttons) => {
                    for button in buttons.iter_mut() {
                        if let Action::Run("video.interact", p) = &mut button.action
                            && matches!(s(&p["action"]), "like" | "unlike")
                        {
                            let label = if liked { "已赞" } else { "点赞" };
                            button.label = format!(
                                "{label} {}",
                                count(&extra["detail"]["stats"]["like"])
                            );
                            button.active = liked;
                            p["action"] = json!(if liked { "unlike" } else { "like" });
                        } else if let Action::Go(r) = &button.action
                            && r.name == "favorites"
                            && s(&r.params["pick"]) == bvid
                        {
                            button.active = favorite;
                        }
                    }
                    if coined >= 2 {
                        for button in buttons.iter_mut() {
                            if matches!(&button.action, Action::Confirm(_, a) if matches!(a.as_ref(), Action::Run("video.interact", p) if s(&p["action"]) == "coin"))
                            {
                                button.label = "已投 2 枚硬币".into();
                                button.action = Action::None;
                                button.active = true;
                            }
                        }
                        buttons.retain(|button| {
                            !matches!(&button.action, Action::Confirm(_, a) if matches!(a.as_ref(), Action::Run("video.interact", p) if s(&p["action"]) == "triple"))
                        });
                    }
                }
                _ => {}
            }
        }
    }
    // Preserve a cloud resume decision already finalized by the playback resolver.
    if yes(&page.extra["progressChecked"]) {
        extra["progressChecked"] = json!(true);
        extra["cloudResumePending"] = json!(false);
        extra["partId"] = page.extra["partId"].clone();
        extra["startMs"] = page.extra["startMs"].clone();
        if page.extra["cloudProgress"].is_object() {
            extra["cloudProgress"] = page.extra["cloudProgress"].clone();
        }
        if page.extra["cloudProgressError"].is_string() {
            extra["cloudProgressError"] = page.extra["cloudProgressError"].clone();
        }
    }
    if yes(&extra["autoResume"]) && num(&extra["startMs"]) > 0 && !yes(&page.extra["progressChecked"]) {
        for block in &mut page.blocks {
            match block {
                Block::Hero(Card {
                    action:
                        Action::Play {
                            part_id, start_ms, ..
                        },
                    ..
                }) => {
                    *part_id = s(&extra["partId"]).to_owned();
                    *start_ms = num(&extra["startMs"]);
                }
                Block::Buttons(buttons) => {
                    for button in buttons.iter_mut() {
                        if let Action::Replace(r) = &button.action
                            && r.name == "detail"
                            && num(&r.params["partId"]) > 0
                            && r.params["startMs"] == 0
                        {
                            button.active = r.params["partId"] == extra["partId"];
                        }
                    }
                }
                _ => {}
            }
        }
    }
    page.extra = extra;
}

/// Outcome of resolving `video.cloudProgress` in parallel with `media.resolve`.
#[derive(Clone, Debug)]
pub struct CloudResumeResolved {
    pub video_id: String,
    pub part_id: String,
    pub start_ms: u64,
    pub part_changed: bool,
    pub cloud_progress: Value,
    pub error: Option<String>,
}

/// Build the compact cloud-resume descriptor passed to the playback resolver
/// when `detail()` defers `video.cloudProgress` to run alongside `playurl`.
pub fn build_cloud_resume_payload(extra: &Value) -> Value {
    let data = &extra["detail"];
    let bvid = s(&data["bvid"]).if_empty(s(&extra["videoId"]));
    let parts: Vec<Value> = items(&data["parts"])
        .iter()
        .map(|part| json!({"id": part["id"], "durationMs": part["durationMs"]}))
        .collect();
    let default_part_id = parts
        .first()
        .map(|part| part["id"].clone())
        .unwrap_or_else(|| extra["partId"].clone());
    json!({
        "videoId": extra["videoId"],
        "bvid": bvid,
        "aid": data["aid"],
        "defaultPartId": default_part_id,
        "durationMs": data["durationMs"],
        "parts": parts,
        "local": extra["resume"],
        "auth": extra["auth"],
        "settings": {
            "resumePlayback": extra["settings"]["resumePlayback"],
            "syncCloudHistory": extra["settings"]["syncCloudHistory"],
        }
    })
}

fn evaluate_cloud_resume(
    cfg: &Value,
    initial_part_id: &str,
    initial_start_ms: u64,
    cloud: &Value,
    error: Option<String>,
) -> CloudResumeResolved {
    let detail_stub = json!({
        "parts": cfg["parts"],
        "durationMs": cfg["durationMs"],
        "pgc": Value::Null,
    });
    let parts = items(&cfg["parts"]);
    let (target_part_id, raw_start_ms) = if let Some((idx, ms)) = resume_candidate(
        &detail_stub,
        &cfg["local"],
        &cfg["auth"],
        &cfg["settings"],
        cloud,
    ) {
        let part = parts.get(idx);
        let pid = part
            .map(|p| s(&p["id"]).to_owned())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| initial_part_id.to_owned());
        let dur = part.map_or(0, |p| num(&p["durationMs"]));
        let clamped = if dur > 0 && ms >= dur { 0 } else { ms };
        (pid, clamped)
    } else {
        (initial_part_id.to_owned(), initial_start_ms)
    };
    CloudResumeResolved {
        video_id: s(&cfg["videoId"]).to_owned(),
        part_changed: !target_part_id.is_empty() && target_part_id != initial_part_id,
        part_id: target_part_id,
        start_ms: raw_start_ms,
        cloud_progress: cloud.clone(),
        error,
    }
}

/// Resolves `media.resolve` and, when `payload["cloudResume"]` is present,
/// concurrently resolves `video.cloudProgress` (bounded at 1500ms) so cloud
/// resume adds zero serial wait to the critical path while preserving exact
/// first-frame seek & multi-part cross-part resume.
pub async fn resolve_media_with_cloud_resume(
    host: &Host,
    payload: &mut Value,
) -> (Result<Value>, Option<CloudResumeResolved>) {
    let cloud_cfg = payload
        .as_object_mut()
        .and_then(|obj| obj.remove("cloudResume"))
        .filter(Value::is_object);

    let dispatch_media = |req: Value| async move {
        tokio::time::timeout(
            std::time::Duration::from_secs(45),
            host.dispatch("media.resolve", req),
        )
        .await
        .map_err(|_| "播放地址请求超时，请重试".to_owned())
        .and_then(|res| res.map_err(|e| e.to_string()))
    };

    let Some(cfg) = cloud_cfg else {
        return (dispatch_media(payload.clone()).await, None);
    };

    let initial_part_id = s(&payload["partId"]).to_owned();
    let initial_start_ms = payload["startMs"].as_u64().unwrap_or_default();
    let cloud_query = json!({
        "videoId": cfg["bvid"],
        "partId": cfg["defaultPartId"],
        "aid": cfg["aid"],
    });
    let cloud_fut = async {
        match tokio::time::timeout(
            std::time::Duration::from_millis(1500),
            host.dispatch("video.cloudProgress", cloud_query),
        )
        .await
        {
            Ok(Ok(val)) => (val["progress"].clone(), None),
            Ok(Err(err)) => (Value::Null, Some(err.to_string())),
            Err(_) => (Value::Null, Some("加载超时，请重试".to_owned())),
        }
    };

    // Guard to release an already-resolved source if this future is cancelled mid-flight.
    struct LeaseGuard {
        host: Host,
        source_id: Option<String>,
    }
    impl Drop for LeaseGuard {
        fn drop(&mut self) {
            if let Some(sid) = self.source_id.take()
                && !sid.is_empty()
            {
                let host = self.host.clone();
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        let _ = host.dispatch("media.release", json!({"sourceId": sid})).await;
                    });
                }
            }
        }
    }

    let is_multi_part = items(&cfg["parts"]).len() > 1;
    if !is_multi_part {
        let media_fut = dispatch_media(payload.clone());
        let (media_res, (cloud_val, cloud_err)) = tokio::join!(media_fut, cloud_fut);
        let outcome = evaluate_cloud_resume(
            &cfg,
            &initial_part_id,
            initial_start_ms,
            &cloud_val,
            cloud_err,
        );
        payload["startMs"] = json!(outcome.start_ms);
        return (media_res, Some(outcome));
    }

    // Multi-part video: race cloudProgress against initial media.resolve so a
    // cross-part cloud checkpoint can cancel P1 immediately instead of waiting.
    let media_fut = dispatch_media(payload.clone());
    tokio::pin!(media_fut);
    tokio::pin!(cloud_fut);
    let mut media_res: Option<Result<Value>> = None;
    let mut cloud_done: Option<(Value, Option<String>)> = None;

    tokio::select! {
        biased;
        c = &mut cloud_fut => {
            cloud_done = Some(c);
        }
        m = &mut media_fut => {
            media_res = Some(m);
        }
    }

    let (cloud_val, cloud_err) = match cloud_done {
        Some(c) => c,
        None => {
            let mut guard = LeaseGuard {
                host: host.clone(),
                source_id: media_res
                    .as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .and_then(|v| v["sourceId"].as_str())
                    .map(str::to_owned),
            };
            let c = cloud_fut.await;
            guard.source_id = None;
            c
        }
    };
    let outcome = evaluate_cloud_resume(
        &cfg,
        &initial_part_id,
        initial_start_ms,
        &cloud_val,
        cloud_err,
    );
    payload["partId"] = json!(outcome.part_id);
    payload["startMs"] = json!(outcome.start_ms);

    if outcome.part_changed {
        // Release P1 if it already completed; if still in flight, dropping media_fut cancels it.
        if let Some(Ok(ref old_info)) = media_res
            && let Some(sid) = old_info["sourceId"].as_str().filter(|s| !s.is_empty())
        {
            let _ = host
                .dispatch("media.release", json!({"sourceId": sid}))
                .await;
        }
        let target_res = dispatch_media(payload.clone()).await;
        (target_res, Some(outcome))
    } else {
        let final_res = match media_res {
            Some(res) => res,
            None => media_fut.await,
        };
        (final_res, Some(outcome))
    }
}

pub(super) async fn panel(host: &Host, method: &str, payload: &Value, enabled: bool) -> Result<Option<Value>> {
    if !enabled {
        return Ok(None);
    }
    if method == "comments.list" {
        return read_discussion(host, method, payload).await.map(Some);
    }
    let timeout_ms = if method == "video.cloudProgress" {
        1500
    } else {
        10000
    };
    let request = call(host, method, payload.clone());
    tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), request)
        .await
        .map_err(|_| "加载超时，请重试".to_owned())?
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_append_preserves_pinned_and_consumes_each_cursor_once() {
        let mut extra = json!({"comments":{
            "oidStr":"1029384756192837466","replyType":1,"pinned":{"rpid":10},
            "items":[{"rpid":11,"message":"earlier","repliesPreview":[{"memberMid":"8"}]},{"rpid":12,"repliesPreview":[]}],
            "next":0,"nextOffset":"opaque","isEnd":false
        }});
        let page = json!({
            "oidStr":"1029384756192837466","replyType":1,
            "pinned":null,"items":[{"rpid":10},{"rpid":"11"},{"rpid":13,"repliesPreview":[]},{"rpid":13,"repliesPreview":[]},{"rpid":14,"memberMid":8}],
            "total":100,"next":0,"nextOffset":"opaque-2","isEnd":false
        });
        let mut blocked = Blocklist::default();
        blocked.creators.insert(8);
        set_watch_comments(&mut extra, Ok(Some(page.clone())), true, &blocked);
        let comments = &extra["comments"];
        assert_eq!(comments["pinned"]["rpid"], 10);
        assert_eq!(
            comments["items"],
            json!([
                {"rpid":11,"message":"earlier","repliesPreview":[]},{"rpid":12,"repliesPreview":[]},{"rpid":13,"repliesPreview":[]}
            ])
        );
        assert_eq!(comments["total"], 100);
        assert_eq!(comments["nextOffset"], "opaque-2");
        assert!(extra["commentsMoreError"].is_null());
        set_watch_comments(&mut extra, Ok(Some(page)), true, &blocked);
        assert!(extra["commentsMoreError"].is_string());
        assert_eq!(items(&extra["comments"]["items"]).len(), 3);
    }

    #[test]
    fn watch_append_error_keeps_prior_rows_but_new_target_and_reset_do_not() {
        let mut extra = json!({"comments":{
            "oidStr":"123","replyType":1,"items":[{"rpid":3,"repliesPreview":[]}],"next":2,"nextOffset":"retry-this","isEnd":false
        }});
        let blocked = Blocklist::default();
        let before = extra["comments"].clone();
        set_watch_comments(&mut extra, Err("timeout".into()), true, &blocked);
        assert_eq!(extra["comments"], before);
        assert_eq!(extra["commentsMoreError"], "timeout");
        assert!(extra["commentsError"].is_null());
        let other = json!({"oidStr":"456","replyType":1,"items":[{"rpid":7,"repliesPreview":[]}],"isEnd":true});
        set_watch_comments(&mut extra, Ok(Some(other.clone())), true, &blocked);
        assert_eq!(extra["comments"], other);
        assert!(extra["commentsMoreError"].is_null());
        set_watch_comments(&mut extra, Err("offline".into()), false, &blocked);
        assert!(extra["comments"].is_null());
        assert_eq!(extra["commentsError"], "offline");
        set_watch_comments(&mut extra, Ok(None), false, &blocked);
        assert!(extra["commentsError"].is_null());
    }
}

#[cfg(test)]
mod continuation_tests {
    use super::*;
    #[test]
    fn a_repeated_offset_is_detected_even_if_the_counter_advances() {
        let data = |next, offset: &str| json!({"oidStr":"17","replyType":1,"next":next,"nextOffset":offset,"isEnd":false,"items":[{"rpid":next}]});
        let mut extra = json!({"comments":data(1,"a")});
        let blocked = Blocklist::default();
        set_watch_comments(&mut extra, Ok(Some(data(2, "b"))), true, &blocked);
        set_watch_comments(&mut extra, Ok(Some(data(3, "a"))), true, &blocked);
        assert!(extra["commentsMoreError"].is_string());
        assert_eq!(extra["comments"]["nextOffset"], "b");
        set_watch_comments(&mut extra, Ok(Some(data(4, "c"))), true, &blocked);
        assert!(extra["commentsMoreError"].is_null());
        assert_eq!(extra["comments"]["nextOffset"], "c");
    }

    #[test]
    fn apply_detail_supplement_preserves_summary_for_same_part() {
        let mut page = Page {
            extra: json!({
                "videoId": "BV1TEST",
                "detail": {},
                "partId": "1001",
                "summary": {"summary": "AI 总结内容"},
                "comments": {"items": [{"rpid": 1}]},
                "related": [{"videoId": "BV2"}]
            }),
            ..Default::default()
        };
        let supplement = json!({
            "videoId": "BV1TEST",
            "detail": {},
            "partId": "1001",
            "comments": {"items": [{"rpid": 2}]},
            "related": [{"videoId": "BV2"}]
        });
        apply_detail_supplement(&mut page, supplement);
        assert_eq!(page.extra["summary"]["summary"], "AI 总结内容");
        assert_eq!(page.extra["comments"]["items"][0]["rpid"], 2);

        // Switching to a different part does not leak the old part's summary.
        let other_part = json!({
            "videoId": "BV1TEST",
            "detail": {},
            "partId": "1002",
            "comments": {"items": [{"rpid": 3}]}
        });
        apply_detail_supplement(&mut page, other_part);
        assert!(page.extra["summary"].is_null());
    }
}
