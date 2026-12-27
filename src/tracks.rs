//! Tracks for the current on-demand video part. NativeHost owns fetching and
//! storage. The app submits player preference changes via settings.update.
mod controls;
mod danmaku;
mod data;
mod format;
mod lyrics;
#[cfg(test)]
mod tests;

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

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Online(usize),
    Lyrics,
    Translation,
}

pub struct Tracks {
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
    show_style: bool,
    dirty: bool,
}

impl Tracks {
    pub fn new(host: Host, runtime: Handle) -> Self {
        Self {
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
            show_style: false,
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
        let wake = self.wake.clone();
        Load::start(&self.runtime, async move {
            let res = work.await;
            wake.wake();
            res
        })
    }

    pub(crate) fn has_unhooked_loading(&self) -> bool {
        let remote_loading = self.catalog.get().is_some_and(|cat| {
            cat.tracks
                .iter()
                .any(|t| matches!(t.cues, Load::Loading(_)))
        });
        remote_loading || self.editor.busy()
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
        let had_video = !self.media.video_id.is_empty();
        let wake = self.wake.clone();
        *self = Self::new(self.host.clone(), self.runtime.clone());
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
        let changed_subtitles = previous.is_some_and(|p| p.subtitles != next.subtitles);
        let changed_chapters = previous.is_some_and(|p| p.chapters != next.chapters);
        let changed_language = previous.is_some_and(|p| p.language != next.language);
        if changed_subtitles {
            self.subtitle_override = None;
            self.reset_selection();
            self.catalog = Load::Idle;
            self.lyrics = Load::Idle;
        } else if changed_language && matches!(self.primary, Some(Choice::Online(_))) {
            // A local lyrics selection is independent of the language setting.
            if let Some(index) = self.catalog.get().and_then(|c| c.preferred(&next.language))
                && self.primary != Some(Choice::Online(index))
            {
                self.primary = Some(Choice::Online(index));
                if self.secondary == self.primary {
                    self.secondary = None;
                }
                self.line_page = self.line_page.map(|_| 0);
            }
        }
        if changed_chapters {
            self.chapter_override = None;
            self.chapters = Load::Idle;
        }
        if !next.show_danmaku {
            self.comments = Load::Idle;
        }
        self.settings = Load::Ready(next);
        self.sync();
        self.dirty = true;
    }

    /// Drain once after a handled player action. Host snapshots and automatic
    /// track selection never enqueue settings writes.
    pub fn take_settings_patch(&mut self) -> Option<Value> {
        self.settings_patch.take()
    }

    fn reset_selection(&mut self) {
        self.primary = None;
        self.secondary = None;
        self.offset_ms = 0;
        self.line_page = self.line_page.map(|_| 0);
    }

    /// Report one change when controls or loaded data change. Frame timing
    /// remains entirely with the player's position_ms.
    pub fn poll(&mut self) -> bool {
        let mut changed = self.settings.poll();
        changed |= self.comments.poll();
        changed |= self.chapters.poll();
        changed |= self.lyrics.poll();
        changed |= self.poll_editor();
        if self.catalog.poll() {
            changed = true;
            // subtitles.list already includes the player-v2 chapter data.
            if self.chapters_enabled()
                && let Load::Ready(catalog) = &mut self.catalog
            {
                match &mut catalog.chapters {
                    Ok(list) => self.chapters = Load::Ready(std::mem::take(list)),
                    Err(error) if self.chapters.idle() => {
                        self.chapters = Load::Error(error.clone())
                    }
                    Err(_) => {}
                }
            }
        }
        if let Load::Ready(catalog) = &mut self.catalog {
            for track in &mut catalog.tracks {
                changed |= track.cues.poll();
            }
        }
        if changed {
            self.sync();
        }
        std::mem::take(&mut self.dirty) || changed
    }

    fn sync(&mut self) {
        let Some(prefs) = self.settings.get() else {
            return;
        };
        let subtitles = self.subtitles_enabled();
        let chapters = self.chapters_enabled();
        if prefs.danmaku {
            if self.comments.idle() {
                self.comments =
                    self.start_load(Stream::load(self.host.clone(), self.media.payload()));
            }
            if let Load::Ready(stream) = &mut self.comments {
                stream.layout(prefs.style, subtitles);
            }
        } else {
            self.comments.cancel();
        }

        if subtitles {
            if self.catalog.idle() {
                self.catalog = self.start_load(self.media.clone().catalog(self.host.clone()));
            }
            if self.lyrics.idle() {
                self.lyrics = self.start_load(self.media.clone().lyrics(self.host.clone()));
            }
            if self.primary.is_none() {
                if let Some(lyrics) = self.local() {
                    self.secondary =
                        (!lyrics.translation.lines.is_empty()).then_some(Choice::Translation);
                    self.primary = Some(Choice::Lyrics);
                } else if !matches!(self.lyrics, Load::Loading(_))
                    && let Some(catalog) = self.catalog.get()
                {
                    self.primary = catalog.preferred(&prefs.language).map(Choice::Online);
                }
            }
        } else {
            self.lyrics.cancel();
            if !chapters {
                self.catalog.cancel();
            }
        }

        // If only chapters are enabled, avoid listing or fetching subtitles.
        if !chapters {
            self.chapters.cancel();
        } else if self.chapters.idle() && !matches!(self.catalog, Load::Loading(_)) {
            self.chapters = self.start_load(self.media.clone().chapters(self.host.clone()));
        }

        if let Load::Ready(catalog) = &mut self.catalog {
            for (index, track) in catalog.tracks.iter_mut().enumerate() {
                let choice = Some(Choice::Online(index));
                if subtitles && (self.primary == choice || self.secondary == choice) {
                    if track.cues.idle() {
                        track.fetch(&self.runtime, &self.host);
                    }
                } else {
                    track.cues.cancel();
                }
            }
        }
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
