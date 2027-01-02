//! Tracks for the current on-demand video part. NativeHost owns fetching and
//! storage. The app submits player preference changes via settings.update.
mod controls;
pub(crate) use danmaku::Style as DanmakuStyle;
mod danmaku;
mod data;
mod format;
mod lyrics;
mod planner;
#[cfg(test)]
mod tests;

use crate::bindings::Program;
use crate::model::{Host, Result, call};
use danmaku::{Stream, Style};
use data::{Catalog, Cues, Load, Lyrics, Target};
use miaobb_native_core::domain::catalog::VideoChapter;
use serde_json::{Value, json};
use tokio::runtime::Handle;

#[derive(PartialEq)]
struct Settings {
    subtitles: bool,
    show_danmaku: bool,
    danmaku: bool,
    chapters: bool,
    language: String,
    style: Style,
}

impl From<&crate::bindings::view::Presentation> for Settings {
    fn from(value: &crate::bindings::view::Presentation) -> Self {
        Self {
            subtitles: value.subtitles,
            show_danmaku: value.comments,
            danmaku: value.danmaku,
            chapters: value.chapters,
            language: value.language.clone(),
            style: Style::read(&value.style),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum Choice {
    Online(usize),
    Lyrics,
    Translation,
}

pub struct Tracks {
    program: Program,
    host: Host,
    runtime: Handle,
    wake: crate::wakeup::WakeupHub,
    media: Target,
    settings: Load<Settings>,
    settings_patch: Option<Value>,
    subtitle_override: Option<bool>,
    chapter_override: Option<bool>,
    catalog: Load<Catalog>,
    chapters: Load<Vec<VideoChapter>>,
    lyrics: Load<Option<Lyrics>>,
    editor: lyrics::Editor,
    comments: Load<Stream>,
    window_request: [u64; 3],
    primary: Option<Choice>,
    secondary: Option<Choice>,
    offset_ms: i64,
    line_page: Option<usize>,
    dirty: bool,
}

impl Tracks {
    pub(crate) fn new(host: Host, runtime: Handle, program: Program) -> Self {
        Self {
            program,
            host,
            runtime,
            wake: crate::wakeup::WakeupHub::new(),
            media: Target::default(),
            settings: Load::Idle,
            settings_patch: None,
            subtitle_override: None,
            chapter_override: None,
            catalog: Load::Idle,
            chapters: Load::Idle,
            lyrics: Load::Idle,
            editor: lyrics::Editor::default(),
            comments: Load::Idle,
            window_request: [0; 3],
            primary: None,
            secondary: None,
            offset_ms: 0,
            line_page: None,
            dirty: false,
        }
    }

    pub(crate) fn set_wakeup(&mut self, wake: crate::wakeup::WakeupHub) {
        self.wake = wake;
    }

    fn start_load<T: Send + 'static>(
        &self,
        work: impl std::future::Future<Output = Result<T>> + Send + 'static,
    ) -> Load<T> {
        Load::start(&self.runtime, self.wake.clone(), work)
    }

    pub fn open(&mut self, video_id: &str, part_id: &str) {
        self.clear();
        self.media = Target {
            video_id: video_id.trim().into(),
            part_id: part_id.trim().into(),
        };
        if !self.media.video_id.is_empty() {
            self.load_settings();
            self.dirty = true;
        }
    }

    pub fn clear(&mut self) {
        if let Err(error) = self.program.tracks::<()>(&json!({"type":"reset"})) {
            eprintln!("track reset: {error}");
        }
        let had_video = !self.media.video_id.is_empty();
        let wake = self.wake.clone();
        *self = Self::new(
            self.host.clone(),
            self.runtime.clone(),
            self.program.clone(),
        );
        self.wake = wake;
        self.dirty = had_video;
    }

    fn current_preferences(&self, defaults: bool) -> Result<Settings> {
        let presentation = self
            .program
            .session::<crate::bindings::view::Presentation>(
                &json!({"op":"display","defaults":defaults}),
            )
            .map_err(|_| "无法读取播放设置".to_owned())?;
        Ok(Settings::from(&presentation))
    }

    // An open or retry reads the same owner as the drawer. Starting a second
    // host snapshot here can undo a newer edit on a rapid part change.
    fn load_settings(&mut self) {
        self.settings = match self.current_preferences(false) {
            Ok(value) => Load::Ready(value),
            Err(message) => Load::Error(message),
        };
        if let Err(message) = self.sync(false) {
            self.settings = Load::Error(message);
        }
    }

    pub(crate) fn apply_display(&mut self, display: &crate::bindings::view::Presentation) {
        if self.media.video_id.is_empty() {
            return;
        }
        let next = Settings::from(display);
        let previous = self.settings.get();
        if previous == Some(&next) {
            return;
        }
        if let Err(message) = self.update_preferences(next) {
            self.settings = Load::Error(message);
        }
        self.dirty = true;
    }

    /// Drain once after a handled player action. Host snapshots and automatic
    /// track selection never enqueue settings writes.
    pub fn take_settings_patch(&mut self) -> Option<Value> {
        self.settings_patch.take()
    }

    /// Report one change when controls or loaded data change. Frame timing
    /// remains entirely with the player's position_ms.
    pub fn poll(&mut self) -> bool {
        let mut changed = self.settings.poll();
        changed |= self.comments.poll();
        changed |= self.chapters.poll();
        changed |= self.lyrics.poll();
        changed |= self.poll_editor();
        let catalog_changed = self.catalog.poll();
        changed |= catalog_changed;
        if let Load::Ready(catalog) = &mut self.catalog {
            for track in &mut catalog.tracks {
                changed |= track.cues.poll();
            }
        }
        if changed && let Err(message) = self.sync(catalog_changed) {
            self.settings = Load::Error(message);
        }
        std::mem::take(&mut self.dirty) || changed
    }

    fn local(&self) -> Option<&Lyrics> {
        self.lyrics
            .get()?
            .as_ref()
            .filter(|lyrics| !lyrics.primary.lines.is_empty())
    }

    fn cues(&self, choice: Option<Choice>) -> Option<&Cues> {
        match choice? {
            Choice::Online(index) => self.catalog.get()?.tracks.get(index)?.cues.get(),
            Choice::Lyrics => Some(&self.local()?.primary),
            Choice::Translation => Some(&self.local()?.translation),
        }
    }

    pub fn subtitles_enabled(&self) -> bool {
        self.settings
            .get()
            .is_some_and(|p| self.subtitle_override.unwrap_or(p.subtitles))
    }

    fn chapters_enabled(&self) -> bool {
        self.settings
            .get()
            .is_some_and(|p| self.chapter_override.unwrap_or(p.chapters))
    }

    pub fn danmaku_enabled(&self) -> bool {
        self.settings.get().is_some_and(|prefs| prefs.danmaku)
    }

    /// Positive offset delays captions. Before delayed time zero there is no
    /// active cue, even for tracks whose first line starts at zero.
    pub fn subtitle(&self, position_ms: u64) -> String {
        if !self.subtitles_enabled() {
            return String::new();
        }
        let Some(ms) = position_ms.checked_add_signed(-self.offset_ms) else {
            return String::new();
        };
        let primary = self.cues(self.primary).map_or("", |c| c.at(ms));
        let secondary = self.cues(self.secondary).map_or("", |c| c.at(ms));
        if primary.is_empty() {
            secondary.to_owned()
        } else if secondary.is_empty() || primary == secondary {
            primary.to_owned()
        } else {
            format!("{primary}\n{secondary}")
        }
    }

    pub(crate) fn window(
        &self,
        pos: u64,
        _surface: &crate::bindings::stage_surface::StageSurfaceStore,
    ) -> Value {
        let [span, history, limit] = self.window_request;
        if span == 0 || (!self.danmaku_enabled() && !self.subtitles_enabled()) {
            return Value::Null;
        }
        let span = span.min(60_000);
        let from = pos / span * span;
        let to = from.saturating_add(span);
        let mut comments = Vec::new();
        if self.danmaku_enabled()
            && let Some(stream) = self.comments.get()
        {
            let start = from.saturating_sub(history.min(60_000));
            // Partition the limit by time so one burst cannot starve later records.
            for t in (start..to).step_by(1000) {
                comments.extend(stream.range(
                    t,
                    t.saturating_add(1000).min(to),
                    limit.min(512) as usize,
                ));
            }
        }
        let cues = |choice| {
            let mut result = Vec::new();
            if self.subtitles_enabled()
                && let Some(track) = self.cues(choice)
            {
                let end = track
                    .lines
                    .partition_point(|c| c.from_ms.saturating_add_signed(self.offset_ms) < to);
                for line in track.lines[..end].iter().rev() {
                    let until = line.to_ms.saturating_add_signed(self.offset_ms);
                    if until > from {
                        result.push(json!({
                            "from": line.from_ms.saturating_add_signed(self.offset_ms),
                            "to": until, "text": line.text.trim()
                        }));
                        if result.len() >= 256 {
                            break;
                        }
                    }
                }
            }
            result.reverse();
            result
        };
        json!({"from":from, "to":to, "style":self.danmaku_style(),
               "comments":comments, "primary":cues(self.primary), "secondary":cues(self.secondary)})
    }

    pub(crate) fn visible_danmaku(
        &self,
        surface: &crate::bindings::stage_surface::StageSurfaceStore,
    ) -> Vec<(String, f32, f32, u32)> {
        if self.danmaku_enabled()
            && let Some(stream) = self.comments.get()
        {
            return surface
                .positions()
                .filter_map(|v| stream.visible(v))
                .take(32)
                .collect();
        }
        Vec::new()
    }

    pub(crate) fn chapters_list(&self) -> &[VideoChapter] {
        self.chapters.get().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn danmaku_style(&self) -> DanmakuStyle {
        self.settings
            .get()
            .map_or_else(|| Style::read(&Value::Null), |prefs| prefs.style)
    }

    pub(crate) fn projection_json(&self) -> Value {
        fn load_error<T>(load: &Load<T>) -> String {
            match load {
                Load::Error(err) => {
                    let trimmed = err.trim();
                    let lower = trimmed.to_ascii_lowercase();
                    if lower.contains("://")
                        || lower.contains("token=")
                        || lower.contains("cookie")
                        || lower.contains("authorization")
                        || lower.contains("sessdata")
                        || trimmed.contains('\\')
                    {
                        "load_failed".to_owned()
                    } else {
                        trimmed.chars().take(200).collect()
                    }
                }
                _ => String::new(),
            }
        }
        fn choice_key(choice: Option<Choice>) -> Option<String> {
            match choice? {
                Choice::Online(index) => Some(format!("remote:{index}")),
                Choice::Lyrics => Some("lyrics".to_owned()),
                Choice::Translation => Some("translation".to_owned()),
            }
        }

        let cue_load = |choice: Option<Choice>| -> (&'static str, String) {
            let Some(Choice::Online(index)) = choice else {
                return ("idle", String::new());
            };
            let Some(remote) = self.catalog.get().and_then(|c| c.tracks.get(index)) else {
                return ("idle", String::new());
            };
            (remote.cues.status(), load_error(&remote.cues))
        };
        let (primary_cue_status, primary_cue_error) = cue_load(self.primary);
        let (secondary_cue_status, secondary_cue_error) = cue_load(self.secondary);

        let local = self.local();
        let mut choices = Vec::new();
        if let Some(lyrics) = local {
            choices.push(json!({
                "id": "lyrics",
                "kind": "lyrics",
                "index": Value::Null,
                "label": lyrics.label,
                "activePrimary": self.primary == Some(Choice::Lyrics),
                "activeSecondary": self.secondary == Some(Choice::Lyrics),
            }));
            if !lyrics.translation.lines.is_empty() {
                choices.push(json!({
                    "id": "translation",
                    "kind": "translation",
                    "index": Value::Null,
                    "label": "",
                    "activePrimary": self.primary == Some(Choice::Translation),
                    "activeSecondary": self.secondary == Some(Choice::Translation),
                }));
            }
        }
        if let Some(catalog) = self.catalog.get() {
            for (index, track) in catalog.tracks.iter().enumerate() {
                choices.push(json!({
                    "id": format!("remote:{index}"),
                    "kind": "remote",
                    "index": index,
                    "label": track.label,
                    "activePrimary": self.primary == Some(Choice::Online(index)),
                    "activeSecondary": self.secondary == Some(Choice::Online(index)),
                }));
            }
        }

        let secondary_cues = self.cues(self.secondary);
        let local_trans = local.map(|l| &l.translation);
        let cues: Vec<Value> = self
            .cues(self.primary)
            .map(|primary| {
                primary
                    .lines
                    .iter()
                    .enumerate()
                    .map(|(index, line)| {
                        let from_ms = line.from_ms.saturating_add_signed(self.offset_ms);
                        let to_ms = line.to_ms.saturating_add_signed(self.offset_ms);
                        let secondary_text =
                            secondary_cues.map_or("", |track| track.paired_text(line));
                        let local_translation = local_trans
                            .and_then(|tr| {
                                let start = tr.lines.partition_point(|l| l.from_ms < line.from_ms);
                                tr.lines[start..]
                                    .iter()
                                    .take_while(|other| other.from_ms == line.from_ms)
                                    .find(|item| {
                                        item.from_ms == line.from_ms && item.to_ms == line.to_ms
                                    })
                            })
                            .map_or("", |c| c.text.as_str());
                        json!({
                            "index": index,
                            "fromMs": from_ms,
                            "toMs": to_ms,
                            "text": line.text,
                            "secondaryText": secondary_text,
                            "localTranslation": local_translation,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let chapters: Vec<Value> = self
            .chapters_list()
            .iter()
            .enumerate()
            .map(|(index, chapter)| {
                json!({
                    "id": format!("chapter:{index}"),
                    "title": chapter.title,
                    "fromMs": chapter.from_ms,
                    "toMs": chapter.to_ms,
                    "coverAsset": "",
                })
            })
            .collect();

        let local_lyrics = local.map(|l| {
            json!({
                "label": l.label,
                "format": l.format,
                "lineCount": l.primary.lines.len(),
                "bilingual": !l.translation.lines.is_empty(),
                "version": l.updated_at,
            })
        });

        json!({
            "hasVideo": !self.media.video_id.is_empty(),
            "settingsStatus": self.settings.status(),
            "settingsError": load_error(&self.settings),
            "catalogStatus": self.catalog.status(),
            "catalogError": load_error(&self.catalog),
            "danmakuStatus": self.comments.status(),
            "danmakuError": load_error(&self.comments),
            "chaptersStatus": self.chapters.status(),
            "chaptersError": load_error(&self.chapters),
            "lyricsStatus": self.lyrics.status(),
            "lyricsError": load_error(&self.lyrics),
            "primaryCueStatus": primary_cue_status,
            "primaryCueError": primary_cue_error,
            "secondaryCueStatus": secondary_cue_status,
            "secondaryCueError": secondary_cue_error,
            "needLoginForSubtitles": self.catalog.get().is_some_and(|c| c.need_login),
            "danmakuEnabled": self.danmaku_enabled(),
            "subtitlesEnabled": self.subtitles_enabled(),
            "chaptersEnabled": self.chapters_enabled(),
            "danmakuCount": self.comments.get().map_or(0, Stream::len),
            "danmakuStyle": self.danmaku_style(),
            "primaryChoice": choice_key(self.primary),
            "secondaryChoice": choice_key(self.secondary),
            "choices": choices,
            "offsetMs": self.offset_ms,
            "cues": cues,
            "chapters": chapters,
            "localLyrics": local_lyrics,
            "editorBusy": self.editor.busy(),
            "editorNotice": self.editor.notice,
            "editorError": self.editor.error_message(),
            "editorRetryOp": self.editor.retry_op(),
        })
    }
}
