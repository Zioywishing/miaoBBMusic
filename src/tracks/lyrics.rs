//! Keep the current track live while loading, saving or exporting. Every
//! input/confirmation is bound to the part and stored revision it opened on.
use super::{Choice, Host, Load, Lyrics, Result, Target, Tracks, call, format};
use crate::model::{Action, Block, Button};
use miaobb_native_core::domain::catalog::SubtitleCue;
use miaobb_native_core::infrastructure::storage::sqlite::MAX_LOCAL_LYRICS_LABEL_CHARS;
use serde_json::{Value, json};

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
    notice: String,
}

impl Editor {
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
    fn lyric_action(&self, op: &str, line: Option<usize>, label: &str, initial: &str) -> Action {
        let mut params = self.media.payload();
        params["op"] = json!(op);
        params["version"] = json!(self.local().map(|l| l.updated_at));
        if let Some(line) = line {
            params["line"] = json!(line);
        }
        if op == "remove" {
            return Action::Confirm(
                "移除此分 P 保存的本地歌词和译文？原文件会保留。".into(),
                Box::new(Action::Run("tracks.lyrics", params)),
            );
        }
        if op == "edit" {
            return Action::Run("tracks.lyrics", params);
        }
        params["input"] = json!("$input");
        let input = Action::Input {
            label: label.into(),
            initial: initial.into(),
            submit: Box::new(Action::Run("tracks.lyrics", params)),
        };
        if matches!(op, "paste" | "file") && self.local().is_some() {
            Action::Confirm(
                "导入成功后将替换此分 P 的本地歌词和译文，继续吗？".into(),
                Box::new(input),
            )
        } else {
            input
        }
    }

    pub(super) fn lyric_controls(&self, out: &mut Vec<Block>) {
        if self.editor.busy() {
            out.push(Block::Text(self.editor.notice.clone()));
            return;
        }
        if let Load::Error(reason) = &self.editor.job {
            let action = self.editor.retry.clone().unwrap_or(Action::None);
            out.push(Block::Row {
                title: "本地歌词操作失败".into(),
                meta: reason.clone(),
                image: String::new(),
                action: action.clone(),
                buttons: vec![Button::new("重试", action)],
            });
        } else if !self.editor.notice.is_empty() {
            out.push(Block::Text(self.editor.notice.clone()));
        }
        let mut buttons = Vec::new();
        if self.lyrics.get().is_some() {
            buttons.push(Button::new(
                "粘贴歌词",
                self.lyric_action("paste", None, r"粘贴 LRC 或 SRT 文本（可用 \n 换行）", ""),
            ));
            buttons.push(Button::new(
                "导入文件",
                self.lyric_action("file", None, "输入 UTF-8 .lrc 或 .srt 文件的完整路径", ""),
            ));
        }
        if self.cues(self.primary).is_some_and(|c| !c.lines.is_empty()) {
            buttons.push(Button::new(
                "导出 .lrc",
                self.lyric_action(
                    "export",
                    None,
                    "输入新 .lrc 文件的完整路径（包含当前偏移和第二字幕）",
                    "",
                ),
            ));
        }
        if !buttons.is_empty() {
            out.push(Block::Buttons(buttons))
        }
        if let Some(local) = self.local() {
            let edit = self.lyric_action("edit", None, "", "");
            out.push(Block::Row {
                title: local.label.clone(),
                meta: format!(
                    "{} · {} 句",
                    local.format.to_ascii_uppercase(),
                    local.primary.lines.len()
                ),
                image: String::new(),
                action: edit.clone(),
                buttons: vec![
                    Button::new("逐句编辑", edit),
                    Button::new(
                        "改名",
                        self.lyric_action("rename", None, "本地歌词名称", &local.label),
                    ),
                    Button::new("移除", self.lyric_action("remove", None, "", "")),
                ],
            });
        }
    }

    pub(super) fn line_controls(&self, row: &mut Block, index: usize, cue: &SubtitleCue) {
        let Block::Row { buttons, .. } = row else {
            return;
        };
        if self.editor.busy() {
            return;
        }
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
        let input = |op, label, initial| self.lyric_action(op, Some(index), label, initial);
        buttons.push(Button::new(
            "改词",
            input("line", "编辑本句歌词", &cue.text),
        ));
        buttons.push(Button::new(
            "译文",
            input("translation", "本句译文（留空移除）", translation),
        ));
        buttons.push(Button::new(
            "校时",
            input("time", "修改原始起止时间（不含播放偏移）", &range),
        ));
    }

    pub(super) fn edit_lyrics(&mut self, payload: Value) -> Result<()> {
        if !self.subtitles_enabled() {
            return Err("请先开启字幕与歌词".into());
        }
        if self.editor.busy() {
            return Err("正在处理歌词，请稍候".into());
        }
        if payload["videoId"] != self.media.video_id
            || payload["partId"] != self.media.part_id
            || payload.get("version") != Some(&json!(self.local().map(|l| l.updated_at)))
        {
            return Err("视频或歌词已更改，请重新打开编辑框".into());
        }
        let op = payload["op"].as_str().ok_or("缺少歌词操作")?;
        if op == "edit" {
            let local = self.local().ok_or("未找到本地歌词")?;
            let bilingual = !local.translation.lines.is_empty();
            if self.primary != Some(Choice::Lyrics) {
                self.primary = Some(Choice::Lyrics);
                self.secondary = bilingual.then_some(Choice::Translation);
            }
            self.line_page = Some(0);
            return Ok(());
        }
        let input = if op == "remove" {
            ""
        } else {
            payload["input"].as_str().ok_or("缺少歌词输入")?
        };
        format::check_input(input)?;
        let index = payload["line"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok());
        let mut export = None;
        let pending = match op {
            "export" => {
                let cues = self
                    .cues(self.primary)
                    .filter(|c| !c.lines.is_empty())
                    .ok_or("没有可导出的字幕")?;
                let label = if self.primary == Some(Choice::Lyrics) {
                    self.local().map(|l| l.label.as_str()).unwrap_or_default()
                } else {
                    &self.media.video_id
                };
                export = Some(format::export_lrc(
                    label,
                    cues,
                    self.cues(self.secondary),
                    self.offset_ms,
                ));
                "正在导出歌词…"
            }
            "file" | "paste" if self.lyrics.get().is_some() => "正在导入歌词…",
            "remove" if self.local().is_some() => "正在移除本地歌词…",
            "line" | "translation" | "time" | "rename" if self.local().is_some() => "正在保存歌词…",
            _ => return Err("无效的本地歌词操作".into()),
        };
        self.editor.retry = Some(self.lyric_action(op, index, "请修改后重试", input));
        self.editor.notice = pending.into();
        self.editor.job = self.start_load(apply(
            self.host.clone(),
            self.media.clone(),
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
        match outcome {
            Outcome::Changed(item) => {
                self.lyrics = Load::Ready(item);
                if self.primary == Some(Choice::Lyrics) {
                    self.primary = None;
                    self.secondary = None;
                    self.line_page = None;
                } else if self.secondary == Some(Choice::Lyrics) && self.local().is_none() {
                    self.secondary = None;
                }
                self.editor.notice = "本地歌词已被更改，已重新读取，请重新编辑".into();
            }
            Outcome::Saved(item, imported) => {
                let bilingual = !item.translation.lines.is_empty();
                if imported {
                    self.primary = Some(Choice::Lyrics);
                    self.secondary = bilingual.then_some(Choice::Translation);
                    self.offset_ms = 0;
                    self.line_page = None;
                } else if self.primary == Some(Choice::Lyrics) {
                    if !bilingual && self.secondary == Some(Choice::Translation) {
                        self.secondary = None;
                    } else if bilingual
                        && self.secondary.is_none()
                        && self
                            .local()
                            .is_some_and(|previous| previous.translation.lines.is_empty())
                    {
                        self.secondary = Some(Choice::Translation);
                    }
                }
                self.editor.notice = if imported {
                    format!("已导入 {} 句歌词", item.primary.lines.len())
                } else {
                    "已保存本地歌词".into()
                };
                self.lyrics = Load::Ready(Some(item));
            }
            Outcome::Removed => {
                self.lyrics = Load::Ready(None);
                if self.primary == Some(Choice::Lyrics) {
                    self.primary = None; // sync() will select a valid online track.
                    self.secondary = None;
                    self.offset_ms = 0;
                    self.line_page = None;
                } else if self.secondary == Some(Choice::Lyrics) {
                    self.secondary = None;
                }
                self.editor.notice = "已移除本地歌词".into();
            }
            Outcome::Exported => self.editor.notice = "已导出 .lrc 文件".into(),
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
        "translation" if text.is_empty() => {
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
    payload: Value,
    export: Option<String>,
) -> Result<Outcome> {
    let op = payload["op"].as_str().ok_or("缺少歌词操作")?;
    let input = payload["input"].as_str().unwrap_or_default().to_owned();
    if let Some(text) = export {
        tokio::task::spawn_blocking(move || format::write_new(&input, &text))
            .await
            .map_err(|_| "文件写入已中断")??;
        return Ok(Outcome::Exported);
    }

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
    if op == "remove" {
        let response = call(&host, "subtitles.local.remove", media.payload()).await?;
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
    let mut params = media.payload();
    params["label"] = json!(doc.label);
    params["format"] = json!(doc.format);
    params["cues"] = json!(doc.cues);
    params["secondaryCues"] = json!(doc.translations);
    let mut response = call(&host, "subtitles.local.save", params).await?;
    let saved = serde_json::from_value(response["item"].take()).map_err(|_| "无法读取保存结果")?;
    Ok(Outcome::Saved(Lyrics::from_stored(saved)?, is_import))
}
