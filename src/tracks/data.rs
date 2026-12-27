//! NativeHost DTOs and per-resource requests. Each receiver belongs to exactly
//! one video part or subtitle language. Dropping it also cancels its task.

use crate::model::{Host, Result, call};
use miaobb_native_core::domain::catalog::{SubtitleCue, VideoChapter};
use miaobb_native_core::infrastructure::storage::sqlite::StoredLocalLyrics;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{runtime::Handle, sync::oneshot, task::JoinHandle};

pub(super) struct Pending<T> {
    task: JoinHandle<()>,
    rx: oneshot::Receiver<Result<T>>,
}

impl<T> Drop for Pending<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub(super) enum Load<T> {
    #[default]
    Idle,
    Loading(Pending<T>),
    Ready(T),
    Error(String),
}

impl<T: Send + 'static> Load<T> {
    pub fn start(
        runtime: &Handle,
        wake: crate::wakeup::WakeupHub,
        work: impl Future<Output = Result<T>> + Send + 'static,
    ) -> Self {
        let (tx, rx) = oneshot::channel();
        let task = runtime.spawn(async move {
            let result = tokio::time::timeout(Duration::from_secs(25), work)
                .await
                .unwrap_or_else(|_| Err("请求超时".into()));
            let _ = tx.send(result);
            wake.wake();
        });
        Self::Loading(Pending { task, rx })
    }

    pub fn poll(&mut self) -> bool {
        let Self::Loading(pending) = self else {
            return false;
        };
        *self = match pending.rx.try_recv() {
            Err(oneshot::error::TryRecvError::Empty) => return false,
            Err(oneshot::error::TryRecvError::Closed) => Self::Error("加载已中断".into()),
            Ok(Err(error)) => Self::Error(error),
            Ok(Ok(data)) => Self::Ready(data),
        };
        true
    }

    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Ready(item) => Some(item),
            _ => None,
        }
    }

    pub fn idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    pub fn cancel(&mut self) {
        if matches!(self, Self::Loading(_)) {
            *self = Self::Idle;
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Target {
    pub video_id: String,
    pub part_id: String,
}

impl Target {
    pub fn payload(&self) -> Value {
        json!({"videoId": self.video_id, "partId": self.part_id})
    }

    // The player accepts ep/ss/av identifiers. The player-v2 endpoint takes
    // a canonical BV or numeric aid, and gives a supplied BV precedence.
    async fn player_v2(&self, host: &Host, method: &str) -> Result<Value> {
        let id = &self.video_id;
        let target = if id.starts_with("ep") || id.starts_with("ss") {
            let detail = call(host, "video.getDetail", json!({"videoId": id})).await?;
            if let Some(bvid) = detail["bvid"].as_str().filter(|v| v.starts_with("BV")) {
                json!({"bvid": bvid, "partId": self.part_id})
            } else if let Some(aid) = detail["aid"].as_u64().filter(|v| *v > 0) {
                json!({"aid": aid, "partId": self.part_id})
            } else {
                return Err("无法确定这一集的视频编号".into());
            }
        } else if let Ok(aid) = id.strip_prefix("av").unwrap_or(id).parse::<u64>() {
            json!({"aid": aid, "partId": self.part_id})
        } else {
            self.payload()
        };
        call(host, method, target).await
    }

    pub async fn chapters(self, host: Host) -> Result<Vec<VideoChapter>> {
        let mut page = self.player_v2(&host, "video.chapters").await?;
        parse_chapters(page["chapters"].take())
    }

    pub async fn catalog(self, host: Host) -> Result<Catalog> {
        let mut page = self.player_v2(&host, "subtitles.list").await?;
        let chapters = parse_chapters(page["chapters"].take());
        let entries = page["tracks"].as_array().ok_or("字幕列表格式错误")?;
        let mut tracks = Vec::new();
        for entry in entries {
            let url = entry["subtitleUrl"]
                .as_str()
                .or_else(|| entry["url"].as_str())
                .map(str::trim)
                .filter(|url| !url.is_empty())
                .ok_or("字幕缺少地址")?;
            let language = entry["lan"].as_str().unwrap_or_default().trim();
            let label = entry["lanDoc"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(language);
            let ai = entry["isAi"].as_bool().unwrap_or(false);
            tracks.push(Remote {
                label: if ai {
                    format!("{label} · AI")
                } else {
                    label.to_owned()
                },
                language: language.to_owned(),
                url: url.to_owned(),
                ai,
                cues: Load::Idle,
            });
        }
        Ok(Catalog {
            tracks,
            chapters,
            need_login: page["needLogin"] == true,
        })
    }

    pub async fn stored(&self, host: &Host) -> Result<Option<StoredLocalLyrics>> {
        let mut page = call(host, "subtitles.local.get", self.payload()).await?;
        let item = page.get_mut("item").ok_or("本地歌词数据格式错误")?.take();
        serde_json::from_value(item).map_err(|_| "无法读取本地歌词时间轴".into())
    }

    pub async fn lyrics(self, host: Host) -> Result<Option<Lyrics>> {
        self.stored(&host)
            .await?
            .map(Lyrics::from_stored)
            .transpose()
    }
}

fn parse_chapters(data: Value) -> Result<Vec<VideoChapter>> {
    let mut chapters: Vec<VideoChapter> =
        serde_json::from_value(data).map_err(|_| "章节数据格式错误")?;
    chapters.sort_by_key(|c| c.from_ms);
    Ok(chapters)
}

pub(super) struct Catalog {
    pub tracks: Vec<Remote>,
    pub need_login: bool,
    pub chapters: Result<Vec<VideoChapter>>,
}

impl Catalog {
    pub fn preferred(&self, language: &str) -> Option<usize> {
        self.tracks
            .iter()
            .enumerate()
            .min_by_key(|(_, t)| {
                if !language.is_empty() && t.language.eq_ignore_ascii_case(language) {
                    0
                } else if !t.ai && t.language.to_ascii_lowercase().starts_with("zh") {
                    1
                } else if t.ai && t.language.to_ascii_lowercase().contains("zh") {
                    2
                } else {
                    3
                }
            })
            .map(|(index, _)| index)
    }
}

pub(super) struct Remote {
    pub label: String,
    pub language: String,
    ai: bool,
    url: String,
    pub cues: Load<Cues>,
}

impl Remote {
    pub fn fetch(&mut self, runtime: &Handle, host: &Host, wake: &crate::wakeup::WakeupHub) {
        let url = self.url.clone();
        let host = host.clone();
        self.cues = Load::start(runtime, wake.clone(), async move {
            let mut result = call(&host, "subtitles.fetch", json!({"url": url})).await?;
            let cues =
                serde_json::from_value(result["cues"].take()).map_err(|_| "字幕内容格式错误")?;
            Cues::new(cues)
        });
    }
}

pub(super) struct Lyrics {
    pub label: String,
    pub format: String,
    pub updated_at: u64,
    pub primary: Cues,
    pub translation: Cues,
}

impl Lyrics {
    pub fn from_stored(stored: StoredLocalLyrics) -> Result<Self> {
        Ok(Self {
            label: stored.label,
            format: stored.format,
            updated_at: stored.updated_at,
            primary: Cues::new(stored.cues)?,
            translation: Cues::new(stored.secondary_cues)?,
        })
    }
}

pub(super) struct Cues {
    pub lines: Vec<SubtitleCue>,
    max_end: Vec<u64>,
}

impl Cues {
    pub fn new(mut lines: Vec<SubtitleCue>) -> Result<Self> {
        let had_lines = !lines.is_empty();
        lines.retain(|c| c.from_ms < c.to_ms && !c.text.trim().is_empty());
        if had_lines && lines.is_empty() {
            return Err("没有有效的字幕时间轴".into());
        }
        lines.sort_by_key(|c| c.from_ms);
        let mut end = 0;
        let max_end = lines
            .iter()
            .map(|c| {
                end = end.max(c.to_ms);
                end
            })
            .collect();
        Ok(Self { lines, max_end })
    }

    // The secondary track may split or join lines differently. Match the
    // original subtitle list and LRC export in source time, before any delay.
    pub fn paired_text(&self, line: &SubtitleCue) -> &str {
        let duration = line.to_ms - line.from_ms;
        let middle = self.at(line.from_ms + duration / 2);
        if middle.is_empty() {
            self.at(line.from_ms + (duration / 4).min(150))
        } else {
            middle
        }
    }

    // Latest active cue wins. A long cue may outlive several shorter ones.
    // Prefix maxima let us stop immediately in gaps, even near the end.
    pub fn at(&self, ms: u64) -> &str {
        let end = self.lines.partition_point(|c| c.from_ms <= ms);
        for i in (0..end).rev() {
            if self.max_end[i] <= ms {
                break;
            }
            if ms < self.lines[i].to_ms {
                return self.lines[i].text.trim();
            }
        }
        ""
    }
}
