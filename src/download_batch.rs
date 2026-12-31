//! Offline records are unique by (videoId, partId), independent of mode or quality.
//! Re-read the host before submitting. The drawer snapshot is for display only.
use crate::model::{Host, Result, call};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::bindings::Program;
use tokio::sync::oneshot;

pub(crate) const WINDOW: usize = 64;
const VM_ERROR: &str = "无法处理缓存操作，请重试";

pub(crate) struct Decision(Value, oneshot::Sender<Result<Value>>);
impl Decision {
    pub(crate) fn resolve(self, vm: &Program) {
        if !self.1.is_closed() {
            let _ = self.1.send(decide(vm, &self.0));
        }
    }
}

pub(crate) fn decide(vm: &Program, event: &Value) -> Result<Value> {
    let plan: Value = vm.downloads(event).map_err(|_| VM_ERROR)?;
    if let Some(error) = plan["error"].as_str() {
        return Err(error.into());
    }
    Ok(plan)
}

pub(crate) struct Controller(Box<dyn Fn(Decision) -> bool + Send + Sync>);
impl Controller {
    pub(crate) fn new(send: impl Fn(Decision) -> bool + Send + Sync + 'static) -> Self {
        Self(Box::new(send))
    }
    async fn decide(&self, event: Value) -> Result<Value> {
        let (tx, rx) = oneshot::channel();
        if !(self.0)(Decision(event, tx)) {
            return Err("缓存页面已关闭".into());
        }
        rx.await.map_err(|_| "缓存操作已取消")?
    }
}

#[cfg(test)]
fn fixture_controller() -> Controller {
    thread_local! {static VM:Program=crate::script::Script::new().unwrap().program();}
    Controller::new(|decision| {
        VM.with(|vm| decision.resolve(vm));
        true
    })
}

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

#[cfg(test)]
pub(crate) fn selectable(item: &Value, mode: &str) -> bool {
    item["options"][mode]["enabled"] == true
}

fn part_id(part: &Value) -> String {
    id(part.get("partId").unwrap_or(&part["id"]))
}

fn safe_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if error.contains(['/', '\\'])
        || [
            "token",
            "cookie",
            "sessdata",
            "authorization",
            "bearer",
            "password",
            "bili_jct",
            "access_key",
            "credential",
            "secret",
            "signature",
            "://",
            "=",
            "?",
        ]
        .iter()
        .any(|key| lower.contains(*key))
    {
        if lower.contains("quota") || error.contains("配额") || error.contains("空间不足") {
            "存储空间不足".into()
        } else {
            "缓存请求失败，请重试".into()
        }
    } else {
        error.chars().take(180).collect()
    }
}

// A candidate references a native row. Only IDs, labels and the matching
// offline state enter the VM. Never serialize covers, credentials or a table.
struct Source<'a> {
    raw: &'a Value,
    section: usize,
    video: String,
    part: String,
}

async fn episode_sources<'a>(
    owner: &Controller,
    detail: &'a Value,
    video: &str,
) -> Result<Vec<Source<'a>>> {
    let sections = list(&detail["season"]["sections"]);
    let mut sources: Vec<_> = sections
        .iter()
        .enumerate()
        .flat_map(|(section, s)| {
            list(&s["episodes"]).iter().map(move |raw| Source {
                raw,
                section,
                video: String::new(),
                part: id(&raw["partId"]),
            })
        })
        .collect();
    let mut active = None;
    for batch in sources.chunks_mut(WINDOW) {
        let rows: Vec<_> = batch
            .iter()
            .map(|e| {
                let ep = id(&e.raw["epId"])
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0)
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                json!({"video":id(&e.raw["videoId"]),"ep":ep,"pgc":e.raw["isPgc"]==true,
                "section":e.section,"count":list(&sections[e.section]["episodes"]).len()})
            })
            .collect();
        let plan = owner
            .decide(json!({"op":"episodes","video":video,"rows":rows}))
            .await?;
        if active.is_none() {
            active = plan["section"].as_u64();
        }
        let ids = list(&plan["ids"]);
        if ids.len() != batch.len() {
            return Err(VM_ERROR.into());
        }
        for (source, vid) in batch.iter_mut().zip(ids) {
            source.video = text(vid).into();
        }
    }
    if let Some(section) = active {
        sources.retain(|e| e.section as u64 == section);
    }
    Ok(sources)
}

async fn checked(owner: &Controller, input: &Value, snapshot: &Value) -> Result<Value> {
    let records = index(snapshot)?;
    let detail = input.get("detail").unwrap_or(input);
    let session = input
        .get("session")
        .filter(|v| v.is_object())
        .unwrap_or(input);
    let parts = list(&detail["parts"]);
    let ep = detail["pgc"]["epId"]
        .as_u64()
        .filter(|n| *n > 0)
        .map(|n| n.to_string())
        .unwrap_or_default();
    let plan=owner.decide(json!({"op":"source","video":id(&session["videoId"]),"part":id(&session["partId"]),
        "ep":ep,"bvid":id(&detail["bvid"]),"videoId":id(&detail["videoId"]),"id":id(&detail["id"]),
        "first":parts.first().map(part_id).unwrap_or_else(||id(&detail["partId"])),"parts":parts.len()})).await?;
    let video = text(&plan["video"]);
    let current = text(&plan["part"]);
    let cover = detail.get("coverResourceId").unwrap_or(&detail["coverId"]);
    let mut episodes = plan["episodes"] == true;
    loop {
        let mut sources = if episodes {
            episode_sources(owner, detail, video).await?
        } else if parts.is_empty() {
            vec![Source {
                raw: detail,
                section: 0,
                video: video.into(),
                part: current.into(),
            }]
        } else {
            parts
                .iter()
                .enumerate()
                .map(|(section, raw)| Source {
                    raw,
                    section,
                    video: video.into(),
                    part: part_id(raw),
                })
                .collect()
        };
        let mut seen = HashSet::new();
        sources.retain(|row| seen.insert((row.video.clone(), row.part.clone())));
        let mut items = Vec::with_capacity(sources.len());
        for batch in sources.chunks(WINDOW) {
            let rows: Vec<_> = batch
                .iter()
                .enumerate()
                .map(|(offset, row)| {
                    let raw = row.raw;
                    let label = if episodes {
                        text(&raw["title"])
                    } else if parts.is_empty() {
                        ""
                    } else {
                        text(raw.get("label").unwrap_or(&raw["title"]))
                    };
                    let record = records
                        .get(&format!("{}::{}", row.video, row.part))
                        .copied()
                        .unwrap_or(Record::NONE);
                    json!({"video":row.video,"part":row.part,"label":label,
                    "index":if episodes{items.len()+offset}else{row.section},
                    "raw":record.raw,"mode":record.mode})
                })
                .collect();
            let mut result = owner
                .decide(json!({"op":"rows","video":video,"part":current,
                "episodes":episodes,"rows":rows}))
                .await?;
            let projected = result["items"]
                .as_array_mut()
                .filter(|v| v.len() == batch.len())
                .ok_or(VM_ERROR)?;
            for (row, item) in batch.iter().zip(projected) {
                let raw = row.raw;
                if item["videoId"] != row.video || item["partId"] != row.part {
                    return Err(VM_ERROR.into());
                }
                let source = if episodes { raw } else { detail };
                let poster = source
                    .get("coverResourceId")
                    .or_else(|| source.get("coverId"))
                    .filter(|v| !text(v).is_empty())
                    .unwrap_or(cover);
                item["coverUrl"] = poster.clone();
                item["title"] = if episodes {
                    item["partTitle"].clone()
                } else {
                    detail["title"].clone()
                };
                item["durationMs"] = raw["durationMs"].clone();
                item["aid"] = source["aid"].clone();
                for field in ["creator", "authorId"] {
                    item[field] = detail[field].clone();
                }
                items.push(item.take());
            }
        }
        let result = owner
            .decide(
                json!({"op":"resolve","episodes":episodes,"count":items.len(),
            "current":items.iter().filter(|v|v["isCurrent"]==true).count()}),
            )
            .await?;
        if episodes && result["fallback"] == true {
            episodes = false;
            continue;
        }
        return Ok(Value::Array(items));
    }
}

pub(crate) async fn candidates_with_snapshot(
    host: &Host,
    detail: Value,
    owner: &Controller,
) -> (Option<Value>, Result<Value>) {
    let snapshot = match call(host, "downloads.list", json!({})).await {
        Ok(v) => v,
        Err(e) => return (None, Err(format!("{UNKNOWN}（{}）", safe_error(&e)))),
    };
    let result = checked(owner, &detail, &snapshot).await;
    (Some(snapshot), result)
}

async fn selection(owner: &Controller, mut payload: Value) -> Result<Vec<(String, Value)>> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let targets = payload.get_mut("items").and_then(Value::as_array_mut);
    let Some(targets) = targets.filter(|rows| !rows.is_empty()) else {
        owner.decide(json!({"op":"select","rows":[]})).await?;
        return Err(VM_ERROR.into());
    };
    for batch in targets.chunks_mut(WINDOW) {
        let rows:Vec<_>=batch.iter().map(|row|json!({"video":id(&row["videoId"]),"part":id(&row["partId"]),"mode":row["mode"].as_str()})).collect();
        let plan = owner.decide(json!({"op":"select","rows":rows})).await?;
        let keys = list(&plan["keys"]);
        if keys.len() != batch.len() {
            return Err(VM_ERROR.into());
        }
        for (target, k) in batch.iter_mut().zip(keys) {
            let k = text(k);
            if k != record_key(target)? {
                return Err(VM_ERROR.into());
            }
            if seen.insert(k.to_owned()) {
                target["videoId"] = id(&target["videoId"]).into();
                target["partId"] = id(&target["partId"]).into();
                items.push((k.to_owned(), target.take()));
            }
        }
    }
    Ok(items)
}

fn confirmation(saved: &Value, k: &str, mode: &str, retry: bool) -> Value {
    let fresh = saved["downloadedBytes"]
        .as_u64()
        .zip(saved["createdAt"].as_u64())
        .zip(saved["updatedAt"].as_u64())
        .map(|((bytes, created), updated)| bytes == 0 && created == updated);
    json!({"kind":"saved","matching":record_key(saved).as_deref()==Ok(k),"mode":saved["mode"]==mode,
        "raw":saved["status"].as_str(),"retry":retry,"fresh":fresh})
}

async fn submit<F, Fut>(owner: &Controller, payload: Value, mut dispatch: F) -> Result<String>
where
    F: FnMut(&'static str, Value) -> Fut,
    Fut: Future<Output = Result<Value>>,
{
    let mut items = selection(owner, payload).await?.into_iter();
    let mut id = None;
    let mut receipt = Value::Null;
    let mut skipped = 0usize;
    loop {
        let plan=owner.decide(json!({"op":"step","id":id,"skipped":skipped,"remaining":items.len(),"receipt":receipt})).await?;
        if let Some(message) = plan["message"].as_str() {
            return Ok(message.to_owned());
        }
        id = Some(plan["id"].as_u64().ok_or(VM_ERROR)?);
        let delay = plan["delay"].as_u64().ok_or(VM_ERROR)?;
        if delay != 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        skipped = 0;
        // Native exclusion and record integrity form a single preflight.
        // Do not yield to the owner VM between this read and downloads.start.
        let snapshot = match dispatch("downloads.list", json!({})).await {
            Ok(s) => s,
            Err(e) => {
                receipt = json!({"kind":"preflight","error":safe_error(&e)});
                continue;
            }
        };
        let Ok(records) = index(&snapshot) else {
            receipt = json!({"kind":"preflight","error":""});
            continue;
        };
        let Some((k, target)) = items.find(|(k, target)| {
            let record = records.get(k).copied().unwrap_or(Record::NONE);
            let ready = allowed(record.status, record.mode, text(&target["mode"]));
            if !ready {
                skipped += 1;
            }
            ready
        }) else {
            receipt = json!({"kind":"exhausted"});
            continue;
        };
        let retry = records.contains_key(&k);
        let mode = text(&target["mode"]).to_owned();
        receipt = match dispatch("downloads.start", target).await {
            Ok(saved) => confirmation(&saved, &k, &mode, retry),
            Err(e) => json!({"kind":"failed","error":safe_error(&e)}),
        };
    }
}

pub(crate) async fn start(host: &Host, payload: Value, owner: &Controller) -> Result<String> {
    static BATCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_guard) = BATCH.try_lock() else {
        owner.decide(json!({"op":"busy"})).await?;
        return Err(VM_ERROR.into());
    };
    submit(owner, payload, |method, data| call(host, method, data)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    fn checked_targets(input: &Value, snapshot: &Value) -> Result<Value> {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(checked(&fixture_controller(), input, snapshot))
    }

    fn record(part: u64, status: &str, mode: &str) -> Value {
        json!({"videoId":"BV1", "partId":part.to_string(), "status":status, "mode":mode,
            "createdAt":100, "updatedAt":100, "downloadedBytes":0})
    }

    fn request(part: u64, mode: &str) -> Value {
        json!({"videoId":" BV1 ", "partId":part, "mode":mode, "status":"none", "quality":80})
    }

    #[tokio::test]
    async fn windows_keep_exact_ids_without_projecting_host_tables_or_resource_fields() {
        let resolver = fixture_controller();
        let owner = Controller::new(move |decision| {
            let event = &decision.0;
            assert!(list(&event["rows"]).len() <= WINDOW);
            assert!(event.get("items").is_none());
            assert!(!event.to_string().contains("PRIVATE"));
            (resolver.0)(decision)
        });
        let mut episodes: Vec<_> = (1..=WINDOW)
            .map(|n| {
                json!({
                    "isPgc":true, "epId":n, "partId":n, "coverId":"PRIVATE"
                })
            })
            .collect();
        episodes.push(json!({"isPgc":true,"epId":u64::MAX,"partId":u64::MAX,"aid":u64::MAX,"coverId":"PRIVATE"}));
        let input = json!({"videoId":format!("ep{}",u64::MAX),"partId":u64::MAX,"detail":{
        "pgc":{"epId":u64::MAX},"season":{"sections":[
            {"episodes":[{"videoId":"other","partId":"1"}]},
            {"episodes":episodes}
        ]}}});
        let snapshot = json!({"items":[{"videoId":"PRIVATE","partId":1,"status":"completed","path":"PRIVATE"}]});
        let items = checked(&owner, &input, &snapshot).await.unwrap();
        assert_eq!(list(&items).len(), WINDOW + 1);
        assert_eq!(items[WINDOW]["aid"], u64::MAX);
        assert_eq!(items[WINDOW]["partId"], u64::MAX.to_string());
        assert_eq!(items[WINDOW]["isCurrent"], true);
        assert_eq!(
            items[WINDOW]["displayTitle"],
            format!("第 {} 集", WINDOW + 1)
        );
        assert_eq!(items[WINDOW]["coverUrl"], "PRIVATE");

        let mut targets: Vec<_> = (1..=WINDOW).map(|n| request(n as u64, "audio")).collect();
        targets.push(request(1, "video"));
        targets.push(request(u64::MAX, "video"));
        targets[0]["coverUrl"] = "PRIVATE".into();
        let chosen = selection(&owner, json!({"items":targets})).await.unwrap();
        assert_eq!(chosen.len(), WINDOW + 1);
        assert_eq!(chosen[0].1["mode"], "audio");
        assert_eq!(chosen[0].1["coverUrl"], "PRIVATE");
        assert_eq!(chosen[WINDOW].0, format!("BV1::{}", u64::MAX));
    }

    #[tokio::test]
    async fn closed_owner_rejects_before_writing() {
        for delivered in [true, false] {
            let owner = Controller::new(move |_| delivered);
            let result = submit(
                &owner,
                json!({"items":[request(1,"video")]}),
                |_, _| -> std::future::Ready<Result<Value>> {
                    panic!("owner was gone before preflight")
                },
            )
            .await;
            assert_eq!(
                result.unwrap_err(),
                if delivered {
                    "缓存操作已取消"
                } else {
                    "缓存页面已关闭"
                }
            );
        }
    }

    #[test]
    fn host_errors_are_redacted_and_freshness_uses_native_timestamps() {
        for error in [
            "failed /PRIVATE/file",
            "https://PRIVATE",
            "token: PRIVATE",
            "Cookie PRIVATE",
        ] {
            assert!(!safe_error(error).contains("PRIVATE"));
        }
        assert_eq!(safe_error("Quota exceeded at /PRIVATE"), "存储空间不足");
        let mut saved = record(1, "queued", "video");
        saved["createdAt"] = u64::MAX.into();
        saved["updatedAt"] = (u64::MAX - 1).into();
        assert_eq!(
            confirmation(&saved, "BV1::1", "video", false)["fresh"],
            false
        );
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
        let result = submit(
            &fixture_controller(),
            json!({"items":items}),
            |method, payload| {
                match method {
                    "downloads.list" => assert_eq!(payload, json!({})),
                    "downloads.start" => starts.push(payload),
                    _ => panic!("unexpected method {method}"),
                }
                ready(replies.next().expect("unexpected host call"))
            },
        )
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
            assert!(selection(&fixture_controller(), invalid).await.is_err());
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
