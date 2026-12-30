//! Decoder checkpoint sampling and native history/report unit conversion.
use crate::model::{Host, call};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Checkpoints {
    min_automatic_ms: u64,
    interval_ms: u64,
    #[serde(skip)]
    last: Option<(Instant, u64, bool)>,
}

impl Checkpoints {
    pub fn due(&mut self, position: u64, ended: bool, force: bool) -> bool {
        self.sample(Instant::now(), position, ended, force)
    }

    fn sample(&mut self, now: Instant, position: u64, ended: bool, force: bool) -> bool {
        if position == 0
            || (!force && position < self.min_automatic_ms)
            || self.last.is_some_and(|(at, pos, done)| {
                (pos == position && done == ended)
                    || (!force
                        && now.saturating_duration_since(at)
                            < Duration::from_millis(self.interval_ms))
            })
        {
            return false;
        }
        self.last = Some((now, position, ended));
        true
    }
}

/// Serialize local writes before releasing a source. Cloud heartbeats do
/// not hold the playback gate or delay the next decoder.
pub(crate) struct Progress {
    pub clock: Checkpoints,
    payload: Value,
    report: bool,
}

impl Progress {
    pub(super) fn new(
        clock: Checkpoints,
        payload: Value,
        report_online: bool,
        offline: bool,
    ) -> Self {
        Self {
            clock,
            payload,
            report: report_online && !offline,
        }
    }

    fn checkpoint(&mut self, position: u64, duration: u64, ended: bool) -> Option<Value> {
        self.payload["positionMs"] = json!(position);
        self.payload["durationMs"] = json!(duration);
        if !self.report {
            return None;
        }
        let cid = self.payload["partId"].as_str()?.parse::<u64>().ok()?;
        Some(
            json!({"videoId":self.payload["videoId"],"aid":self.payload["aid"],
            "cid":cid,"playedTimeSec":position / 1000,"ended":ended}),
        )
    }

    pub async fn save(&mut self, host: &Host, position: u64, duration: u64, ended: bool) {
        let report = self.checkpoint(position, duration, ended);
        if call(host, "history.upsert", self.payload.clone())
            .await
            .is_err()
        {
            eprintln!("保存播放进度失败");
        }
        if let Some(report) = report {
            let host = host.clone();
            tokio::spawn(async move {
                if call(&host, "history.reportProgress", report).await.is_err() {
                    eprintln!("同步播放进度失败");
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> Checkpoints {
        serde_json::from_value(json!({"minAutomaticMs":1001,"intervalMs":15000})).unwrap()
    }

    #[test]
    fn decoder_clock_forces_pause_end_and_close_without_duplicate_points() {
        let mut clock = clock();
        let start = Instant::now();
        assert!(!clock.sample(start, 0, false, true));
        assert!(!clock.sample(start, 1000, false, false));
        assert!(clock.sample(start, 1001, false, false));
        assert!(!clock.sample(start + Duration::from_millis(14999), 16000, false, false));
        let next = start + Duration::from_secs(15);
        assert!(clock.sample(next, 16001, false, false));
        assert!(clock.sample(next, 16002, false, true));
        assert!(!clock.sample(next, 16002, false, true));
        assert!(clock.sample(next, 16002, true, true));
        assert!(!clock.sample(next, 16002, true, true));
        assert!(clock.sample(next, 200, false, true));
    }

    #[test]
    fn local_milliseconds_and_online_seconds_use_the_final_part_and_end_edge() {
        let payload = json!({"videoId":"BVfixture","partId":u64::MAX.to_string(),"aid":1});
        let mut writer = Progress::new(clock(), payload.clone(), true, false);
        let report = writer.checkpoint(12891, 12891, true).unwrap();
        assert_eq!(writer.payload["positionMs"], 12891);
        assert_eq!(writer.payload["durationMs"], 12891);
        assert_eq!(
            report,
            json!({"videoId":"BVfixture","cid":u64::MAX,"aid":1,"playedTimeSec":12,"ended":true})
        );
        for (enabled, offline) in [(true, true), (false, false)] {
            let mut local = Progress::new(clock(), payload.clone(), enabled, offline);
            assert!(local.checkpoint(322, 12891, false).is_none());
            assert_eq!(local.payload["positionMs"], 322);
        }
    }
}
