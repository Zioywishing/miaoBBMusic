use crate::model::{Host, Result, call};
use futures_util::FutureExt;
use miaobb_native_core::infrastructure::bilibili::BilibiliError;
use miaobb_native_host::{host::HostError, source::SourceError};
use serde::Deserialize;
use serde_json::{Value, json};
use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::timeout;

#[derive(Clone, Debug)]
pub(crate) struct CloudResumeResolved {
    pub(super) request_id: u64,
    pub(super) initial_part: String,
    pub video_id: String,
    pub part_id: String,
    pub start_ms: u64,
    pub part_changed: bool,
    pub cloud_progress: Value,
    pub error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Range {
    id: String,
    min_ms: String,
    end_ms: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    request_id: u64,
    video_id: String,
    part_id: String,
    start_ms: String,
    query_part_id: String,
    require_unfinished: bool,
    not_before_ms: String,
    unknown_min_ms: String,
    parts: Vec<Range>,
}

// A strict lower bound (e.g. previous + lead + 1) can exceed u64::MAX.
// Keep comparisons exact even for a malformed maximal checkpoint.
fn bound(value: &str) -> Result<u128> {
    value.parse().map_err(|_| "续播区间无效".into())
}

fn millis(value: &str) -> Result<u64> {
    value.parse().map_err(|_| "续播时间无效".into())
}

impl Plan {
    fn choose(self, cloud: Result<Value>, now_ms: u64) -> Result<CloudResumeResolved> {
        let (progress, error) = match cloud {
            Ok(value) => (value, None),
            Err(error) => (Value::Null, Some(error)),
        };
        let cid = number(&progress["cid"]).to_string();
        let found = self.parts.iter().find(|p| p.id == cid);
        let range = found.or_else(|| self.parts.first()).ok_or("缺少续播分 P")?;
        let min = bound(found.map_or(&self.unknown_min_ms, |p| &p.min_ms))?;
        let end = range.end_ms.as_deref().map(millis).transpose()?;
        let pos = number(&progress["positionMs"]);
        let use_remote = progress.is_object()
            && (!self.require_unfinished || progress["finished"] != true)
            && u128::from(now_ms) >= bound(&self.not_before_ms)?
            && u128::from(pos) >= min
            && end.is_none_or(|ms| pos < ms);
        let (part_id, start_ms) = if use_remote {
            (range.id.clone(), pos)
        } else {
            (self.part_id.clone(), millis(&self.start_ms)?)
        };
        Ok(CloudResumeResolved {
            request_id: self.request_id,
            initial_part: self.part_id.clone(),
            video_id: self.video_id,
            part_changed: part_id != self.part_id,
            part_id,
            start_ms,
            cloud_progress: progress,
            error,
        })
    }
}

fn number(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .unwrap_or(0)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Own a completed registration even while waiting on history or cloud.
/// Both release methods in NativeHost are synchronous (no await points).
/// Poll them before unlocking the session gate, including on cancellation.
pub(crate) struct Lease {
    pub info: Value,
    host: Host,
    live: bool,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let (method, request) = if self.live {
            let mut ids = Vec::new();
            let lines = self.info["lines"].as_array().into_iter().flatten();
            for row in std::iter::once(&self.info).chain(lines) {
                if let Some(id) = row["sourceId"].as_str().filter(|id| !id.is_empty())
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            }
            if ids.is_empty() {
                return;
            }
            ("live.releasePlay", json!({"sourceIds":ids}))
        } else {
            let Some(id) = self.info["sourceId"].as_str().filter(|id| !id.is_empty()) else {
                return;
            };
            ("media.release", json!({"sourceId":id}))
        };
        if !matches!(
            self.host.dispatch(method, request).now_or_never(),
            Some(Ok(_))
        ) {
            eprintln!("释放播放来源失败");
        }
    }
}

// Transport, gateway and file errors can contain signed URLs or host paths.
// Only the public playback category and numeric API code may reach the UI.
fn playback_error(error: HostError) -> String {
    match error {
        HostError::Source(
            SourceError::NotAuthenticated | SourceError::Bilibili(BilibiliError::NotAuthenticated),
        ) => "请先登录".into(),
        HostError::Source(SourceError::PartNotFound) => "找不到此分 P".into(),
        HostError::Source(SourceError::UnsupportedCodec) => "没有兼容的音视频轨道".into(),
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { message, code })) => {
            match message.split(':').next() {
                Some("PLAYBACK_CHEESE_UNSUPPORTED") => "B 站课堂内容暂不支持站内播放".into(),
                Some("PLAYBACK_PGC_UNSUPPORTED") => "暂不支持播放该剧集".into(),
                Some("PLAYBACK_VIP_OR_CHARGING_REQUIRED") => "播放需要大会员或充电支持".into(),
                Some("PLAYBACK_REGION_RESTRICTED") => "当前地区无法播放".into(),
                Some("PLAYBACK_VIDEO_UNAVAILABLE") => "该视频暂不可播放".into(),
                _ => format!("获取播放地址失败（{code}）"),
            }
        }
        _ => "获取播放地址失败，请重试".into(),
    }
}

async fn acquire(host: &Host, payload: &Value, live: bool) -> Result<Lease> {
    let method = if live {
        "live.playInfo"
    } else {
        "media.resolve"
    };
    let info = timeout(
        Duration::from_secs(45),
        host.dispatch(method, payload.clone()),
    )
    .await
    .map_err(|_| "播放地址请求超时，请重试")?
    .map_err(playback_error)?;
    Ok(Lease {
        info,
        host: host.clone(),
        live,
    })
}

pub(super) async fn live(host: &Host, payload: &Value) -> Result<Lease> {
    acquire(host, payload, true).await
}

async fn checkpoint(host: &Host, query: Value) -> Result<Value> {
    let mut data = timeout(
        Duration::from_millis(1500),
        call(host, "video.cloudProgress", query),
    )
    .await
    .map_err(|_| "加载超时，请重试")?
    .map_err(|_| "读取云进度失败，请重试")?;
    Ok(data["progress"].take())
}

pub(crate) async fn resolve_media_with_cloud_resume(
    host: &Host,
    payload: &mut Value,
) -> Result<(Lease, Option<CloudResumeResolved>)> {
    let Some(mut cfg) = payload
        .as_object_mut()
        .and_then(|map| map.remove("cloudResume"))
        .filter(|v| !v.is_null())
    else {
        return acquire(host, payload, false)
            .await
            .map(|lease| (lease, None));
    };
    let aid = cfg.as_object_mut().and_then(|map| map.remove("aid"));
    let plan: Plan = serde_json::from_value(cfg).map_err(|_| "无效的续播计划")?;
    if payload["videoId"] != plan.video_id
        || payload["partId"] != plan.part_id
        || payload["startMs"].as_u64() != Some(millis(&plan.start_ms)?)
    {
        return Err("续播计划与当前播放请求不匹配".into());
    }
    let query = json!({"videoId":plan.video_id,"partId":plan.query_part_id,"aid":aid});
    let (outcome, initial) =
        race(plan, acquire(host, payload, false), checkpoint(host, query)).await?;
    payload["partId"] = json!(outcome.part_id);
    payload["startMs"] = json!(outcome.start_ms);
    let source = match initial {
        Some(source) => source,
        None => acquire(host, payload, false).await?,
    };
    Ok((source, Some(outcome)))
}

/// The initial request and any unclaimed lease must both be dropped before
/// the caller can start a replacement. Neither future runs in a detached task.
async fn race<T>(
    plan: Plan,
    media: impl Future<Output = Result<T>>,
    cloud: impl Future<Output = Result<Value>>,
) -> Result<(CloudResumeResolved, Option<T>)> {
    tokio::pin!(media, cloud);
    let (progress, ready) = tokio::select! {
        biased;
        result = &mut cloud => (result,None),
        result = &mut media => (cloud.await,Some(result)),
    };
    let outcome = plan.choose(progress, now_ms())?;
    let initial = if outcome.part_changed {
        // Drop an acquired lease or cancel the pending future BEFORE
        // registering another source (the gateway may reuse the URL).
        None
    } else {
        Some(match ready {
            Some(result) => result?,
            None => media.await?,
        })
    };
    Ok((outcome, initial))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        future::{pending, ready},
    };

    #[test]
    fn gateway_errors_do_not_publish_native_diagnostics() {
        let credential = "https://private.invalid/media?token=test";
        for error in [
            HostError::Media(credential.into()),
            HostError::Source(SourceError::InsecureMediaUrl(credential.into())),
            HostError::Storage("/private/media/file".into()),
        ] {
            assert_eq!(playback_error(error), "获取播放地址失败，请重试");
        }
    }

    fn plan() -> Plan {
        serde_json::from_value(json!({
            "requestId":1, "videoId":"BVtest", "partId":"1001", "startMs":"12000",
            "queryPartId":"1000", "requireUnfinished":true, "notBeforeMs":"0", "unknownMinMs":"22001",
            "parts":[
                {"id":"1000","minMs":"5000","endMs":"170000"},
                {"id":"1001","minMs":"22001","endMs":"50000"}
            ]
        }))
        .unwrap()
    }

    #[test]
    fn execute_the_selected_ranges_without_rounding_or_rechecking_local_freshness() {
        for (cid, ms, done, expected) in [
            (1001, 22000, false, 12000),
            (1001, 22001, false, 22001),
            (1000, 5000, false, 5000),
            (1000, 4999, false, 12000),
            (1001, 50000, false, 12000),
            (1000, 88000, true, 12000),
            (999, 22000, false, 12000),
            (999, 22001, false, 22001),
        ] {
            let point = json!({"cid":cid,"positionMs":ms,"finished":done});
            let result = plan().choose(Ok(point), 0).unwrap();
            assert_eq!(result.start_ms, expected);
        }
        let mut data = plan();
        data.parts[0].end_ms = None;
        data.parts[0].id = u64::MAX.to_string();
        let outcome = data
            .choose(Ok(json!({"cid":u64::MAX, "positionMs":u64::MAX})), 0)
            .unwrap();
        assert_eq!(outcome.part_id, u64::MAX.to_string());
        assert_eq!(outcome.start_ms, u64::MAX);
    }

    struct Candidate<'a>(&'a Cell<usize>);
    impl Drop for Candidate<'_> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    #[tokio::test]
    async fn completed_and_pending_candidates_are_released_once_before_cross_part_reopen() {
        for ready_first in [true, false] {
            let dropped = Cell::new(0);
            let started = Cell::new(false);
            let media = async {
                let lease = Candidate(&dropped);
                started.set(true);
                if !ready_first {
                    pending::<()>().await;
                }
                Ok(lease)
            };
            let cloud = async {
                tokio::task::yield_now().await;
                assert!(started.get());
                Ok(json!({"cid":1000,"positionMs":88000}))
            };
            let (outcome, initial) = race(plan(), media, cloud).await.unwrap();
            assert!(initial.is_none());
            assert!(outcome.part_changed);
            assert_eq!(dropped.get(), 1);
        }
    }

    #[tokio::test]
    async fn cancelled_cloud_wait_releases_the_source_for_single_and_multi_part() {
        for single in [true, false] {
            let dropped = Cell::new(0);
            let mut cfg = plan();
            if single {
                cfg.parts.remove(0);
            }
            let media = ready(Ok(Candidate(&dropped)));
            let mut request = Box::pin(race(cfg, media, pending()));
            assert!(futures_util::poll!(request.as_mut()).is_pending());
            assert_eq!(dropped.get(), 0);
            drop(request);
            assert_eq!(dropped.get(), 1);
        }
    }

    #[tokio::test]
    async fn timeout_reuses_the_original_source_at_the_planned_fallback() {
        let cloud = async {
            timeout(Duration::ZERO, pending::<Value>())
                .await
                .map_err(|_| "超时".to_string())
        };
        let (outcome, initial) = race(plan(), ready(Ok(42)), cloud).await.unwrap();
        assert_eq!(initial, Some(42));
        assert_eq!(outcome.error.as_deref(), Some("超时"));
        assert_eq!(outcome.part_id, "1001");
        assert_eq!(outcome.start_ms, 12000);
        assert!(!outcome.part_changed);
    }
}
