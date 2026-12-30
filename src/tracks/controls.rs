use super::*;
use crate::model::{Action, Button};

/// Bound, ephemeral media resources for the two subtitle viewports.
/// The TS track panel owns order, captions, visibility and operations.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TrackWidget {
    Text(String),
    Buttons(Vec<Button>),
    Row {
        title: String,
        meta: String,
        action: Action,
        buttons: Vec<Button>,
    },
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

pub(super) fn seek_row(title: &str, ms: u64, cue: Option<(u64, &str)>) -> TrackWidget {
    let mut meta = clock(ms);
    let payload = if let Some((end, secondary)) = cue {
        if !secondary.is_empty() {
            meta.push_str(" · ");
            meta.push_str(secondary);
        }
        json!({"ms": ms, "endMs": end, "secondaryText": secondary})
    } else {
        json!({"ms": ms})
    };
    TrackWidget::Row {
        title: title.to_owned(),
        meta,
        action: Action::Run("player.seek", payload),
        buttons: vec![],
    }
}

/// An ephemeral view of a single media binding. The catalog never receives
/// these controls. Both the reading column and drawer borrow the same view.
#[derive(Debug, Default)]
pub(crate) struct TrackView {
    pub general: Vec<TrackWidget>,
    pub captions: Captions,
    pub chapters: Vec<TrackWidget>,
    pub danmaku_count: usize,
    pub style: Option<Style>,
}
#[derive(Debug, Default)]
pub(crate) struct Captions {
    pub primary: Vec<Button>,
    pub secondary: Vec<Button>,
    pub offsets: Vec<Button>,
    pub shift: String,
    pub synced: bool,
    pub rows: Vec<TrackWidget>,
    pub login: bool,
    pub fetching_catalog: bool,
    pub loading: bool,
    pub retry: Option<Button>,
}

impl Tracks {
    pub fn handle(&mut self, method: &str, payload: Value) -> Result<()> {
        if self.media.video_id.is_empty() {
            return Err("尚未打开视频".into());
        }
        self.panel.take();
        if method == "tracks.lyrics" {
            self.edit_lyrics(payload)?;
        } else {
            let prefs = self.settings.get();
            let plan:Command=self.decide(json!({
                "type":"command","method":planner::token(method.strip_prefix("tracks.").unwrap_or("")),
                "args":arguments(&payload),"empty":payload.is_null()||payload.as_object().is_some_and(|o|o.is_empty()),
                "preferences":self.preferences(),"settings":self.settings.status(),
                "resources":self.resources(),"busy":self.editor.busy(),"needLogin":self.catalog.get().is_some_and(|c|c.need_login),
                "style":prefs.map(|p|p.style),
                "lines":self.cues(self.primary).map_or(0,|c|c.lines.len()),
                "defaultSubtitles":prefs.is_some_and(|p|p.subtitles),
            }))?;
            self.execute(plan)?;
        }
        self.dirty = true;
        self.sync(false)
    }

    fn execute(&mut self, plan: Command) -> Result<()> {
        if let Some(message) = plan.error {
            return Err(message);
        }
        if let Some(selection) = plan.selection {
            self.select(selection)
        }
        if let Some(active) = plan.subtitles {
            self.subtitle_override = Some(active)
        }
        if let Some(active) = plan.chapters {
            self.chapter_override = Some(active)
        }
        if plan.manual {
            self.settings = Load::Ready(self.current_preferences(true)?)
        }
        if let Some(target) = plan.retry {
            match target {
                Retry::Settings => self.load_settings(),
                Retry::Danmaku => self.comments = Load::Idle,
                Retry::Catalog => self.catalog = Load::Idle,
                Retry::Chapters => self.chapters = Load::Idle,
                Retry::Lyrics => self.lyrics = Load::Idle,
            }
        }
        if let Some(index) = plan.cue {
            let Load::Ready(catalog) = &mut self.catalog else {
                return Err("字幕列表已变化".into());
            };
            catalog.tracks.get_mut(index).ok_or("字幕列表已变化")?.cues = Load::Idle;
        }
        if let Load::Ready(prefs) = &mut self.settings {
            if let Some(style) = plan.style {
                prefs.style = style
            }
            if let Some(enabled) = plan.danmaku {
                prefs.danmaku = enabled
            }
            if let Some(patch) = plan.patch {
                let pending = self.settings_patch.get_or_insert_with(|| json!({}));
                if let Some(language) = patch.subtitle_preferred_lan {
                    pending["subtitlePreferredLan"] = json!(language);
                    prefs.language = language;
                }
                if let Some(style) = patch.danmaku {
                    pending["danmaku"] = json!(style);
                }
            }
        }
        Ok(())
    }
}

// Preserve absent, explicit null and invalid values as distinct states.
// Never serialize the original action (it may contain a file or document).
fn arguments(payload: &Value) -> Value {
    let mut args = json!({});
    for key in ["enabled", "page", "track", "key", "target", "value", "ms"] {
        let Some(value) = payload.get(key) else {
            continue;
        };
        args[key] = match (key, value) {
            ("key" | "target" | "track", Value::String(s)) => json!(planner::token(s)),
            ("value" | "enabled", Value::Bool(_)) | ("page" | "track", Value::Null) => {
                value.clone()
            }
            ("ms", _) if value.is_i64() => json!(
                value
                    .as_i64()
                    .unwrap()
                    .clamp(i32::MIN.into(), i32::MAX.into())
            ),
            ("page" | "track", _) if value.as_u64().is_some_and(|n| n <= 9_007_199_254_740_991) => {
                value.clone()
            }
            ("value", _)
                if value
                    .as_f64()
                    .is_some_and(|n| n.abs() <= 9_007_199_254_740_991.) =>
            {
                value.clone()
            }
            _ => json!({}),
        }
    }
    args
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum Retry {
    Settings,
    Danmaku,
    Chapters,
    Catalog,
    Lyrics,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Command {
    error: Option<String>,
    selection: Option<planner::Selection>,
    subtitles: Option<bool>,
    chapters: Option<bool>,
    #[serde(default)]
    manual: bool,
    retry: Option<Retry>,
    cue: Option<usize>,
    danmaku: Option<bool>,
    style: Option<Style>,
    patch: Option<Patch>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Patch {
    subtitle_preferred_lan: Option<String>,
    danmaku: Option<StoredStyle>,
}

// NativeHost stores these fields as floating point even for whole presets.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredStyle {
    enabled: bool,
    opacity: f64,
    area: f64,
    font_size: f64,
    speed: f64,
    block_scroll: bool,
    block_top: bool,
    block_bottom: bool,
    prevent_overlap: bool,
}
