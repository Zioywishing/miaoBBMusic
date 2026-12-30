//! Owned playback commands cross the Tokio boundary. Only Startup, retained
//! by the owner-thread Playback object, has access to the application VM.
use crate::{
    bindings::Program,
    model::{Host, Result, call},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

mod progress;
mod resolve;
pub(crate) use progress::{Checkpoints, Progress};
pub(crate) use resolve::{CloudResumeResolved, now_ms, resolve_media_with_cloud_resume};

#[derive(Default)]
pub(crate) struct Startup {
    owner: Option<Program>,
    settings: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preferences {
    ep_id: Option<String>,
    quality: Option<u32>,
    audio_quality: Option<u32>,
    qn: Option<u32>,
    restore: bool,
    checkpoints: Option<Checkpoints>,
    report_online: bool,
}

pub(crate) struct Command {
    pub payload: Value,
    pub live: bool,
    preferences: Preferences,
}

impl Startup {
    pub fn set(&mut self, program: Program, settings: &Value, auth: &Value) {
        self.owner = Some(program);
        self.settings = json!({
            "authenticated":auth["status"] == "authenticated",
            "syncCloudHistory":settings["syncCloudHistory"].as_bool(),
            "resumePlayback":settings["resumePlayback"].as_bool(),
            "preferredVideoQualityWifi":token(&settings["preferredVideoQualityWifi"]),
            "preferredVideoQualityCellular":token(&settings["preferredVideoQualityCellular"]),
            "preferredVideoQuality":token(&settings["preferredVideoQuality"]),
            "preferredAudioQuality":token(&settings["preferredAudioQuality"]),
            "preferredLiveQuality":settings["preferredLiveQuality"].as_u64()
                .and_then(|v|u32::try_from(v).ok()).unwrap_or(0),
        });
    }

    pub fn command(&mut self, host: &Host, payload: Value, live: bool) -> Result<Command> {
        // Decoder-only fixture tests have no App. Use the same controller
        // bundle and the fixture's synchronous snapshot on their owner thread.
        #[cfg(test)]
        if self.owner.is_none() {
            use futures_util::FutureExt;
            let core = call(host, "app.getCoreSnapshot", json!({}))
                .now_or_never()
                .ok_or("测试设置快照未就绪")??;
            let program = crate::script::Script::new()
                .map_err(|_| "播放器脚本初始化失败")?
                .program();
            self.set(program, &core["settings"], &core["auth"]);
        }
        self.prepare(payload, live, host.is_unmetered())
    }

    fn prepare(&self, mut payload: Value, live: bool, unmetered: bool) -> Result<Command> {
        if !payload.is_object() {
            return Err("播放参数无效".into());
        }
        let program = self.owner.as_ref().ok_or("播放设置尚未就绪")?;
        let episode = payload["videoId"]
            .as_str()
            .and_then(|id| id.strip_prefix("ep"))
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|_| payload["epId"].is_null());
        let mut input = self.settings.clone();
        input["kind"] = json!("playback");
        input["live"] = json!(live);
        input["unmetered"] = json!(unmetered);
        input["episode"] = json!(episode.map(|id| id.to_string()));
        input["hasStart"] = json!(!payload["startMs"].is_null());
        input["hasQuality"] = json!(!payload["quality"].is_null() && payload["quality"] != 0);
        input["hasLiveQuality"] = json!(!payload["qn"].is_null());
        input["hasAudioQuality"] = json!(!payload["audioQuality"].is_null());
        let preferences: Preferences = program.startup(&input).map_err(|_| "无法计算播放偏好")?;
        if let Some(ep) = &preferences.ep_id {
            payload["epId"] = json!(ep.parse::<u64>().map_err(|_| "剧集编号无效")?);
        }
        for (key, value) in [
            ("quality", preferences.quality),
            ("audioQuality", preferences.audio_quality),
            ("qn", preferences.qn),
        ] {
            if let Some(q) = value {
                payload[key] = json!(q);
            }
        }
        Ok(Command {
            payload,
            live,
            preferences,
        })
    }
}

fn token(value: &Value) -> &str {
    value
        .as_str()
        .filter(|s| s.len() <= 16 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+'))
        .unwrap_or("")
}

#[cfg(test)]
pub(crate) fn preferences(payload: &mut Value, settings: &Value, unmetered: bool, live: bool) {
    let mut startup = Startup::default();
    startup.set(
        crate::script::Script::new().unwrap().program(),
        settings,
        &Value::Null,
    );
    *payload = startup
        .prepare(payload.take(), live, unmetered)
        .unwrap()
        .payload;
}

async fn history(host: &Host, video: &Value, part: &Value) -> Result<Option<u64>> {
    let data = call(host, "history.list", json!({})).await?;
    let item = data["items"].as_array().and_then(|rows| {
        rows.iter()
            .find(|row| row["videoId"] == *video && row["partId"] == *part)
    });
    Ok(item.and_then(|row| {
        row["positionMs"]
            .as_u64()
            .filter(|&pos| row["durationMs"].as_u64().is_some_and(|end| pos < end))
    }))
}

pub(crate) struct Resolved {
    pub source: resolve::Lease,
    pub cloud_resume: Option<CloudResumeResolved>,
    pub resume_ms: Option<u64>,
    pub progress: Option<Progress>,
    #[cfg(target_os = "android")]
    pub history_ns: i64,
    #[cfg(target_os = "android")]
    pub resolve_ns: i64,
}

impl Command {
    pub async fn resolve(mut self, host: &Host) -> Result<Resolved> {
        let video = self.payload["videoId"].clone();
        let part = self.payload["partId"].clone();
        let restore = self.preferences.restore;
        let stream = async {
            let start = Instant::now();
            let result = if self.live {
                resolve::live(host, &self.payload)
                    .await
                    .map(|source| (source, None))
            } else {
                resolve_media_with_cloud_resume(host, &mut self.payload).await
            };
            (result, start.elapsed())
        };
        let local = async {
            if !restore {
                return (None, Duration::ZERO);
            }
            let start = Instant::now();
            let position = match history(host, &video, &part).await {
                Ok(pos) => pos,
                Err(_) => {
                    eprintln!("读取播放历史失败");
                    None
                }
            };
            (position, start.elapsed())
        };
        let ((result, _resolve_time), (resume_ms, _history_time)) =
            tokio::join!(biased;stream,local);
        let (source, cloud_resume) = result?;
        let progress = self.preferences.checkpoints.map(|clock| {
            Progress::new(
                clock,
                self.payload,
                self.preferences.report_online,
                source.info["offline"] == true,
            )
        });
        Ok(Resolved {
            source,
            cloud_resume,
            resume_ms,
            progress,
            #[cfg(target_os = "android")]
            history_ns: _history_time.as_nanos() as i64,
            #[cfg(target_os = "android")]
            resolve_ns: _resolve_time.as_nanos() as i64,
        })
    }
}

/// Commit the resolved action once, before notifying the queue or opening
/// tracks. A new detail request can refer to the same BV and even the same P.
pub(crate) fn apply_cloud_resume(
    page: &mut crate::model::Page,
    result: &CloudResumeResolved,
) -> bool {
    use crate::model::{Action, Block};
    let extra = &mut page.extra;
    if extra["videoId"] != result.video_id
        || extra["partId"] != result.initial_part
        || extra["_cloudPlan"]["requestId"] != result.request_id
        || extra["cloudResumePending"] != true
    {
        return false;
    }
    extra["progressChecked"] = json!(true);
    extra["cloudResumePending"] = json!(false);
    extra["_cloudPlan"] = Value::Null;
    extra["cloudProgress"] = result.cloud_progress.clone();
    if let Some(err) = &result.error {
        extra["cloudProgressError"] = json!(err);
    } else if let Some(map) = extra.as_object_mut() {
        map.remove("cloudProgressError");
    }
    extra["partId"] = json!(result.part_id);
    extra["startMs"] = json!(result.start_ms);
    if result.part_changed {
        extra["chapters"] = json!([]);
        extra["_chaptersPartId"] = json!(result.part_id);
        for key in ["chaptersError", "summary", "summaryError"] {
            extra[key] = Value::Null;
        }
    }
    for block in &mut page.blocks {
        match block {
            Block::Hero(card) => {
                if let Action::Play {
                    part_id, start_ms, ..
                } = &mut card.action
                {
                    part_id.clone_from(&result.part_id);
                    *start_ms = result.start_ms;
                }
            }
            Block::Buttons(buttons) => {
                for button in buttons {
                    if let Action::Replace(r) = &button.action
                        && r.name == "detail"
                        && !r.params["partId"].is_null()
                        && r.params["startMs"] == 0
                    {
                        button.active = r.params["partId"] == result.part_id;
                    }
                }
            }
            _ => {}
        }
    }
    true
}
