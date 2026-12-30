use super::*;

use crate::bindings::Program;

pub(crate) enum DetailEvent {
    Fetched(Result<Detail>),
    Panel(SummaryResult),
}

pub(crate) struct Detail {
    route: Route,
    pub(super) data: Value,
    core: Value,
    pub(super) previous: Value,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Selection {
    video_id: String,
    selected: usize,
    start_ms: String,
    auto_resume: bool,
    progress_checked: bool,
    cloud: Value,
    panel_cloud: bool,
    #[serde(default)]
    summary: bool,
}

pub(crate) async fn fetch_detail(host: &Host, route: &Route) -> Result<Detail> {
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
    let data = detail.map_err(|_| "读取视频详情失败，请重试")?;
    let mut core = core.map_err(|_| "读取播放设置失败，请重试")?;
    let bvid = s(&data["bvid"]).if_empty(requested_id);
    let ep = num(&data["pgc"]["epId"]);
    let history = match history {
        Ok(history) => history,
        Err(_) => {
            eprintln!("读取本地播放历史失败");
            Value::Null
        }
    };
    // Filter by aliases before handing the request to the owner thread. Do
    // not retain proxy URLs or unrelated history rows in the detail event.
    let episode = (ep > 0).then(|| format!("ep{ep}"));
    let matched = items(&history["items"]).iter().find(|item| {
        let id = s(&item["videoId"]);
        id == requested_id || id == bvid || episode.as_deref() == Some(id)
    });
    let previous = matched.map(|row| {
        json!({"partId": row["partId"], "positionMs":row["positionMs"], "watchedAt":row["watchedAt"]})
    }).unwrap_or_default();
    let favorite = contains_video(&core["favorites"], bvid);
    Ok(Detail {
        route: route.clone(),
        data,
        core: json!({"favorite":favorite,"auth":core["auth"].take(),"settings":core["settings"].take()}),
        previous,
    })
}

fn decimal(value: &Value) -> String {
    num(value).to_string()
}

impl Detail {
    fn input(&self) -> Result<Value> {
        let data = &self.data;
        let p = &self.route.params;
        let bvid = s(&data["bvid"]).if_empty(s(&p["videoId"]));
        if bvid.is_empty()
            || bvid.len() > 128
            || !bvid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("视频编号无效".into());
        }
        let parts = items(&data["parts"])
            .iter()
            .map(
                |part| json!({"id":decimal(&part["id"]),"durationMs":decimal(&part["durationMs"])}),
            )
            .collect::<Vec<_>>();
        if parts.is_empty() {
            return Err("这个视频暂无可播放的分 P".into());
        }
        let pgc = &data["pgc"];
        let local = &self.previous;
        Ok(json!({
            "kind":"detail","tab":token(&p["tab"]),"bvid":bvid,"parts":parts,
            "durationMs":decimal(&data["durationMs"]),"offline":yes(&data["offline"]),
            "pgc":pgc.is_object().then(||json!({
                "epId":decimal(&pgc["epId"]),"lastEpId":decimal(&pgc["lastEpId"]),
                "lastTimeMs":decimal(&pgc["lastTimeMs"]),"lastFinished":yes(&pgc["lastFinished"])
            })),
            "local":local.is_object().then(||json!({
                "partId":decimal(&local["partId"]),"positionMs":decimal(&local["positionMs"]),
                "watchedAt":decimal(&local["watchedAt"])
            })),
            "partId":decimal(&p["partId"]),"partNumber":decimal(&p["partNumber"]),
            "startMs":(!p["startMs"].is_null()).then(||decimal(&p["startMs"])),
            "authenticated":self.core["auth"]["status"]=="authenticated",
            "syncCloudHistory":self.core["settings"]["syncCloudHistory"].as_bool(),
            "resumePlayback":self.core["settings"]["resumePlayback"].as_bool(),
            "nowMs":crate::media::now_ms().to_string()
        }))
    }

    pub(crate) fn present(self, program: &Program) -> Result<Page> {
        let Selection {
            video_id: playback_id,
            selected,
            start_ms,
            auto_resume,
            progress_checked,
            mut cloud,
            panel_cloud,
            summary,
        } = program
            .startup::<Selection>(&self.input()?)
            .map_err(|_| "无法计算起播位置，请重试")?;
        if cloud.is_object() {
            use std::sync::atomic::{AtomicU64, Ordering};
            static REQUEST: AtomicU64 = AtomicU64::new(1);
            cloud["requestId"] = json!(REQUEST.fetch_add(1, Ordering::Relaxed));
        }
        let start_ms = start_ms.parse::<u64>().map_err(|_| "播放起点无效")?;
        let Self {
            route,
            data,
            core,
            previous,
        } = self;
        let route = &route;
        let p = &route.params;
        let settings = &core["settings"];
        let pgc = &data["pgc"];
        let parts = items(&data["parts"]);
        let part = parts.get(selected).ok_or("这个视频暂无可播放的分 P")?;
        let part_id = s(&part["id"]);
        let duration_ms = num(&part["durationMs"]);
        let mut out = page(if pgc.is_object() {
            "剧集详情"
        } else {
            "视频详情"
        });
        let favorite = yes(&core["favorite"]);
        let keep_supplement = yes(&p["_keepSupplement"]);
        let relation_loaded = data["relation"].is_object()
            || yes(&data["offline"])
            || core["auth"]["status"] != "authenticated"
            || pgc.is_object();
        out.extra = json!({
            "detail":data,"videoId":playback_id,"partId":part_id,"startMs":start_ms,"auth":core["auth"],
            "settings":settings, "resume":previous, "autoResume":auto_resume, "favorite":favorite,
            "cloudProgress":Value::Null,"progressChecked":progress_checked,
            "cloudResumePending":cloud.is_object(),"_cloudPlan":cloud,"_panelCloud":panel_cloud,
            "relationLoaded":relation_loaded,"_summaryRequested":summary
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

        Ok(out)
    }
}

// Related clips, chapters and tags share the ordinary supplementary request.
// Summary alone can be opened on demand before that request completes.
pub(crate) struct PanelRequest {
    target: Value,
    video: Value,
    part: Value,
}
pub(crate) struct SummaryResult {
    video: Value,
    part: Value,
    result: Result<Value>,
}
impl DetailEvent {
    pub(crate) fn panel_request(page: &Page) -> Option<PanelRequest> {
        let extra = &page.extra;
        if extra["_summaryRequested"] != true {
            return None;
        }
        let data = &extra["detail"];
        let bvid = s(&data["bvid"]).if_empty(s(&extra["videoId"]));
        Some(PanelRequest {
            target: json!({"videoId":bvid,"aid":data["aid"],"partId":extra["partId"],"upMid":data["authorId"]}),
            video: extra["videoId"].clone(),
            part: extra["partId"].clone(),
        })
    }
    pub(crate) fn merge_panel(page: &mut Page, panel: SummaryResult) -> bool {
        if page.extra["videoId"] != panel.video
            || page.extra["partId"] != panel.part
            || page.extra["_summaryRequested"] != true
        {
            return false;
        }
        page.extra["_summaryRequested"] = json!(false);
        let (summary, error) = match panel.result {
            Ok(summary) => (summary, Value::Null),
            Err(e) => (Value::Null, Value::String(e)),
        };
        page.extra["summary"] = summary;
        page.extra["summaryError"] = error;
        true
    }
}
pub(crate) async fn detail_panel(host: &Host, request: PanelRequest) -> SummaryResult {
    let result = call(host, "video.aiSummary", request.target).await;
    SummaryResult {
        video: request.video,
        part: request.part,
        result,
    }
}

fn contains_video(folder: &Value, bvid: &str) -> bool {
    items(&folder["videoIds"]).iter().any(|id| id == bvid)
        || items(&folder["children"])
            .iter()
            .any(|child| contains_video(child, bvid))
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
pub async fn detail_supplement(
    host: &Host,
    route: &Route,
    extra: &Value,
    query: CommentQuery,
) -> Result<Value> {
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
    let append = query.append;
    let sort_changed = query.changed;
    result["commentSort"] = json!(query.sort);
    // Autoplay has a single reader: the playback lease. Only manual
    // resume prompts need their own panel read.
    let cloud = yes(&extra["_panelCloud"]);
    let can_interact = data["pgc"]["canInteract"] != false;
    let comment_request = query.panel(host, p, payload.clone());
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
    result["_chaptersPartId"] = result["partId"].clone();
    Ok(result)
}

/// Merge the optional panels for this navigation generation. Playback
/// commits independently, including when the user already changed parts.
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
    }
    // A summary may have completed since the supplemental read started.
    extra["_summaryRequested"] = page.extra["_summaryRequested"].clone();
    // A supplement started before a cross-part decision may still carry
    // useful comments and relations, never its old chapters or start point.
    if yes(&page.extra["progressChecked"]) {
        if page.extra["partId"] != extra["partId"] {
            for key in [
                "chapters",
                "chaptersError",
                "_chaptersPartId",
                "summary",
                "summaryError",
            ] {
                extra[key] = page.extra[key].clone();
            }
        }
        for key in ["partId", "startMs", "cloudProgress", "cloudProgressError"] {
            extra[key] = page.extra[key].clone();
        }
        extra["progressChecked"] = json!(true);
        extra["cloudResumePending"] = json!(false);
        extra["_cloudPlan"] = Value::Null;
    }
    page.extra = extra;
}

/// Attach the native query identifier only after the script selected a plan.
pub(crate) fn build_cloud_resume_payload(extra: &Value) -> Value {
    let mut plan = extra["_cloudPlan"].clone();
    if plan.is_object() {
        plan["aid"] = extra["detail"]["aid"].clone();
    }
    plan
}

pub(super) async fn panel(
    host: &Host,
    method: &str,
    payload: &Value,
    enabled: bool,
) -> Result<Option<Value>> {
    if !enabled {
        return Ok(None);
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
    fn startup_projection_preserves_large_numbers_and_excludes_private_fields() {
        let mut data = Detail {
            route: Route::new(
                "detail",
                json!({"videoId":"BVtest","tile":{"cover":"private"},"startMs":0}),
            ),
            core: json!({"auth":{"status":"authenticated","user":{"id":1},"session":"private"},
                "settings":{"path":"private","resumePlayback":true}}),
            data: json!({"bvid":"BVtest","coverResourceId":"private","aid":u64::MAX,
                "parts":[{"id":u64::MAX.to_string(),"durationMs":u64::MAX,"url":"private"}]}),
            previous: json!({"title":"private","positionMs":u64::MAX,"partId":u64::MAX,"watchedAt":1}),
        };
        let input = data.input().unwrap();
        assert_eq!(input["startMs"], "0");
        assert_eq!(input["parts"][0]["id"], u64::MAX.to_string());
        assert_eq!(input["parts"][0]["durationMs"], u64::MAX.to_string());
        assert_eq!(input["local"]["positionMs"], u64::MAX.to_string());
        assert!(!input.to_string().contains("private"));
        data.data["bvid"] = json!("https://private.invalid/");
        assert!(data.input().is_err());
    }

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
