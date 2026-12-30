//! Tracks for the current on-demand video part. NativeHost owns fetching and
//! storage. The app submits player preference changes via settings.update.
mod controls;
pub(crate) use controls::{TrackView, TrackWidget};
mod panel;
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

impl Settings {
    fn read(settings: &Value) -> Self {
        let dm = &settings["danmaku"];
        let show_danmaku = settings["showDanmaku"] == true;
        Self {
            subtitles: settings["showSubtitles"]
                .as_bool()
                .or_else(|| settings["subtitleEnabled"].as_bool())
                .unwrap_or(false),
            show_danmaku,
            danmaku: show_danmaku && dm["enabled"] != false,
            chapters: settings["showVideoChapters"] == true,
            language: settings["subtitlePreferredLan"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("zh-CN")
                .into(),
            style: Style::read(dm),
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
    primary: Option<Choice>,
    secondary: Option<Choice>,
    offset_ms: i64,
    line_page: Option<usize>,
    dirty: bool,
    panel: std::cell::OnceCell<Result<panel::Panel>>,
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
            primary: None,
            secondary: None,
            offset_ms: 0,
            line_page: None,
            dirty: false,
            panel: Default::default(),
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

    fn load_settings(&mut self) {
        let host = self.host.clone();
        self.settings = self.start_load(async move {
            let snapshot = call(&host, "app.getCoreSnapshot", json!({})).await?;
            if !snapshot["settings"].is_object() {
                return Err("无法读取播放设置".into());
            }
            Ok(Settings::read(&snapshot["settings"]))
        });
    }

    /// Accept a full snapshot.settings or the direct settings.update result.
    /// Replacing Load also drops any older in-flight snapshot from open().
    pub fn apply_settings(&mut self, settings: &Value) {
        if self.media.video_id.is_empty() || !settings.is_object() {
            return;
        }
        let next = Settings::read(settings);
        let previous = self.settings.get();
        if previous == Some(&next) {
            return;
        }
        self.panel.take();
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
        if changed {
            self.panel.take();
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

    /// Logical pixels for the canvas. Lane spacing uses the same size.
    pub fn danmaku_font_size(&self) -> f32 {
        self.settings
            .get()
            .map_or(danmaku::DEFAULT_FONT_SIZE, |prefs| prefs.style.font_size)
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

    /// (text, center x, center y, ARGB). Coordinates are normalized to the
    /// video rectangle. The canvas clips the glyphs at the edges.
    pub fn danmaku(&self, position_ms: u64) -> Vec<(String, f32, f32, u32)> {
        if self.danmaku_enabled()
            && let Some(comments) = self.comments.get()
        {
            comments.at(position_ms)
        } else {
            Vec::new()
        }
    }
}
