use super::*;
use crate::model::{Action, Block, Button};

const PAGE_SIZE: usize = 20;
const OFFSET_LIMIT: i64 = 5000;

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

impl Tracks {
    pub fn blocks(&self) -> Vec<Block> {
        let mut out = Vec::new();
        if self.media.video_id.is_empty() {
            return out;
        }
        let Some(prefs) = self.settings.get() else {
            status(&mut out, "播放设置", &self.settings, "settings");
            if matches!(self.settings, Load::Error(_)) {
                out.push(Block::Buttons(vec![Button::new(
                    "手动选择",
                    Action::Run("tracks.manual", json!({})),
                )]));
            }
            return out;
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
            status(&mut out, "弹幕", &self.comments, "danmaku");
            if let Some(stream) = self.comments.get() {
                if stream.len() == 0 {
                    out.push(Block::Empty("暂无可显示的弹幕".into()));
                } else if self.show_style {
                    out.push(Block::Section(format!("弹幕 · {} 条", stream.len())));
                }
            }
        }
        if self.show_style {
            let style = prefs.style;
            let option = |label: &str, key: &str| {
                Button::new(label, Action::Run("tracks.style", json!({"key":key})))
            };
            out.push(Block::Buttons(vec![
                option("滚动", "scroll").active(style.scroll),
                option("顶部", "top").active(style.top),
                option("底部", "bottom").active(style.bottom),
                option("防重叠", "overlap").active(style.prevent_overlap),
            ]));
            // The drawer reads the final token, with units only for % and ×.
            out.push(Block::Buttons(vec![
                option(&format!("不透明度 {:.0}%", style.opacity * 100.), "opacity"),
                option(&format!("范围 {:.0}%", style.area * 100.), "area"),
                option(&format!("字号 {}", style.font_size), "fontSize"),
                option(&format!("速度 {}×", style.speed), "speed"),
            ]));
        }

        if self.subtitles_enabled() {
            self.subtitle_blocks(&mut out);
        }
        if self.chapters_enabled() {
            out.push(Block::Section("章节".into()));
            if self.chapters.idle() {
                status(&mut out, "章节", &self.catalog, "catalog");
            } else {
                status(&mut out, "章节", &self.chapters, "chapters");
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
        out
    }

    fn subtitle_blocks(&self, out: &mut Vec<Block>) {
        out.push(Block::Section("字幕与歌词".into()));
        status(out, "在线字幕", &self.catalog, "catalog");
        status(out, "本地歌词", &self.lyrics, "lyrics");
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
                out.push(Block::Text("请登录后重新获取在线字幕".into()));
            } else if catalog.tracks.is_empty() {
                out.push(Block::Empty("此分 P 暂无在线字幕".into()));
            }
        }
        if !primary.is_empty() {
            out.push(Block::Buttons(primary));
        }
        if secondary.len() > 1 {
            out.push(Block::Section("第二字幕".into()));
            out.push(Block::Buttons(secondary));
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
                status(out, &track.label, &track.cues, target);
                if track.cues.get().is_some_and(|c| c.lines.is_empty()) {
                    out.push(Block::Empty(format!("{} 没有字幕内容", track.label)));
                }
            }
        }
        if self.primary.is_none() {
            return;
        }
        let offset = |label: &str, ms: i64| {
            Button::new(
                label,
                Action::Run(
                    "tracks.offset",
                    json!({"ms":ms.clamp(-OFFSET_LIMIT, OFFSET_LIMIT)}),
                ),
            )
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
            out.push(Block::Buttons(controls));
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
        out.push(Block::Buttons(controls));
        if let Some(index) = self.line_page {
            let mut navigation = Vec::new();
            if index > 0 {
                navigation.push(page("上一页", Some(index - 1)))
            }
            if (index + 1) * PAGE_SIZE < cues.lines.len() {
                navigation.push(page("下一页", Some(index + 1)));
            }
            if !navigation.is_empty() {
                out.push(Block::Buttons(navigation));
            }
            let secondary = self.cues(self.secondary);
            for (n, line) in cues
                .lines
                .iter()
                .enumerate()
                .skip(index * PAGE_SIZE)
                .take(PAGE_SIZE)
            {
                let ms = line.from_ms.saturating_add_signed(self.offset_ms);
                let end = line.to_ms.saturating_add_signed(self.offset_ms);
                let translation = secondary.map_or("", |track| track.paired_text(line));
                let mut row = seek_row(&line.text, ms, "", Some((end, translation)));
                if self.primary == Some(Choice::Lyrics) {
                    self.line_controls(&mut row, n, line);
                }
                out.push(row);
            }
        }
    }

    pub fn handle(&mut self, method: &str, payload: Value) -> Result<()> {
        if self.media.video_id.is_empty() {
            return Err("尚未打开视频".into());
        }
        if method == "tracks.lyrics" {
            self.edit_lyrics(payload)?;
        } else if method == "tracks.retry" {
            self.retry(payload["target"].as_str().unwrap_or_default())?;
        } else if method == "tracks.manual" && matches!(self.settings, Load::Error(_)) {
            self.settings = Load::Ready(Settings::read(&Value::Null));
        } else {
            self.option(method, &payload)?;
        }
        self.sync();
        self.dirty = true;
        Ok(())
    }

    fn option(&mut self, method: &str, payload: &Value) -> Result<()> {
        // Toolbar shortcuts toggle the current value. Buttons carry an explicit
        // target state so repeated taps on a stale row remain idempotent.
        let enabled = |current: bool| match payload.get("enabled") {
            Some(flag) => flag.as_bool().ok_or("无效的开关状态"),
            None if payload.is_null() || payload.as_object().is_some_and(|o| o.is_empty()) => {
                Ok(!current)
            }
            None => Err("缺少开关状态"),
        };
        // Opening the drawer can race the settings response, the track list
        // and the cues. Remember the requested view without enabling playback.
        if method == "tracks.showStyle" {
            self.show_style = enabled(self.show_style)?;
            return Ok(());
        }
        if method == "tracks.lines" {
            self.line_page = match payload.get("page") {
                Some(Value::Null) => None,
                Some(page) => {
                    let pages = self
                        .cues(self.primary)
                        .map_or(0, |c| c.lines.len().div_ceil(PAGE_SIZE));
                    Some(
                        page.as_u64()
                            .and_then(|v| usize::try_from(v).ok())
                            .filter(|&i| i == 0 || i < pages)
                            .ok_or("无效的页码")?,
                    )
                }
                None => enabled(self.line_page.is_some())?.then_some(0),
            };
            return Ok(());
        }
        let Load::Ready(prefs) = &mut self.settings else {
            return Err("请先读取播放设置".into());
        };
        match method {
            "tracks.danmaku" | "tracks.style" => {
                let previous = (prefs.danmaku, prefs.style);
                if method == "tracks.danmaku" {
                    prefs.danmaku = enabled(prefs.danmaku)?;
                } else {
                    prefs.style.change(payload)?;
                    self.show_style = true;
                }
                // The in-player toggle only controls danmaku.enabled. The
                // global feature switch belongs to the settings page.
                if prefs.show_danmaku && previous != (prefs.danmaku, prefs.style) {
                    self.settings_patch.get_or_insert_with(|| json!({}))["danmaku"] =
                        prefs.style.settings(prefs.danmaku);
                }
            }
            "tracks.subtitles" => {
                let active = enabled(self.subtitle_override.unwrap_or(prefs.subtitles))?;
                self.subtitle_override = Some(active);
                if !active {
                    self.reset_selection();
                }
            }
            "tracks.chapters" => {
                self.chapter_override =
                    Some(enabled(self.chapter_override.unwrap_or(prefs.chapters))?);
            }
            "tracks.offset" => {
                self.offset_ms = payload["ms"]
                    .as_i64()
                    .ok_or("无效的时间偏移")?
                    .clamp(-OFFSET_LIMIT, OFFSET_LIMIT);
            }
            "tracks.primary" | "tracks.secondary" => {
                let secondary = method == "tracks.secondary";
                let key = payload.get("track").ok_or("缺少字幕轨道")?;
                if key.is_null() && secondary {
                    self.secondary = None;
                    return Ok(());
                }
                let choice = match key.as_str() {
                    Some("lyrics") if self.local().is_some() => Choice::Lyrics,
                    Some("translation")
                        if secondary
                            && self.primary == Some(Choice::Lyrics)
                            && self
                                .local()
                                .is_some_and(|l| !l.translation.lines.is_empty()) =>
                    {
                        Choice::Translation
                    }
                    _ => Choice::Online(
                        key.as_u64()
                            .and_then(|v| usize::try_from(v).ok())
                            .filter(|&i| self.catalog.get().is_some_and(|c| i < c.tracks.len()))
                            .ok_or("找不到该字幕轨道")?,
                    ),
                };
                if secondary {
                    if self.primary.is_none() || self.primary == Some(choice) {
                        return Err("请选择不同的第二字幕".into());
                    }
                    self.secondary = Some(choice);
                } else if self.primary != Some(choice) {
                    self.primary = Some(choice);
                    self.line_page = self.line_page.map(|_| 0);
                    if choice == Choice::Lyrics {
                        self.secondary = self
                            .local()
                            .filter(|l| !l.translation.lines.is_empty())
                            .map(|_| Choice::Translation);
                    } else if self.secondary == Some(choice)
                        || self.secondary == Some(Choice::Translation)
                    {
                        self.secondary = None;
                    }
                }
                // Only an explicit online primary selection is a language
                // preference. Preserve the original language tag's case.
                if !secondary
                    && let Choice::Online(index) = choice
                    && let Some(track) = self.catalog.get().and_then(|c| c.tracks.get(index))
                    && let Load::Ready(prefs) = &mut self.settings
                    && prefs.subtitles
                    && !track.language.is_empty()
                    && prefs.language != track.language
                {
                    prefs.language.clone_from(&track.language);
                    self.settings_patch.get_or_insert_with(|| json!({}))["subtitlePreferredLan"] =
                        json!(track.language);
                }
            }
            _ => return Err("未知的播放轨道操作".into()),
        }
        Ok(())
    }

    fn retry(&mut self, target: &str) -> Result<()> {
        match target {
            "settings" if matches!(self.settings, Load::Error(_)) => self.load_settings(),
            "danmaku" if matches!(self.comments, Load::Error(_)) => self.comments = Load::Idle,
            "chapters" if matches!(self.chapters, Load::Error(_)) => self.chapters = Load::Idle,
            "catalog"
                if matches!(self.catalog, Load::Error(_))
                    || self
                        .catalog
                        .get()
                        .is_some_and(|c| c.need_login || c.tracks.is_empty()) =>
            {
                if matches!(self.primary, Some(Choice::Online(_))) {
                    self.primary = None;
                    self.line_page = None;
                }
                if matches!(self.secondary, Some(Choice::Online(_))) {
                    self.secondary = None
                }
                self.catalog = Load::Idle;
            }
            "lyrics"
                if matches!(self.lyrics, Load::Error(_) | Load::Ready(_))
                    && !self.editor.busy()
                    && self.local().is_none() =>
            {
                self.lyrics = Load::Idle;
            }
            "primary" | "secondary" => {
                let selection = if target == "primary" {
                    self.primary
                } else {
                    self.secondary
                };
                if let Some(Choice::Online(index)) = selection
                    && let Load::Ready(catalog) = &mut self.catalog
                    && let Some(track) = catalog.tracks.get_mut(index)
                    && matches!(track.cues, Load::Error(_))
                {
                    track.cues = Load::Idle;
                } else {
                    return Err("当前字幕无需重试".into());
                }
            }
            _ => return Err("当前无法重试该请求".into()),
        }
        Ok(())
    }
}
