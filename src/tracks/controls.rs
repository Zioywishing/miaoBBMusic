use super::*;
use crate::model::{Action, Block, Button};

fn toggle(label: &str, method: &'static str, active: bool) -> Button {
    Button::new(label, Action::Run(method, json!({"enabled": !active}))).active(active)
}

fn retry_button(label: &str, target: &str) -> Button {
    Button::new(label, Action::Run("tracks.retry", json!({"target":target})))
}

fn status<T>(out: &mut Vec<Block>, label: &str, state: &Load<T>, target: &str) {
    match state {
        Load::Loading(_) => out.push(Block::Row {
            title: label.into(),
            meta: "正在加载…".into(),
            image: String::new(),
            action: Action::None,
            buttons: vec![],
        }),
        Load::Error(reason) => {
            // Host transport errors can contain a signed URL.
            let reason = reason.split("http").next().unwrap_or_default().trim_end();
            let retry = retry_button("重试", target);
            out.push(Block::Row {
                title: format!("{label}加载失败"),
                meta: reason.chars().take(100).collect(),
                image: String::new(),
                action: retry.action.clone(),
                buttons: vec![retry],
            });
        }
        _ => {}
    }
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

fn seek_row(title: &str, ms: u64, image: &str, cue: Option<(u64, &str)>) -> Block {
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
    Block::Row {
        title: title.to_owned(),
        meta,
        image: image.to_owned(),
        action: Action::Run("player.seek", payload),
        buttons: vec![],
    }
}

/// An ephemeral view of a single media binding. The catalog never receives
/// these controls. Both the reading column and drawer borrow the same view.
#[derive(Debug, Default)]
pub(crate) struct TrackView {
    pub general: Vec<Block>,
    pub captions: Captions,
    pub chapters: Vec<Block>,
    pub danmaku_count: usize,
    pub style: Option<Style>,
}
#[derive(Debug, Default)]
pub(crate) struct Captions {
    pub primary: Vec<Button>,
    pub secondary: Vec<Button>,
    pub offsets: Vec<Button>,
    pub rows: Vec<Block>,
    pub login: bool,
    pub fetching_catalog: bool,
    pub loading: bool,
    pub retry: Option<Button>,
}

impl Captions {
    fn status<T>(&mut self, name: &str, state: &Load<T>, target: &str) {
        if matches!(state, Load::Loading(_)) {
            self.loading = true;
        }
        if matches!(state, Load::Error(_)) {
            self.retry = Some(retry_button("重试", target));
        }
        status(&mut self.rows, name, state, target);
    }
}
impl Tracks {
    pub(crate) fn view(&self) -> TrackView {
        let mut view = TrackView::default();
        let out = &mut view.general;
        if self.media.video_id.is_empty() {
            return view;
        }
        let Some(prefs) = self.settings.get() else {
            status(out, "播放设置", &self.settings, "settings");
            if matches!(self.settings, Load::Error(_)) {
                out.push(Block::Buttons(vec![Button::new(
                    "手动选择",
                    Action::Run("tracks.manual", json!({})),
                )]));
            }
            return view;
        };

        let mut switches = vec![
            toggle("弹幕", "tracks.danmaku", prefs.danmaku),
            toggle("字幕与歌词", "tracks.subtitles", self.subtitles_enabled()),
            toggle("章节", "tracks.chapters", self.chapters_enabled()),
        ];
        if prefs.danmaku || self.show_style {
            switches.push(toggle("弹幕设置", "tracks.showStyle", self.show_style));
        }
        out.push(Block::Buttons(switches));

        if prefs.danmaku {
            status(out, "弹幕", &self.comments, "danmaku");
            if let Some(stream) = self.comments.get() {
                view.danmaku_count = stream.len();
                if stream.len() == 0 {
                    out.push(Block::Empty("暂无可显示的弹幕".into()));
                }
            }
        }
        if self.show_style {
            let style = prefs.style;
            view.style = Some(style);
            let option = |label: &str, key: &str| {
                Button::new(label, Action::Run("tracks.style", json!({"key":key})))
            };
            out.push(Block::Buttons(vec![
                option("滚动", "scroll").active(style.scroll),
                option("顶部", "top").active(style.top),
                option("底部", "bottom").active(style.bottom),
                option("防重叠", "overlap").active(style.prevent_overlap),
            ]));
            out.push(Block::Buttons(vec![
                option(&format!("不透明度 {:.0}%", style.opacity * 100.), "opacity"),
                option(&format!("范围 {:.0}%", style.area * 100.), "area"),
                option(&format!("字号 {}", style.font_size), "fontSize"),
                option(&format!("速度 {}×", style.speed), "speed"),
            ]));
        }

        if self.subtitles_enabled() {
            self.caption_controls(&mut view.captions);
        }
        if self.chapters_enabled() {
            let out = &mut view.chapters;
            if self.chapters.idle() {
                status(out, "章节", &self.catalog, "catalog");
            } else {
                status(out, "章节", &self.chapters, "chapters");
            }
            if let Some(chapters) = self.chapters.get() {
                if chapters.is_empty() {
                    out.push(Block::Empty("此分 P 暂无章节".into()));
                }
                for chapter in chapters {
                    out.push(seek_row(
                        &chapter.title,
                        chapter.from_ms,
                        chapter.img_url.as_deref().unwrap_or(""),
                        None,
                    ));
                }
            }
        }
        view
    }

    fn caption_controls(&self, view: &mut Captions) {
        view.fetching_catalog = matches!(self.catalog, Load::Loading(_));
        view.status("在线字幕", &self.catalog, "catalog");
        view.status("本地歌词", &self.lyrics, "lyrics");
        let out = &mut view.rows;
        let mut primary = vec![];
        let mut secondary = vec![
            Button::new(
                "关闭双语",
                Action::Run("tracks.secondary", json!({"track": null})),
            )
            .active(self.secondary.is_none()),
        ];
        let mut add = |label: &str, choice: Choice, key: Value| {
            let payload = json!({"track": key});
            if choice != Choice::Translation {
                primary.push(
                    Button::new(label, Action::Run("tracks.primary", payload.clone()))
                        .active(self.primary == Some(choice)),
                );
            }
            if self.primary.is_some() && self.primary != Some(choice) {
                secondary.push(
                    Button::new(label, Action::Run("tracks.secondary", payload))
                        .active(self.secondary == Some(choice)),
                );
            }
        };
        if let Some(lyrics) = self.local() {
            let label = if lyrics.label.is_empty() || lyrics.label == "本地歌词" {
                "本地歌词".into()
            } else {
                format!("本地歌词 · {}", lyrics.label)
            };
            add(&label, Choice::Lyrics, json!("lyrics"));
            if self.primary == Some(Choice::Lyrics) && !lyrics.translation.lines.is_empty() {
                add("本地译文", Choice::Translation, json!("translation"));
            }
        }
        if let Some(catalog) = self.catalog.get() {
            for (i, track) in catalog.tracks.iter().enumerate() {
                add(&track.label, Choice::Online(i), json!(i));
            }
            if catalog.need_login {
                view.login = true;
                out.push(Block::Text("请登录后重新获取在线字幕".into()));
            } else if catalog.tracks.is_empty() {
                out.push(Block::Empty("此分 P 暂无在线字幕".into()));
            }
        }
        view.primary = primary;
        if secondary.len() > 1 {
            view.secondary = secondary;
        }
        self.lyric_controls(out);
        if !self.editor.busy() && matches!(self.lyrics, Load::Ready(_)) && self.local().is_none() {
            let refresh = retry_button("重新读取", "lyrics");
            out.push(Block::Row {
                title: "本地歌词".into(),
                meta: "此分 P 暂未保存本地歌词".into(),
                image: String::new(),
                action: refresh.action.clone(),
                buttons: vec![refresh],
            });
        }
        if self
            .catalog
            .get()
            .is_some_and(|c| c.tracks.is_empty() || c.need_login)
        {
            out.push(Block::Buttons(vec![retry_button(
                "重新获取字幕",
                "catalog",
            )]));
        }

        for (choice, target) in [(self.primary, "primary"), (self.secondary, "secondary")] {
            if let Some(Choice::Online(index)) = choice
                && let Some(track) = self.catalog.get().and_then(|c| c.tracks.get(index))
            {
                view.status(&track.label, &track.cues, target);
                if track.cues.get().is_some_and(|c| c.lines.is_empty()) {
                    view.rows
                        .push(Block::Empty(format!("{} 没有字幕内容", track.label)));
                }
            }
        }
        if self.primary.is_none() {
            return;
        }
        let offset = |label: &str, ms: i64| {
            Button::new(label, Action::Run("tracks.offset", json!({"ms":ms})))
        };
        let reset = if self.offset_ms == 0 {
            "已同步".into()
        } else {
            format!("复位（{:+.1} 秒）", self.offset_ms as f32 / 1000.)
        };
        let mut controls = vec![
            offset("提前 0.5 秒", self.offset_ms - 500),
            offset(&reset, 0),
            offset("延后 0.5 秒", self.offset_ms + 500),
        ];
        let Some(cues) = self.cues(self.primary).filter(|c| !c.lines.is_empty()) else {
            view.offsets = controls;
            return;
        };
        let page = |label: &str, index: Option<usize>| {
            Button::new(label, Action::Run("tracks.lines", json!({"page":index})))
        };
        if self.line_page.is_some() {
            controls.push(page("收起逐句列表", None).active(true));
        } else {
            controls.push(page(&format!("逐句查看 · {}", cues.lines.len()), Some(0)));
        }
        view.offsets = controls;
        if self.line_page.is_some() {
            let secondary = self.cues(self.secondary);
            for (n, line) in cues.lines.iter().enumerate() {
                let ms = line.from_ms.saturating_add_signed(self.offset_ms);
                let end = line.to_ms.saturating_add_signed(self.offset_ms);
                let translation = secondary.map_or("", |track| track.paired_text(line));
                let mut row = seek_row(&line.text, ms, "", Some((end, translation)));
                if self.primary == Some(Choice::Lyrics) {
                    self.line_controls(&mut row, n, line);
                }
                view.rows.push(row);
            }
        }
    }

    pub fn handle(&mut self, method: &str, payload: Value) -> Result<()> {
        if self.media.video_id.is_empty() {
            return Err("尚未打开视频".into());
        }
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
        if let Some(active) = plan.show_style {
            self.show_style = active
        }
        if let Some(active) = plan.subtitles {
            self.subtitle_override = Some(active)
        }
        if let Some(active) = plan.chapters {
            self.chapter_override = Some(active)
        }
        if plan.manual {
            self.settings = Load::Ready(Settings::read(&Value::Null))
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
    show_style: Option<bool>,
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
