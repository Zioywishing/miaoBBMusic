//! Bind the owner-selected controls to the current media resources. Text and
//! errors from a remote catalog never enter the owner VM. Neither the decoder
//! clock nor a moving viewport invalidates this panel.
use super::controls::{Captions, TrackView, TrackWidget, seek_row};
use super::*;
use crate::model::{Action, Button};
use TrackWidget::{Buttons, Row, Text};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Panel {
    general: Vec<Part>,
    caption: Option<CaptionPlan>,
    chapters: Vec<Part>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Part {
    Manual {
        label: String,
    },
    Loading {
        label: String,
        source: Source,
        detail: String,
    },
    Failure {
        label: String,
        source: Source,
        detail: String,
    },
    Switches {
        items: Vec<Switch>,
    },
    Style {
        items: Vec<StyleKey>,
    },
    Text {
        label: String,
    },
    Refresh {
        title: String,
        label: String,
        detail: String,
    },
    Retry {
        label: String,
    },
    EmptyTrack {
        label: String,
        source: Source,
    },
    Job,
    Note,
    Local,
    Files,
    Lines,
    Chapters,
}
#[derive(Deserialize)]
struct Switch {
    key: Toggle,
    label: String,
    active: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Toggle {
    Danmaku,
    Subtitles,
    Chapters,
    ShowStyle,
}
impl Switch {
    fn bind(&self) -> Button {
        let key = match self.key {
            Toggle::Danmaku => "tracks.danmaku",
            Toggle::Subtitles => "tracks.subtitles",
            Toggle::Chapters => "tracks.chapters",
            Toggle::ShowStyle => "tracks.showStyle",
        };
        Button::new(
            &self.label,
            Action::Run(key, json!({"enabled":!self.active})),
        )
        .active(self.active)
    }
}
#[derive(Deserialize)]
struct StyleKey {
    key: String,
    label: String,
    active: bool,
}
#[derive(Deserialize)]
struct CaptionPlan {
    rows: Vec<Part>,
    files: Vec<LyricBinding>,
    local: Vec<LyricBinding>,
    edit: Vec<LyricBinding>,
    choices: Vec<Slot>,
    offsets: Vec<Offset>,
    shift: Shift,
    fetching: bool,
    login: bool,
    dual: bool,
    #[serde(rename = "localLabel")]
    local_label: String,
    translation: String,
    off: String,
    error: String,
    retry: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Slot {
    Local,
    Translation,
    Remote,
}
#[derive(Deserialize)]
struct Shift {
    text: String,
    synced: bool,
}
#[derive(Deserialize)]
struct Offset {
    label: String,
    ms: Option<i64>,
    page: Option<usize>,
    #[serde(default)]
    active: bool,
}
#[derive(Deserialize)]
pub(super) struct LyricBinding {
    pub label: String,
    pub op: String,
    pub input: Option<String>,
    pub confirm: Option<String>,
}
#[derive(Deserialize, Copy, Clone)]
#[serde(rename_all = "camelCase")]
enum Source {
    Settings,
    Catalog,
    Danmaku,
    Lyrics,
    Chapters,
    Primary,
    Secondary,
}
impl Source {
    fn name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::Catalog => "catalog",
            Self::Danmaku => "danmaku",
            Self::Lyrics => "lyrics",
            Self::Chapters => "chapters",
            Self::Primary => "primary",
            Self::Secondary => "secondary",
        }
    }
}
fn button(label: &str, target: &str) -> Button {
    Button::new(label, Action::Run("tracks.retry", json!({"target":target})))
}
fn row(title: String, meta: String, buttons: Vec<Button>) -> TrackWidget {
    let action = buttons
        .first()
        .map(|b| b.action.clone())
        .unwrap_or(Action::None);
    Row {
        title,
        meta,
        action,
        buttons,
    }
}

impl Tracks {
    fn online(&self, choice: Option<Choice>) -> Option<&data::Remote> {
        let Choice::Online(index) = choice? else {
            return None;
        };
        self.catalog.get()?.tracks.get(index)
    }
    fn request_panel(&self) -> Result<Panel> {
        let settings = self.settings.get();
        let local = self.local();
        let catalog = self.catalog.get();
        let cues = [self.primary, self.secondary].map(|choice| {
            self.online(choice).map(|t|
            json!({"state":t.cues.status(),"empty":t.cues.get().is_some_and(|c|c.lines.is_empty())})
        )
        });
        self.decide(json!({
            "type":"panel","settings":self.settings.status(),
            "danmaku":settings.is_some_and(|s|s.danmaku),"style":settings.map(|s|s.style),
            "chapters":self.chapters_enabled(),"subtitles":self.subtitles_enabled(),
            "catalog":self.catalog.status(),"comments":self.comments.status(),"chapterList":self.chapters.status(),
            "lyrics":self.lyrics.status(),"editor":self.editor.status(),"notice":!self.editor.notice.is_empty(),
            "local":local.is_some(),"bilingual":local.is_some_and(|l|!l.translation.lines.is_empty()),
            "login":catalog.is_some_and(|c|c.need_login),"remoteCount":catalog.map_or(0,|c|c.tracks.len()),
            "lines":self.cues(self.primary).map_or(0,|c|c.lines.len()),
            "emptyComments":self.comments.get().is_some_and(|c|c.len()==0),
            "emptyChapters":self.chapters.get().is_some_and(|c|c.is_empty()),"cues":cues
        }))
    }
    fn resource<'a>(&'a self, source: Source) -> (&'a str, &'a str) {
        fn reason<T>(state: &Load<T>) -> &str {
            match state {
                Load::Error(e) => e,
                _ => "",
            }
        }
        match source {
            Source::Settings => ("", reason(&self.settings)),
            Source::Catalog => ("", reason(&self.catalog)),
            Source::Danmaku => ("", reason(&self.comments)),
            Source::Chapters => ("", reason(&self.chapters)),
            Source::Lyrics => ("", reason(&self.lyrics)),
            Source::Primary | Source::Secondary => self
                .online(if matches!(source, Source::Primary) {
                    self.primary
                } else {
                    self.secondary
                })
                .map(|t| (t.label.as_str(), reason(&t.cues)))
                .unwrap_or_default(),
        }
    }
    fn bind_common(&self, part: &Part) -> Option<TrackWidget> {
        Some(match part {
            Part::Text { label } => Text(label.clone()),
            Part::Manual { label } => Buttons(vec![Button::new(
                label,
                Action::Run("tracks.manual", json!({})),
            )]),
            Part::Switches { items } => Buttons(items.iter().map(Switch::bind).collect()),
            Part::Style { items } => Buttons(
                items
                    .iter()
                    .map(|item| {
                        Button::new(
                            &item.label,
                            Action::Run("tracks.style", json!({"key":item.key})),
                        )
                        .active(item.active)
                    })
                    .collect(),
            ),
            Part::Loading {
                label,
                detail,
                source,
            } => row(
                format!("{}{label}", self.resource(*source).0),
                detail.clone(),
                vec![],
            ),
            Part::Failure {
                label,
                detail,
                source,
            } => {
                let (title, message) = self.resource(*source);
                let brief = message.split("http").next().unwrap_or_default().trim_end();
                row(
                    format!("{title}{label}"),
                    brief.chars().take(100).collect(),
                    vec![button(detail, source.name())],
                )
            }
            Part::EmptyTrack { label, source } => {
                Text(format!("{}{label}", self.resource(*source).0))
            }
            Part::Refresh {
                title,
                label,
                detail,
            } => row(title.clone(), detail.clone(), vec![button(label, "lyrics")]),
            Part::Retry { label } => Buttons(vec![button(label, "catalog")]),
            _ => return None,
        })
    }
    pub(crate) fn view(&self) -> TrackView {
        let mut view = TrackView::default();
        if self.media.video_id.is_empty() {
            return view;
        }
        let plan = match self.panel.get_or_init(|| self.request_panel()) {
            Ok(p) => p,
            Err(e) => {
                view.general.push(Text(e.clone()));
                return view;
            }
        };
        for part in &plan.general {
            if matches!(part, Part::Style { .. }) {
                view.style = self.settings.get().map(|s| s.style);
            }
            if let Some(item) = self.bind_common(part) {
                view.general.push(item)
            }
        }
        if self.settings.get().is_some_and(|s| s.danmaku) {
            view.danmaku_count = self.comments.get().map_or(0, Stream::len);
        }
        if let Some(plan) = &plan.caption {
            self.caption_controls(&mut view.captions, plan);
        }
        for part in &plan.chapters {
            if let Part::Chapters = part {
                if let Some(chapters) = self.chapters.get() {
                    view.chapters
                        .extend(chapters.iter().map(|v| seek_row(&v.title, v.from_ms, None)));
                }
            } else if let Some(item) = self.bind_common(part) {
                view.chapters.push(item)
            }
        }
        view
    }
    fn caption_controls(&self, view: &mut Captions, plan: &CaptionPlan) {
        view.login = plan.login;
        view.fetching_catalog = plan.fetching;
        let mut secondary = vec![
            Button::new(
                &plan.off,
                Action::Run("tracks.secondary", json!({"track":null})),
            )
            .active(self.secondary.is_none()),
        ];
        let mut bind = |label: &str, choice: Choice, key: Value, primary: bool| {
            let payload = json!({"track":key});
            if primary {
                view.primary.push(
                    Button::new(label, Action::Run("tracks.primary", payload.clone()))
                        .active(self.primary == Some(choice)),
                );
            }
            if plan.dual && self.primary != Some(choice) {
                secondary.push(
                    Button::new(label, Action::Run("tracks.secondary", payload))
                        .active(self.secondary == Some(choice)),
                );
            }
        };
        for source in &plan.choices {
            match source {
                Slot::Local => {
                    if let Some(local) = self.local() {
                        let label = if local.label.is_empty() || local.label == plan.local_label {
                            plan.local_label.clone()
                        } else {
                            format!("{} · {}", plan.local_label, local.label)
                        };
                        bind(&label, Choice::Lyrics, json!("lyrics"), true);
                    }
                }
                Slot::Translation => bind(
                    &plan.translation,
                    Choice::Translation,
                    json!("translation"),
                    false,
                ),
                Slot::Remote => {
                    if let Some(catalog) = self.catalog.get() {
                        for (i, t) in catalog.tracks.iter().enumerate() {
                            bind(&t.label, Choice::Online(i), json!(i), true)
                        }
                    }
                }
            }
        }
        if secondary.len() > 1 {
            view.secondary = secondary;
        }
        view.shift.clone_from(&plan.shift.text);
        view.synced = plan.shift.synced;
        view.offsets = plan
            .offsets
            .iter()
            .map(|o| {
                let action = if let Some(ms) = o.ms {
                    Action::Run("tracks.offset", json!({"ms":ms}))
                } else {
                    Action::Run("tracks.lines", json!({"page":o.page}))
                };
                Button::new(&o.label, action).active(o.active)
            })
            .collect();
        let out = &mut view.rows;
        for part in &plan.rows {
            match part {
                Part::Job => {
                    if let Some((reason, action)) = self.editor.failure() {
                        out.push(row(
                            plan.error.clone(),
                            reason.to_owned(),
                            vec![Button::new(&plan.retry, action)],
                        ));
                    }
                }
                Part::Note => out.push(Text(self.editor.notice.clone())),
                Part::Files => out.push(Buttons(
                    plan.files
                        .iter()
                        .map(|spec| self.lyric_button(spec, None, ""))
                        .collect(),
                )),
                Part::Local => {
                    if let Some(local) = self.local() {
                        let actions = plan
                            .local
                            .iter()
                            .map(|spec| self.lyric_button(spec, None, &local.label))
                            .collect();
                        out.push(row(
                            local.label.clone(),
                            format!(
                                "{} · {} 句",
                                local.format.to_ascii_uppercase(),
                                local.primary.lines.len()
                            ),
                            actions,
                        ));
                    }
                }
                Part::Lines => {
                    if let Some(cues) = self.cues(self.primary) {
                        let secondary = self.cues(self.secondary);
                        for (n, line) in cues.lines.iter().enumerate() {
                            let ms = line.from_ms.saturating_add_signed(self.offset_ms);
                            let end = line.to_ms.saturating_add_signed(self.offset_ms);
                            let translation = secondary.map_or("", |track| track.paired_text(line));
                            let mut item = seek_row(&line.text, ms, Some((end, translation)));
                            if !plan.edit.is_empty() {
                                self.line_controls(&mut item, n, line, &plan.edit);
                            }
                            out.push(item);
                        }
                    }
                }
                _ => {
                    if matches!(part, Part::Loading { .. }) {
                        view.loading = true;
                    }
                    if let Part::Failure { source, detail, .. } = part {
                        view.retry = Some(button(detail, source.name()));
                    }
                    if let Some(item) = self.bind_common(part) {
                        out.push(item);
                    }
                }
            }
        }
    }
}
