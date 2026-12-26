//! Offline records are unique by (videoId, partId), independent of mode or quality.
//! Re-read the host before submitting. The drawer snapshot is for display only.
use crate::model::{Host, Result, call};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

pub(crate) const BATCH_LIMIT: usize = 30;
const UNKNOWN: &str = "无法确认缓存状态，请重试";
const MISSING_PART: &str = "无法确认视频或分 P，请刷新详情后重试";

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default().trim()
}

fn id(value: &Value) -> String {
    value
        .as_u64()
        .map_or_else(|| text(value).to_owned(), |v| v.to_string())
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn key(video: &str, part: &str) -> Result<String> {
    // The host otherwise resolves an empty part to the first CID *after* preflight.
    if [video, part]
        .iter()
        .any(|v| v.is_empty() || *v == "0" || v.contains(':'))
    {
        return Err(MISSING_PART.into());
    }
    Ok(format!("{video}::{part}"))
}

fn record_key(record: &Value) -> Result<String> {
    key(&id(&record["videoId"]), &id(&record["partId"]))
}

#[derive(Clone, Copy)]
struct Record<'a> {
    status: &'static str,
    raw: &'a str,
    mode: &'a str,
}

impl Record<'_> {
    const NONE: Self = Self {
        status: "none",
        raw: "",
        mode: "",
    };
}

fn index(snapshot: &Value) -> Result<HashMap<String, Record<'_>>> {
    let mut records = HashMap::new();
    for item in snapshot["items"].as_array().ok_or(UNKNOWN)? {
        let key = record_key(item).map_err(|_| UNKNOWN)?;
        let raw = item["status"].as_str().ok_or(UNKNOWN)?;
        let mode = item["mode"].as_str().unwrap_or_default();
        let status = match raw {
            "completed" => "completed",
            "queued" | "downloading" | "paused" => "active",
            "failed" if matches!(mode, "video" | "audio") => "failed",
            _ => return Err(UNKNOWN.into()),
        };
        if records.insert(key, Record { status, raw, mode }).is_some() {
            return Err(UNKNOWN.into());
        }
    }
    Ok(records)
}

fn allowed(status: &str, existing_mode: &str, mode: &str) -> bool {
    matches!(mode, "audio" | "video")
        && (status == "none" || (status == "failed" && existing_mode == mode))
}

pub(crate) fn selectable(item: &Value, mode: &str) -> bool {
    allowed(text(&item["status"]), text(&item["existingMode"]), mode)
}

fn episode_id(episode: &Value) -> String {
    if episode["isPgc"] == true
        && let Some(ep) = id(&episode["epId"]).parse::<u64>().ok().filter(|n| *n > 0)
    {
        format!("ep{ep}")
    } else {
        id(&episode["videoId"])
    }
}

fn part_id(part: &Value) -> String {
    id(part.get("partId").unwrap_or(&part["id"]))
}

// Use the same identities as catalog/video: an ep ID for PGC, the BV for UGC.
fn targets(input: &Value) -> Result<Vec<Value>> {
    let detail = input.get("detail").unwrap_or(input);
    let session = input
        .get("session")
        .filter(|v| v.is_object())
        .unwrap_or(input);
    let parts = list(&detail["parts"]);
    let mut video = id(&session["videoId"]);
    let canonical = if let Some(ep) = detail["pgc"]["epId"].as_u64().filter(|n| *n > 0) {
        format!("ep{ep}")
    } else {
        ["bvid", "videoId", "id"]
            .iter()
            .map(|k| id(&detail[*k]))
            .find(|s| !s.is_empty())
            .unwrap_or_default()
    };
    if video.is_empty() {
        video = canonical;
    } else if !canonical.is_empty() && video != canonical {
        return Err(MISSING_PART.into());
    }
    let mut current = id(&session["partId"]);
    if current.is_empty() {
        current = parts
            .first()
            .map(part_id)
            .unwrap_or_else(|| id(&detail["partId"]));
    }
    let cover = detail.get("coverResourceId").unwrap_or(&detail["coverId"]);
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    if parts.len() <= 1 {
        let sections = list(&detail["season"]["sections"]);
        let active = sections.iter().find(|s| {
            let episodes = list(&s["episodes"]);
            episodes.len() > 1
                && episodes.iter().any(|ep| {
                    (ep["isPgc"] == true || video.starts_with("ep")) && episode_id(ep) == video
                })
        });
        let sections = active.map_or(sections, std::slice::from_ref);
        for ep in sections.iter().flat_map(|s| list(&s["episodes"])) {
            let vid = episode_id(ep);
            let pid = id(&ep["partId"]);
            let k = key(&vid, &pid)?;
            if !seen.insert(k.clone()) {
                continue;
            }
            let mut title = text(&ep["title"]).to_owned();
            if title.is_empty() {
                title = format!("第 {} 集", items.len() + 1);
            }
            let poster = ep
                .get("coverResourceId")
                .or_else(|| ep.get("coverId"))
                .filter(|v| !text(v).is_empty())
                .unwrap_or(cover);
            items.push(json!({
                "key":k, "videoId":vid, "partId":pid, "title":title, "partTitle":title,
                "displayTitle":title, "coverUrl":poster, "durationMs":ep["durationMs"],
                "aid":ep["aid"], "creator":detail["creator"], "authorId":detail["authorId"],
                "isCurrent":vid==video && (current.is_empty() || current==pid)
            }));
        }
        if items.len() > 1 {
            return Ok(items);
        }
        items.clear();
        seen.clear();
    }

    // A single video still needs a checked target for both download buttons.
    let single = [json!({"id":current, "durationMs":detail["durationMs"]})];
    let parts = if parts.is_empty() { &single[..] } else { parts };
    for (i, part) in parts.iter().enumerate() {
        let pid = part_id(part);
        let k = key(&video, &pid)?;
        if !seen.insert(k.clone()) {
            continue;
        }
        let prefix = format!("P{}", i + 1);
        let label = text(part.get("label").unwrap_or(&part["title"]));
        let name = if label.is_empty() { &prefix } else { label };
        let display = if name.to_ascii_uppercase().starts_with(&prefix) {
            name.to_owned()
        } else {
            format!("{prefix} · {name}")
        };
        items.push(json!({
            "key":k, "videoId":video, "partId":pid, "isCurrent":pid==current,
            "title":detail["title"], "partTitle":name, "displayTitle":display,
            "durationMs":part["durationMs"], "coverUrl":cover, "creator":detail["creator"],
            "authorId":detail["authorId"], "aid":detail["aid"]
        }));
    }
    Ok(items)
}

fn checked_targets(detail: &Value, snapshot: &Value) -> Result<Value> {
    let records = index(snapshot)?;
    let mut items = targets(detail)?;
    if items
        .iter()
        .filter(|item| item["isCurrent"] == true)
        .count()
        != 1
    {
        return Err(MISSING_PART.into());
    }
    for item in &mut items {
        let record = records
            .get(text(&item["key"]))
            .copied()
            .unwrap_or(Record::NONE);
        item["status"] = record.status.into();
        item["recordStatus"] = record.raw.into();
        item["existingMode"] = record.mode.into();
    }
    Ok(Value::Array(items))
}

/// Pass the page's {detail, videoId, partId} with the current playback IDs.
/// A raw video.getDetail DTO also works when no explicit selection is available.
pub async fn candidates(host: &Host, detail: Value) -> Result<Value> {
    let snapshot = call(host, "downloads.list", json!({}))
        .await
        .map_err(|e| format!("{UNKNOWN}（{e}）"))?;
    checked_targets(&detail, &snapshot)
}

fn selection(mut payload: Value) -> Result<Vec<(String, Value)>> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for target in payload
        .get_mut("items")
        .and_then(Value::as_array_mut)
        .ok_or("请选择要缓存的分集")?
    {
        let video = id(&target["videoId"]);
        let part = id(&target["partId"]);
        let k = key(&video, &part)?;
        if !matches!(target["mode"].as_str(), Some("audio" | "video")) {
            return Err("无法确认缓存模式，请重新选择".into());
        }
        if seen.insert(k.clone()) {
            target["videoId"] = video.into();
            target["partId"] = part.into();
            items.push((k, target.take()));
        }
    }
    if items.is_empty() {
        return Err("请选择要缓存的分集".into());
    }
    Ok(items)
}

#[derive(Default)]
struct Summary {
    added: usize,
    retried: usize,
    skipped: usize,
    failed: usize,
}

impl Summary {
    fn confirm(&mut self, saved: &Value, key: &str, mode: &str, retry: bool) -> Result<()> {
        if record_key(saved).as_deref() != Ok(key) {
            return Err(self.error(UNKNOWN));
        }
        match saved["status"].as_str() {
            Some("queued") if saved["mode"] == mode => {
                // A new host record always starts at zero with equal timestamps.
                let (Some(bytes), Some(created), Some(updated)) = (
                    saved["downloadedBytes"].as_u64(),
                    saved["createdAt"].as_u64(),
                    saved["updatedAt"].as_u64(),
                ) else {
                    return Err(self.error(UNKNOWN));
                };
                if retry {
                    self.retried += 1;
                } else if bytes > 0 || created != updated {
                    self.skipped += 1;
                } else {
                    self.added += 1;
                }
            }
            // The host can return an existing record unchanged.
            Some("completed" | "downloading" | "paused") => self.skipped += 1,
            _ => return Err(self.error(UNKNOWN)),
        }
        Ok(())
    }

    fn message(&self) -> String {
        [
            ("新增", self.added),
            ("重试", self.retried),
            ("跳过", self.skipped),
            ("失败", self.failed),
        ]
        .into_iter()
        .filter(|&(_, n)| n > 0)
        .map(|(label, n)| format!("{label} {n} 项"))
        .collect::<Vec<_>>()
        .join("，")
    }

    fn error(&self, reason: &str) -> String {
        let message = self.message();
        if message.is_empty() {
            reason.to_owned()
        } else {
            format!("{message}。{reason}")
        }
    }
}

async fn submit<F, Fut>(payload: Value, mut dispatch: F) -> Result<String>
where
    F: FnMut(&'static str, Value) -> Fut,
    Fut: Future<Output = Result<Value>>,
{
    let mut items = selection(payload)?.into_iter();
    let mut summary = Summary::default();
    let mut failure = None;
    for attempt in 0..BATCH_LIMIT {
        if items.len() == 0 {
            break;
        }
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        // Do not reuse a snapshot across a start or the delay between starts.
        let snapshot = dispatch("downloads.list", json!({}))
            .await
            .map_err(|e| summary.error(&format!("{UNKNOWN}（{e}）")))?;
        let records = index(&snapshot).map_err(|e| summary.error(&e))?;
        let Some((k, target)) = items.find(|(k, target)| {
            let record = records.get(k).copied().unwrap_or(Record::NONE);
            let ready = allowed(record.status, record.mode, text(&target["mode"]));
            if !ready {
                summary.skipped += 1;
            }
            ready
        }) else {
            break;
        };
        let retry = records.contains_key(&k);
        let mode = text(&target["mode"]).to_owned();
        match dispatch("downloads.start", target).await {
            Ok(saved) => summary.confirm(&saved, &k, &mode, retry)?,
            Err(e) => {
                if e.to_ascii_lowercase().contains("quota")
                    || e.contains("配额")
                    || e.contains("空间不足")
                {
                    return Err(summary.error("存储空间不足，已停止加入缓存队列"));
                }
                summary.failed += 1;
                failure = Some(e);
            }
        }
    }
    summary.skipped += items.len();
    if summary.added + summary.retried == 0 {
        return Err(summary.error(
            failure
                .as_deref()
                .unwrap_or("已有缓存或下载任务，未覆盖原记录"),
        ));
    }
    Ok(summary.message())
}

pub async fn start(host: &Host, payload: Value) -> Result<String> {
    // Prevent two local callers from passing preflight for the same absent key.
    static BATCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = BATCH.try_lock().map_err(|_| "正在加入缓存队列，请稍候")?;
    submit(payload, |method, data| call(host, method, data)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    fn record(part: u64, status: &str, mode: &str) -> Value {
        json!({"videoId":"BV1", "partId":part.to_string(), "status":status, "mode":mode,
            "createdAt":100, "updatedAt":100, "downloadedBytes":0})
    }

    fn request(part: u64, mode: &str) -> Value {
        json!({"videoId":" BV1 ", "partId":part, "mode":mode, "status":"none", "quality":80})
    }

    #[test]
    fn multi_part_uses_current_session_and_joins_by_both_ids() {
        let detail = json!({
            "videoId":"BV1", "partId":"1", "session":{"videoId":"BV1","partId":"3"},
            "detail":{"bvid":"BV1","title":"音乐会","coverResourceId":"cover","creator":"乐团","aid":7,
                "parts":[{"id":1,"title":"序曲"},{"id":"2","title":"p2 第二乐章"},
                    {"id":3,"durationMs":9000},{"id":"4"},{"id":"5"},{"id":"6"}],
                "season":{"sections":[{"episodes":[{"videoId":"other","partId":"9"}]}]}}
        });
        let snapshot = json!({"items":[
            record(1,"completed","video"),record(2,"downloading","audio"),
            {"videoId":"BV2","partId":"3","mode":"video","status":"completed"},
            record(4,"paused","video"),record(5,"queued","audio"),record(6,"failed","video")
        ]});
        let items = checked_targets(&detail, &snapshot).unwrap();
        let items = list(&items);
        assert_eq!(items.len(), 6);
        assert_eq!(items[0]["displayTitle"], "P1 · 序曲");
        assert_eq!(items[1]["displayTitle"], "p2 第二乐章");
        assert_eq!(items[2]["displayTitle"], "P3");
        assert_eq!(items[2]["key"], "BV1::3");
        assert_eq!(items[2]["durationMs"], 9000);
        assert_eq!(items[2]["creator"], "乐团");
        assert_eq!(items[2]["coverUrl"], "cover");
        assert_eq!(items[2]["isCurrent"], true);
        assert_eq!(items[2]["status"], "none");
        assert_eq!(items[3]["recordStatus"], "paused");
        for (mode, expected) in [
            ("audio", vec!["BV1::3"]),
            ("video", vec!["BV1::3", "BV1::6"]),
        ] {
            let keys: Vec<_> = items
                .iter()
                .filter(|v| selectable(v, mode))
                .map(|v| text(&v["key"]))
                .collect();
            assert_eq!(keys, expected);
        }
    }

    #[test]
    fn single_video_has_one_checked_target_even_without_batch_ui() {
        let input = json!({"bvid":"BV1","title":"单集","parts":[{"id":"7","durationMs":5000}]});
        let data =
            checked_targets(&input, &json!({"items":[record(7,"completed","video")]})).unwrap();
        assert_eq!(list(&data).len(), 1);
        assert_eq!(data[0]["status"], "completed");
        assert!(!selectable(&data[0], "audio"));
        assert!(!selectable(&data[0], "video"));
    }

    #[test]
    fn pgc_uses_episode_ids_and_the_active_section_only() {
        let input = json!({"videoId":"ep2","partId":"22","detail":{
            "bvid":"BV2","pgc":{"epId":2},"parts":[{"id":22}],
            "season":{"sections":[
                {"episodes":[{"isPgc":true,"epId":9,"partId":"90"}]},
                {"episodes":[{"isPgc":true,"epId":1,"videoId":"BV1","partId":"11","coverResourceId":"poster"},
                    {"isPgc":true,"epId":2,"videoId":"BV2","partId":22,"title":"第二集"},
                    {"isPgc":true,"epId":2,"videoId":"BV2","partId":"22"}]}
            ]}
        }});
        let data = checked_targets(
            &input,
            &json!({"items":[
                {"videoId":"ep2","partId":22,"mode":"audio","status":"paused"}
            ]}),
        )
        .unwrap();
        assert_eq!(list(&data).len(), 2);
        assert_eq!(data[0]["key"], "ep1::11");
        assert_eq!(data[0]["coverUrl"], "poster");
        assert_eq!(data[1]["isCurrent"], true);
        assert_eq!(data[1]["status"], "active");
    }

    #[test]
    fn ugc_flattens_sections_and_deduplicates_in_order() {
        let ep = json!({"videoId":"BV1","partId":"1","title":"第一集","epId":5});
        let data = checked_targets(
            &json!({"videoId":"BV1","partId":1,"season":{"sections":[
                {"episodes":[ep]}, {"episodes":[ep,{"videoId":"BV2","partId":"1","title":"第二集"}]}
            ]}}),
            &json!({"items":[]}),
        )
        .unwrap();
        assert_eq!(list(&data).len(), 2);
        assert_eq!(data[0]["key"], "BV1::1");
        assert_eq!(data[1]["key"], "BV2::1");
    }

    #[test]
    fn unknown_state_or_mismatched_session_never_becomes_selectable() {
        let input = json!({"videoId":"BV1","partId":"1"});
        for bad in [
            json!({}),
            json!({"items":null}),
            json!({"items":[{}]}),
            json!({"items":[record(1,"new-state","video")]}),
            json!({"items":[record(1,"failed","")]}),
            json!({"items":[record(1,"completed","video"),record(1,"failed","video")]}),
        ] {
            assert!(checked_targets(&input, &bad).is_err());
        }
        for bad in [
            json!({"videoId":"BV1","partId":0}),
            json!({"videoId":"BV1","partId":1,"detail":{"bvid":"BV2"}}),
            json!({"videoId":"BV1","partId":2,"parts":[{"id":1}]}),
        ] {
            assert!(checked_targets(&bad, &json!({"items":[]})).is_err());
        }
        assert!(!selectable(&json!({}), "audio"));
    }

    // A scripted dispatcher only. No host or network is used by submission tests.
    async fn simulate(
        items: Vec<Value>,
        replies: Vec<Result<Value>>,
    ) -> (Result<String>, Vec<Value>) {
        let mut replies = replies.into_iter();
        let mut starts = Vec::new();
        let result = submit(json!({"items":items}), |method, payload| {
            match method {
                "downloads.list" => assert_eq!(payload, json!({})),
                "downloads.start" => starts.push(payload),
                _ => panic!("unexpected method {method}"),
            }
            ready(replies.next().expect("unexpected host call"))
        })
        .await;
        assert_eq!(replies.len(), 0);
        (result, starts)
    }

    #[tokio::test]
    async fn stale_selection_cannot_overwrite_or_resume_records() {
        let snapshot = json!({"items":[
            record(1,"completed","video"),record(2,"paused","audio"),
            record(3,"queued","video"),record(4,"downloading","audio"),record(5,"failed","video")
        ]});
        let items = (1..=5).map(|n| request(n, "audio")).collect();
        let (result, starts) = simulate(items, vec![Ok(snapshot)]).await;
        assert!(starts.is_empty());
        assert!(result.unwrap_err().contains("跳过 5 项"));
    }

    #[tokio::test]
    async fn deduplicates_and_rechecks_after_each_start_including_mode_changes() {
        let (result, starts) = simulate(
            vec![
                request(1, "audio"),
                request(1, "video"),
                request(2, "video"),
                request(3, "video"),
            ],
            vec![
                Ok(json!({"items":[]})),
                Ok(record(1, "queued", "audio")),
                Ok(json!({"items":[record(2,"completed","audio"),record(3,"failed","video")]})),
                Ok(record(3, "queued", "video")),
            ],
        )
        .await;
        assert_eq!(starts.len(), 2);
        assert_eq!(starts[0]["videoId"], "BV1");
        assert_eq!(starts[0]["partId"], "1");
        assert_eq!(starts[0]["mode"], "audio");
        assert_eq!(starts[1]["partId"], "3");
        assert_eq!(result.unwrap(), "新增 1 项，重试 1 项，跳过 1 项");
    }

    #[tokio::test]
    async fn invalid_input_or_unavailable_preflight_makes_no_start_calls() {
        for invalid in [Value::Null, json!([]), json!({"items": []})] {
            assert!(selection(invalid).is_err());
        }
        for invalid in [
            request(0, "video"),
            request(1, "other"),
            json!({"videoId":"BV1","mode":"video"}),
        ] {
            let (result, starts) = simulate(vec![request(2, "video"), invalid], vec![]).await;
            assert!(result.is_err() && starts.is_empty());
        }
        for bad in [
            Err("offline".into()),
            Ok(json!({})),
            Ok(json!({"items":[record(1,"?","audio")]})),
        ] {
            let (result, starts) = simulate(vec![request(1, "video")], vec![bad]).await;
            assert!(starts.is_empty());
            assert!(result.unwrap_err().contains("无法确认缓存状态"));
        }
    }

    #[tokio::test]
    async fn host_ok_is_not_proof_of_a_new_record() {
        let mut reused = record(1, "queued", "video");
        reused["downloadedBytes"] = 1.into();
        let mut incomplete = record(1, "queued", "video");
        incomplete["createdAt"] = Value::Null;
        for response in [
            incomplete,
            record(1, "completed", "video"),
            record(1, "downloading", "video"),
            reused,
            record(1, "queued", "audio"),
            record(2, "queued", "video"),
            json!({}),
        ] {
            let (result, _) = simulate(
                vec![request(1, "video")],
                vec![Ok(json!({"items":[]})), Ok(response)],
            )
            .await;
            assert!(!result.unwrap_err().contains("新增"));
        }
    }

    #[tokio::test]
    async fn individual_failure_does_not_hide_later_success() {
        let (result, starts) = simulate(
            vec![request(1, "audio"), request(2, "audio")],
            vec![
                Ok(json!({"items":[]})),
                Err("获取资源失败".into()),
                Ok(json!({"items":[]})),
                Ok(record(2, "queued", "audio")),
            ],
        )
        .await;
        assert_eq!(starts.len(), 2);
        assert_eq!(result.unwrap(), "新增 1 项，失败 1 项");
    }

    #[tokio::test]
    async fn quota_and_failed_recheck_stop_the_remaining_batch_and_report_progress() {
        for (response, expected) in [
            (vec![Err("read error".into())], "无法确认"),
            (
                vec![
                    Ok(json!({"items":[]})),
                    Err("offline storage quota exceeded".into()),
                ],
                "空间不足",
            ),
        ] {
            let mut replies = vec![Ok(json!({"items":[]})), Ok(record(1, "queued", "video"))];
            replies.extend(response);
            let (result, starts) =
                simulate((1..=3).map(|n| request(n, "video")).collect(), replies).await;
            let message = result.unwrap_err();
            assert!(message.contains("新增 1 项") && message.contains(expected));
            assert!(starts.len() < 3);
        }
    }
}
