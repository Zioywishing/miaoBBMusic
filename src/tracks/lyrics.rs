//! Keep the current track live while loading, saving or exporting. Every
//! input/confirmation is bound to the part and stored revision it opened on.
use super::planner::{Selection, token};
use super::{Choice, Host, Load, Lyrics, Result, Target, Tracks, call, format};
use super::{TrackWidget, panel::LyricBinding};
use crate::model::{Action, Button};
use miaobb_native_core::domain::catalog::SubtitleCue;
use miaobb_native_core::infrastructure::storage::sqlite::MAX_LOCAL_LYRICS_LABEL_CHARS;
use serde_json::{Value, json};

#[derive(serde::Deserialize)]
struct Intent {
    op: Option<String>,
    retry: Option<LyricBinding>,
    selection: Option<Selection>,
    error: Option<String>,
    notice: Option<String>,
}

#[derive(serde::Deserialize)]
struct Completion {
    selection: Selection,
    notice: String,
}

enum Outcome {
    Saved(Lyrics, bool),
    Changed(Option<Lyrics>),
    Removed,
    Exported,
}

#[derive(Default)]
pub(super) struct Editor {
    job: Load<Outcome>,
    retry: Option<Action>,
    pub(super) notice: String,
}

impl Editor {
    pub(super) fn status(&self) -> &'static str {
        self.job.status()
    }
    pub(super) fn failure(&self) -> Option<(&str, Action)> {
        let Load::Error(reason) = &self.job else {
            return None;
        };
        Some((reason, self.retry.clone().unwrap_or(Action::None)))
    }
    pub fn busy(&self) -> bool {
        matches!(self.job, Load::Loading(_))
    }
}

impl Tracks {
    #[cfg(target_os = "android")]
    pub(crate) fn file_result(&self) -> Option<Result<()>> {
        if self.editor.busy() {
            None
        } else if let Load::Error(e) = &self.editor.job {
            Some(Err(e.clone()))
        } else {
            Some(Ok(()))
        }
    }
    fn lyric_action(&self, spec: &LyricBinding, line: Option<usize>, initial: &str) -> Action {
        let mut params = self.media.payload();
        params["op"] = json!(spec.op);
        params["version"] = json!(self.local().map(|l| l.updated_at));
        if let Some(line) = line {
            params["line"] = json!(line)
        }
        let action = if let Some(label) = &spec.input {
            params["input"] = json!("$input");
            Action::Input {
                label: label.clone(),
                initial: initial.into(),
                submit: Box::new(Action::Run("tracks.lyrics", params)),
            }
        } else {
            Action::Run("tracks.lyrics", params)
        };
        match &spec.confirm {
            Some(message) => Action::Confirm(message.clone(), Box::new(action)),
            None => action,
        }
    }
    pub(super) fn lyric_button(
        &self,
        spec: &LyricBinding,
        index: Option<usize>,
        initial: &str,
    ) -> Button {
        Button::new(&spec.label, self.lyric_action(spec, index, initial))
    }
    pub(super) fn line_controls(
        &self,
        row: &mut TrackWidget,
        index: usize,
        cue: &SubtitleCue,
        actions: &[LyricBinding],
    ) {
        let TrackWidget::Row { buttons, .. } = row else {
            return;
        };
        // Editing always targets the locally stored pair, even if the user
        // is displaying a different secondary track or has hidden it.
        let translation = self
            .local()
            .and_then(|l| {
                let lines = &l.translation.lines;
                let start = lines.partition_point(|line| line.from_ms < cue.from_ms);
                lines[start..]
                    .iter()
                    .take_while(|other| other.from_ms == cue.from_ms)
                    .find(|item| same_interval(item, cue))
            })
            .map_or("", |c| c.text.as_str());
        let range = format!(
            "{} --> {}",
            format::srt_stamp(cue.from_ms),
            format::srt_stamp(cue.to_ms)
        );
        for spec in actions {
            let initial = match spec.op.as_str() {
                "line" => cue.text.as_str(),
                "translation" => translation,
                "time" => &range,
                _ => continue,
            };
            buttons.push(self.lyric_button(spec, Some(index), initial));
        }
    }
    pub(super) fn edit_lyrics(&mut self, payload: Value) -> Result<()> {
        let input = payload["input"].as_str();
        let intent:Intent=self.decide(json!({
            "type":"lyric","op":payload["op"].as_str().map(token),
            "enabled":self.subtitles_enabled(),"busy":self.editor.busy(),
            "samePart":payload["videoId"]==self.media.video_id && payload["partId"]==self.media.part_id,
            "sameRevision":payload.get("version")==Some(&json!(self.local().map(|l|l.updated_at))),
            "hasInput":input.is_some(),"blank":input.is_some_and(|v|v.trim().is_empty()),
            "canExport":self.cues(self.primary).is_some_and(|c|!c.lines.is_empty()),
            "ready":self.lyrics.get().is_some(),"local":self.local().is_some(),
            "bilingual":self.local().is_some_and(|l|!l.translation.lines.is_empty()),
        }))?;
        if let Some(message) = intent.error {
            return Err(message);
        }
        if let Some(selection) = intent.selection {
            self.select(selection);
            return Ok(());
        }
        let op = intent.op.ok_or("缺少歌词操作")?;
        let input = if op == "remove" {
            ""
        } else {
            input.ok_or("缺少歌词输入")?
        };
        format::check_input(input)?;
        let index = payload["line"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok());
        let export = if op == "export" {
            let cues = self.cues(self.primary).ok_or("没有可导出的字幕")?;
            let label = if self.primary == Some(Choice::Lyrics) {
                self.local().map(|l| l.label.as_str()).unwrap_or_default()
            } else {
                &self.media.video_id
            };
            Some(format::export_lrc(
                label,
                cues,
                self.cues(self.secondary),
                self.offset_ms,
            ))
        } else {
            None
        };
        let retry = intent.retry.ok_or("缺少歌词重试操作")?;
        self.editor.retry = Some(self.lyric_action(&retry, index, input));
        self.editor.notice = intent.notice.ok_or("缺少歌词处理状态")?;
        self.editor.job = self.start_load(apply(
            self.host.clone(),
            self.media.clone(),
            op,
            payload,
            export,
        ));
        Ok(())
    }

    pub(super) fn poll_editor(&mut self) -> bool {
        if !self.editor.job.poll() {
            return false;
        }
        if matches!(self.editor.job, Load::Error(_)) {
            return true;
        }
        let Load::Ready(outcome) = std::mem::take(&mut self.editor.job) else {
            return false;
        };
        self.editor.retry = None;
        let had_translation = self.local().map(|item| !item.translation.lines.is_empty());
        let (result, update) = match outcome {
            Outcome::Changed(item) => ("changed", Some(item)),
            Outcome::Saved(item, true) => ("imported", Some(Some(item))),
            Outcome::Saved(item, false) => ("saved", Some(Some(item))),
            Outcome::Removed => ("removed", Some(None)),
            Outcome::Exported => ("exported", None),
        };
        if let Some(item) = update {
            self.lyrics = Load::Ready(item);
        }
        let completion=self.decide::<Completion>(json!({
            "type":"lyricResult","outcome":result,
            "hadTranslation":had_translation,"lines":self.local().map_or(0,|l|l.primary.lines.len()),
            "bilingual":self.local().is_some_and(|l|!l.translation.lines.is_empty())
        }));
        match completion {
            Ok(plan) => {
                self.select(plan.selection);
                self.editor.notice = plan.notice;
            }
            Err(error) => self.editor.job = Load::Error(error),
        }
        true
    }
}

fn same_interval(a: &SubtitleCue, b: &SubtitleCue) -> bool {
    a.from_ms == b.from_ms && a.to_ms == b.to_ms
}

fn edit(doc: &mut format::Document, op: &str, line: Option<u64>, text: &str) -> Result<()> {
    let text = text.trim();
    if op == "rename" {
        if text.is_empty() || text.chars().count() > MAX_LOCAL_LYRICS_LABEL_CHARS {
            return Err(format!(
                "名称长度应为 1 到 {MAX_LOCAL_LYRICS_LABEL_CHARS} 个字符"
            ));
        }
        doc.label = text.into();
        return Ok(());
    }
    let index = line
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("缺少歌词行号")?;
    let cue = doc.cues.get_mut(index).ok_or("找不到这句歌词")?;
    let paired = doc
        .translations
        .iter()
        .position(|other| same_interval(cue, other));
    match op {
        "line" => {
            format::check_line(text)?;
            cue.text = text.into();
        }
        "time" => {
            let (from, to) = format::timing(text)?;
            if to <= from {
                return Err("结束时间必须晚于开始时间".into());
            }
            cue.from_ms = from;
            cue.to_ms = to;
            if let Some(i) = paired {
                doc.translations[i].from_ms = from;
                doc.translations[i].to_ms = to;
            }
        }
        "clearTranslation" => {
            if let Some(i) = paired {
                doc.translations.remove(i);
            }
        }
        "translation" => {
            format::check_line(text)?;
            if let Some(i) = paired {
                doc.translations[i].text = text.into();
            } else {
                doc.translations.push(SubtitleCue {
                    text: text.into(),
                    ..cue.clone()
                });
            }
        }
        _ => return Err("无效的歌词编辑操作".into()),
    }
    Ok(())
}

async fn apply(
    host: Host,
    media: Target,
    operation: String,
    payload: Value,
    export: Option<String>,
) -> Result<Outcome> {
    let op = operation.as_str();
    let input = payload["input"].as_str().unwrap_or_default().to_owned();
    // Validate files before touching the current lyrics. Re-check the native
    // revision after parsing, including for the formerly empty case.
    let imported = match op {
        "paste" => Some(format::parse_paste(&input)?),
        "file" => {
            let path = input.clone();
            Some(
                tokio::task::spawn_blocking(move || format::import_file(&path))
                    .await
                    .map_err(|_| "文件读取已中断")??,
            )
        }
        _ => None,
    };
    let stored = media.stored(&host).await?;
    if payload["version"] != json!(stored.as_ref().map(|item| item.updated_at)) {
        return Ok(Outcome::Changed(
            stored.map(Lyrics::from_stored).transpose()?,
        ));
    }
    if let Some(text) = export {
        tokio::task::spawn_blocking(move || format::write_new(&input, &text))
            .await
            .map_err(|_| "文件写入已中断")??;
        return Ok(Outcome::Exported);
    }

    let mut params = media.payload();
    params["expectedVersion"] = payload["version"].clone();
    if op == "remove" {
        let response = call(&host, "subtitles.local.remove", params).await?;
        if response["conflict"] == true {
            return Ok(Outcome::Changed(media.lyrics(host).await?));
        }
        if response["removed"] != true {
            return Err("未能移除本地歌词".into());
        }
        return Ok(Outcome::Removed);
    }

    let is_import = imported.is_some();
    let doc = if let Some(doc) = imported {
        doc
    } else {
        let mut doc = stored.ok_or("未找到本地歌词")?.into();
        edit(&mut doc, op, payload["line"].as_u64(), &input)?;
        doc
    };
    params["label"] = json!(doc.label);
    params["format"] = json!(doc.format);
    params["cues"] = json!(doc.cues);
    params["secondaryCues"] = json!(doc.translations);
    let mut response = call(&host, "subtitles.local.save", params).await?;
    if response["conflict"] == true {
        return Ok(Outcome::Changed(media.lyrics(host).await?));
    }
    let saved = serde_json::from_value(response["item"].take()).map_err(|_| "无法读取保存结果")?;
    Ok(Outcome::Saved(Lyrics::from_stored(saved)?, is_import))
}
