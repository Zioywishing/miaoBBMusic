//! The VM runs synchronously on the UI owner, only for actions and changes
//! to resource state. Native requests hold a host and a target, never a VM.
use super::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Serialize, Deserialize)]
pub(super) struct Selection {
    primary: Option<Choice>,
    secondary: Option<Choice>,
    offset: i64,
    page: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreferencesPlan {
    selection: Selection,
    reset_subtitles: bool,
    reset_chapters: bool,
    reset_comments: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Demand {
    Start,
    Cancel,
    Keep,
}

#[derive(Deserialize)]
struct Plan {
    selection: Selection,
    catalog: Demand,
    lyrics: Demand,
    comments: Demand,
    chapters: Demand,
    reuse: bool,
    cues: Vec<Demand>,
    filter: danmaku::Filter,
}

impl Demand {
    fn apply<T: Send + 'static>(self, load: &mut Load<T>, start: impl FnOnce() -> Load<T>) {
        match self {
            Self::Start => *load = start(),
            Self::Cancel => load.cancel(),
            Self::Keep => {}
        }
    }
}

// Language tags and action keys are protocol tokens. Discard malformed
// values instead of passing arbitrary strings through to the owner VM.
pub(super) fn token(value: &str) -> &str {
    if value.len() <= 64
        && value
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || matches!(x, b'-' | b'_'))
    {
        value
    } else {
        ""
    }
}

impl Settings {
    fn project(&self) -> Value {
        json!({"language":token(&self.language),"subtitles":self.subtitles,
            "chapters":self.chapters,"showDanmaku":self.show_danmaku,"danmaku":self.danmaku})
    }
}

impl Tracks {
    pub(super) fn decide<T: DeserializeOwned>(&self, event: Value) -> Result<T> {
        self.program
            .tracks(&event)
            .map_err(|_| "播放轨道策略执行失败，请重试".to_owned())
    }
    pub(super) fn selection(&self) -> Selection {
        Selection {
            primary: self.primary,
            secondary: self.secondary,
            offset: self.offset_ms,
            page: self.line_page,
        }
    }
    pub(super) fn select(&mut self, selection: Selection) {
        self.primary = selection.primary;
        self.secondary = selection.secondary;
        self.line_page = selection.page;
        self.offset_ms = selection.offset;
    }
    fn remotes(&self) -> Vec<Value> {
        self.catalog
            .get()
            .into_iter()
            .flat_map(|c| &c.tracks)
            .map(|t| json!({"language":token(&t.language),"ai":t.ai,"state":t.cues.status()}))
            .collect()
    }
    pub(super) fn resources(&self) -> Value {
        json!({"catalog":self.catalog.status(),"chapters":self.chapters.status(),
            "comments":self.comments.status(),"lyrics":self.lyrics.status(),
            "local":self.local().is_some(),"bilingual":self.local().is_some_and(|l|!l.translation.lines.is_empty()),
            "tracks":self.remotes()})
    }
    pub(super) fn preferences(&self) -> Option<Value> {
        let mut p = self.settings.get()?.project();
        p["subtitles"] = json!(self.subtitles_enabled());
        p["chapters"] = json!(self.chapters_enabled());
        Some(p)
    }
    pub(super) fn update_preferences(&mut self, next: Settings) -> Result<()> {
        let plan:PreferencesPlan=self.decide(json!({"type":"settings","selection":self.selection(),
            "previous":self.settings.get().map(Settings::project),"next":next.project(),"tracks":self.remotes()}))?;
        self.select(plan.selection);
        if plan.reset_subtitles {
            self.subtitle_override = None;
            self.catalog = Load::Idle;
            self.lyrics = Load::Idle;
        }
        if plan.reset_chapters {
            self.chapter_override = None;
            self.chapters = Load::Idle;
        }
        if plan.reset_comments {
            self.comments = Load::Idle;
        }
        self.settings = Load::Ready(next);
        self.sync(false)
    }

    pub(super) fn sync(&mut self, catalog_changed: bool) -> Result<()> {
        let Some(prefs) = self.settings.get() else {
            return Ok(());
        };
        let style = prefs.style;
        let chapter_result = self
            .catalog
            .get()
            .filter(|_| catalog_changed)
            .map(|c| if c.chapters.is_ok() { "ready" } else { "error" });
        let plan:Plan=self.decide(json!({"type":"sync","preferences":self.preferences(),
            "resources":self.resources(),"selection":self.selection(),"chapterResult":chapter_result}))?;
        if plan.cues.len() != self.catalog.get().map_or(0, |c| c.tracks.len()) {
            return Err("字幕列表已变化，请重试".into());
        }
        self.select(plan.selection);
        let (runtime, host, wake, media) = (&self.runtime, &self.host, &self.wake, &self.media);
        plan.comments.apply(&mut self.comments, || {
            Load::start(
                runtime,
                wake.clone(),
                Stream::load(host.clone(), media.payload(), plan.filter),
            )
        });
        plan.catalog.apply(&mut self.catalog, || {
            Load::start(runtime, wake.clone(), media.clone().catalog(host.clone()))
        });
        plan.lyrics.apply(&mut self.lyrics, || {
            Load::start(runtime, wake.clone(), media.clone().lyrics(host.clone()))
        });
        plan.chapters.apply(&mut self.chapters, || {
            Load::start(runtime, wake.clone(), media.clone().chapters(host.clone()))
        });
        if let Load::Ready(catalog) = &mut self.catalog {
            if plan.reuse {
                self.chapters = match &mut catalog.chapters {
                    Ok(list) => Load::Ready(std::mem::take(list)),
                    Err(error) => Load::Error(error.clone()),
                };
            }
            for (track, demand) in catalog.tracks.iter_mut().zip(plan.cues) {
                match demand {
                    Demand::Start => track.fetch(runtime, host, wake),
                    Demand::Cancel => track.cues.cancel(),
                    Demand::Keep => {}
                }
            }
        }
        let subtitles = self.subtitles_enabled();
        if self.danmaku_enabled()
            && let Load::Ready(stream) = &mut self.comments
        {
            stream.layout(style, subtitles);
        }
        Ok(())
    }
    pub(crate) fn should_flush(&self, saving: bool, pending: bool) -> Result<bool> {
        self.decide(json!({"type":"flush","saving":saving,"pending":pending}))
    }
}
