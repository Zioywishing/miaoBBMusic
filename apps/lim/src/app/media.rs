use super::*;
pub(super) enum Transition {
    Cover {
        key: String,
        from: Rect,
        img: sk::Image,
        reverse: bool,
        from_live: bool,
        start: Instant,
        snapshot: Option<sk::Image>,
    },
    Full {
        from: [f32; 4],
        start: Instant,
    },
}
pub(super) struct Media {
    pub downloads: Value,
    pub download_job: u64,
    pub track_pending: Value,
    pub track_saving: bool,
    pub track_revision: u64,
    pub scene_job: u64,
    pub controller_epoch: u64,
    pub scenes: Value,
    pub dormant_dismissed: bool,
    pub route: Option<Route>,
    pub current: Option<Action>,
    pub title: String,
    pub cover: String,
    pub rect: Option<[f32; 4]>,
    pub stage: Option<[f32; 4]>,
    pub fullscreen: bool,
    pub visible: bool,
    pub transition: Option<Transition>,
    pub last: Instant,
    pub scrub: Option<u64>,
    pub gesture: Value,
    pub boost: bool,
    pub brightness: f32,
    pub plugins: Vec<Value>,
    pub effects: Value,
    pub timer: Option<Instant>,
    pub stop_at: Option<String>,
    pub bypassed: Vec<Value>,
    pub last_cue: String,
    pub moving_comments: bool,
    pub last_volume: f32,
    pub save_after: Option<Instant>,
    pub surface: super::render::Stage,
    pub video_node: Option<lim_ui_core::NodeId>,
    pub frame: Option<sk::Image>,
    pub serial: Option<u64>,
    pub poster: Option<sk::Image>,
}
impl Media {
    pub fn new(path: &std::path::Path) -> Self {
        let effects = std::fs::read(path.join("lim-audio.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .filter(Value::is_object)
            .unwrap_or(json!({}));
        Self {
            downloads: Value::Null,
            download_job: 0,
            track_pending: Value::Null,
            track_saving: false,
            track_revision: 0,
            scenes: Value::Null,
            scene_job: 0,
            controller_epoch: 0,
            dormant_dismissed: false,
            route: None,
            current: None,
            title: String::new(),
            cover: String::new(),
            rect: None,
            stage: None,
            fullscreen: false,
            visible: true,
            transition: None,
            last: Instant::now(),
            scrub: None,
            gesture: Value::Null,
            boost: false,
            brightness: 1.,
            plugins: vec![],
            effects,
            timer: None,
            stop_at: None,
            bypassed: vec![],
            last_cue: String::new(),
            moving_comments: false,
            last_volume: 1.,
            save_after: None,
            surface: Default::default(),
            video_node: None,
            frame: None,
            serial: None,
            poster: None,
        }
    }
    pub fn playing(&self) -> bool {
        self.current.is_some()
    }
    pub fn show(&mut self) {
        self.last = Instant::now();
        self.visible = true
    }
    pub fn expand(
        &mut self,
        key: String,
        from: Rect,
        img: sk::Image,
        reverse: bool,
        from_live: bool,
        snapshot: Option<sk::Image>,
    ) {
        self.poster = Some(img.clone());
        self.transition = Some(Transition::Cover {
            key,
            from,
            img,
            reverse,
            from_live,
            start: Instant::now(),
            snapshot,
        })
    }
    pub fn same(&self, a: &Action) -> bool {
        match (self.current.as_ref(), a) {
            (
                Some(Action::Play {
                    video_id: a,
                    part_id: b,
                    ..
                }),
                Action::Play {
                    video_id: c,
                    part_id: d,
                    ..
                },
            ) => a == c && b == d,
            (Some(Action::Live { room_id: a, .. }), Action::Live { room_id: b, .. }) => a == b,
            _ => false,
        }
    }
    pub fn ui(&self, queue: &Queue, tracks: &Tracks, coarse: bool) -> Value {
        let mut v = queue.player_ui();
        merge(
            &mut v,
            json!({"scrubMs":self.scrub,"gestureHud":self.gesture,"stageBrightness":self.brightness,"boostActive":self.boost,
          "coarsePointer":coarse,"danmakuEnabled":tracks.danmaku_enabled(),"subtitleActive":tracks.subtitles_enabled(),
          "sleepLabel":self.timer.map(|end|format!("{} 分钟",end.saturating_duration_since(Instant::now()).as_secs().div_ceil(60)))}),
        );
        v
    }
}
impl App {
    pub(super) fn in_stage(&self) -> bool {
        self.stage_matches(&self.screen)
    }
    pub(super) fn stage_matches(&self, screen: &Screen) -> bool {
        let r = &screen.route;
        match &self.media.current {
            Some(Action::Play { video_id, .. }) => {
                r.name == "player"
                    || r.name == "detail"
                        && (r.params["videoId"] == *video_id
                            || screen.page.extra["videoId"] == *video_id)
            }
            Some(Action::Live { room_id, .. }) => {
                r.name == "live" && r.params["roomId"] == *room_id
            }
            _ => false,
        }
    }
    pub(super) fn start_media(&mut self, a: Action) {
        let same = self.media.same(&a);
        let stage = self.in_stage();
        self.drawer_parent = None;
        self.modal = None;
        let route = match &a {
            Action::Play {
                video_id,
                part_id,
                title,
                cover,
                start_ms,
            } => {
                if part_id.is_empty() {
                    self.queue.begin(&a);
                    return;
                }
                if same {
                    self.player.seek(*start_ms);
                    if self.player.status.paused {
                        self.player.toggle()
                    }
                } else {
                    self.queue.begin(&a);
                    self.tracks.open(video_id, part_id);
                    self.player.play(json!({"videoId":video_id,"partId":part_id,"title":title,"coverUrl":cover,"startMs":start_ms}));
                }
                self.media.title = title.clone();
                self.media.cover = cover.clone();
                Route::new(
                    "detail",
                    json!({"videoId":video_id,"partId":part_id,"startMs":start_ms}),
                )
            }
            Action::Live {
                room_id,
                title,
                cover,
            } => {
                self.queue.begin(&a);
                self.tracks.clear();
                self.player.play_live(json!({"roomId":room_id}));
                self.media.title = title.clone();
                self.media.cover = cover.clone();
                Route::new("live", json!({"roomId":room_id}))
            }
            _ => return,
        };
        self.media.dormant_dismissed = false;
        self.media.scene_job = self.media.scene_job.wrapping_add(1);
        if !same || matches!(&a, Action::Live { .. }) {
            #[cfg(target_os = "android")]
            self.finish_extension_update();
            self.media.controller_epoch = self.media.controller_epoch.wrapping_add(1);
        }
        self.media.current = Some(a);
        self.media.route = Some(route.clone());
        self.media.show();
        if !same {
            self.media.downloads = Value::Null;
            self.media.download_job += 1;
            self.media.serial = None;
            self.media.frame = None;
            if !matches!(
                self.media.transition,
                Some(Transition::Cover { reverse: false, .. })
            ) {
                self.media.poster = None
            }
        }
        if !self.in_stage() {
            self.navigate(route, stage)
        } else if !same
            && route.name == "detail"
            && self.screen.page.extra["partId"] != route.params["partId"]
        {
            // A queue or chapter action can switch parts without leaving a BV.
            // Discard outstanding supplements before publishing the new CID.
            merge(&mut self.screen.route.params, route.params.clone());
            let page = self.screen.edit();
            merge(&mut page.extra, route.params);
            page.extra["autoResume"] = false.into();
            page.extra["chapters"] = json!([]);
            self.queue.context(&self.screen.page.extra);
            self.load(true);
        } else {
            self.queue.context(&self.screen.page.extra);
            self.invalidate()
        }
    }
    pub(super) fn stop_media(&mut self) {
        self.media.controller_epoch = self.media.controller_epoch.wrapping_add(1);
        self.media.scene_job = self.media.scene_job.wrapping_add(1);
        self.player.stop();
        #[cfg(target_os = "android")]
        self.finish_extension_update();
        self.tracks.clear();
        let _ = self.queue.handle("queue.close", Value::Null, 0);
        self.drawer_parent = None;
        self.pip = false;
        self.media.current = None;
        self.media.route = None;
        self.media.fullscreen = false;
        self.media.rect = None;
        self.media.frame = None;
        self.media.poster = None;
        self.media.timer = None;
        self.media.stop_at = None;
        self.media.transition = None;
        self.modal = None;
        self.invalidate()
    }
    pub fn set_fullscreen(&mut self, value: bool) {
        if self.fullscreen() == value || !self.in_stage() {
            return;
        }
        self.modal = None;
        self.media.transition = if self.reduced {
            None
        } else {
            self.media.rect.map(|from| Transition::Full {
                from,
                start: Instant::now(),
            })
        };
        self.pip = false;
        // A fullscreen flight takes over the current stage, not the previous page.
        self.previous = None;
        self.outgoing = None;
        self.animation = None;
        self.media.fullscreen = value;
        self.media.show();
        self.invalidate()
    }
    pub(super) fn poll_media(&mut self, now: Instant) {
        let ended = self.player.status.ended;
        let ready = self.player.status.video_ready;
        let status = self.player.status.clone();
        if self.player.poll() {
            let pos = self.player.status.position_ms;
            if let Some(ms) = self.queue.loop_seek(pos) {
                self.player.seek(ms)
            } else if !ended && self.player.status.ended {
                #[cfg(target_os = "android")]
                self.finish_extension_update();
                let until_queue = self.media.stop_at.as_deref() == Some("end-of-queue");
                let end_queue = until_queue && {
                    let q = self.queue.extra();
                    q["currentIndex"].as_u64().is_none_or(|index| {
                        index + 1 >= q["items"].as_array().map_or(0, |v| v.len() as u64)
                    })
                };
                if end_queue || self.media.stop_at.as_deref() == Some("end-of-track") {
                    self.media.stop_at = None;
                    self.notify("定时播放已结束")
                } else {
                    self.queue.ended()
                }
            }
            if self.media.playing() {
                let stage = self.in_stage();
                let current = &self.player.status;
                let mut visual = ready != current.video_ready
                    || status.paused != current.paused
                    || status.error != current.error
                    || status.audio_only != current.audio_only
                    || status.loading != current.loading
                    || status.ended != current.ended
                    || status.duration_ms != current.duration_ms
                    || status.quality != current.quality
                    || status.line != current.line
                    || (self.modal.is_some() && status.stream_info != current.stream_info);
                if stage {
                    #[cfg(not(target_os = "android"))]
                    if self
                        .player
                        .frame
                        .as_ref()
                        .is_some_and(|frame| Some(frame.serial) != self.media.serial)
                    {
                        self.dirty = true
                    }
                    if self.tracks.subtitles_enabled() || !self.media.last_cue.is_empty() {
                        let cue = self.tracks.subtitle(pos);
                        if cue != self.media.last_cue {
                            self.media.last_cue = cue;
                            self.dirty = true;
                        }
                    }
                    let moving = if current.live {
                        self.live_chat.moving(&self.settings) && !current.paused
                    } else {
                        !current.paused
                            && self.tracks.danmaku_enabled()
                            && !self.tracks.danmaku(pos).is_empty()
                    };
                    if moving || self.media.moving_comments {
                        self.dirty = true
                    }
                    self.media.moving_comments = moving;
                    if self.media.visible && current.position_ms != status.position_ms {
                        self.dirty = true;
                    }
                    // Timestamp-dependent watch lists still need their active row updated.
                    visual |= status.position_ms / 1000 != pos / 1000
                        && (matches!(&self.modal,Some(Modal::Drawer(s)) if matches!(s.as_str(),"tracks"|"queue"|"loop"|"sleep"))
                            || ["watchSide", "watchMobile"].iter().any(|k| {
                                matches!(
                                    s(&self.screen.route.params[*k]),
                                    "subtitles" | "chapters" | "tracks" | "lyrics"
                                )
                            }));
                } else if current.position_ms != status.position_ms
                    && self.settings["enableMiniPlayer"] != false
                {
                    self.dirty = true;
                }
                if visual {
                    self.invalidate()
                }
            }
        }
        if self.tracks.poll() | self.queue.poll() {
            self.invalidate()
        }
        if let Some(a) = self.queue.take_action() {
            self.dispatch(a)
        }
        if let Some(t) = &self.media.transition {
            let start = match t {
                Transition::Full { start, .. } | Transition::Cover { start, .. } => *start,
            };
            if crate::motion::elapsed(&start) >= Duration::from_millis(320) {
                if matches!(t, Transition::Cover { reverse: true, .. }) {
                    self.return_page = None;
                }
                self.media.transition = None;
                self.animation = None;
                self.invalidate()
            } else {
                self.dirty = true
            }
        }
        if !self.media.visible && self.keep_video_controls() && self.in_stage() {
            self.media.show();
            self.invalidate();
        } else if self.media.visible
            && !self.keep_video_controls()
            && self.in_stage()
            && !self.player.status.paused
            && !self.player.status.loading
            && !self.player.status.ended
            && self.modal.is_none()
            && self.pointer.is_none()
            && self.media.last.elapsed().as_millis()
                >= if self.player.status.live { 2500 } else { 2400 }
        {
            self.media.visible = false;
            self.invalidate()
        }
        if self.media.timer.is_some_and(|end| now >= end) {
            self.media.timer = None;
            if !self.player.status.paused {
                self.player.toggle()
            }
            self.notify("定时播放已结束")
        }
        if self.media.save_after.is_some_and(|t| now >= t) {
            self.save_effects()
        }
    }
    pub(super) fn save_effects(&mut self) {
        if self.media.save_after.take().is_none() {
            return;
        }
        let tmp = self.path.join("lim-audio.tmp");
        if let Err(e) = std::fs::write(&tmp, self.media.effects.to_string())
            .and_then(|_| std::fs::rename(tmp, self.path.join("lim-audio.json")))
        {
            self.notify(format!("未能保存音效：{e}"))
        }
    }
    fn effect(&mut self, v: Value, remove: bool) -> crate::model::Result<()> {
        let id = s(&v["pluginId"]);
        if id.is_empty() {
            return Err("缺少插件 ID".into());
        }
        let p = &mut self.screen.route.params;
        if remove || p["mode"] == "playback" || p["playback"] == true {
            let mut nodes = self.player.active_nodes().to_vec();
            if let Some(i) = nodes.iter().position(|n| n["pluginId"] == id) {
                if remove {
                    nodes.remove(i);
                } else {
                    merge(&mut nodes[i], v.clone())
                }
            } else if !remove {
                nodes.push(v.clone())
            }
            self.player.set_nodes(nodes)?;
            self.media.bypassed.clear();
        }
        if !remove {
            let cfg = &v["configuration"];
            if cfg["preset"].is_string() && cfg["preset"] != "custom" {
                p["effectBaseline"] = cfg["preset"].clone()
            }
            self.media.effects[id] = cfg.clone();
            self.media.save_after = Some(Instant::now() + Duration::from_millis(300));
        }
        Ok(())
    }
    fn keep_video_controls(&self) -> bool {
        !self.fullscreen()
            && !self.pip
            && !self.player.status.live
            && matches!(self.screen.route.name, "detail" | "player")
    }

    pub(super) fn media_action(&mut self, key: &'static str, v: Value) {
        let n = v.as_f64().unwrap_or_default();
        let ms = self.player.status.position_ms;
        let mut result = Ok(());
        let kept = self.media.visible;
        if matches!(key, "player.quality" | "player.line")
            && matches!(&self.modal, Some(Modal::Drawer(tab))
                if crate::drawer::live_selector(self.player.status.live, tab))
        {
            self.dismiss();
        }
        self.media.show();
        match key {
            "player.toggle" if !self.media.playing() && self.queue.dormant_item().is_some() => {
                result = self.queue.handle("queue.current", Value::Null, 0)
            }
            "player.toggle" => self.player.toggle(),
            "player.controls" => self.media.visible = self.keep_video_controls() || !kept,
            "player.close" if !self.media.playing() => self.media.dormant_dismissed = true,
            "player.close" => self.stop_media(),
            "player.pip" => self.set_pip(!self.pip),
            "player.fullscreen" => self.set_fullscreen(!self.fullscreen()),
            "player.retry" => self.player.retry(),
            "player.prev" => self.queue.prev(),
            "player.next" => self.queue.next(),
            "player.volume" => {
                let old = self.player.status.volume;
                let next = if v.is_number() {
                    n as f32
                } else if old > 0. {
                    self.media.last_volume = old;
                    0.
                } else {
                    self.media.last_volume
                };
                self.player.set_volume(next.clamp(0., 1.));
            }
            "player.speed" => self.player.set_speed(n),
            "player.quality" => self.player.change_quality(n as u32),
            "player.audioQuality" => self.player.change_audio_quality(n as u32),
            "player.line" => self.player.change_line(n as usize),
            "player.seek" | "ui.seek" => self.player.seek(
                v["ms"]
                    .as_u64()
                    .or_else(|| v["positionMs"].as_u64())
                    .unwrap_or(n as u64),
            ),
            "player.rewind" => self.player.seek(ms.saturating_sub(5000)),
            "player.forward" => self.player.seek(ms.saturating_add(5000)),
            "player.danmaku" if self.player.status.live => self.live_chat.toggle(),
            "player.danmaku" => result = self.tracks.handle("tracks.danmaku", json!({})),
            "player.subtitles" => result = self.tracks.handle("tracks.subtitles", json!({})),
            "player.screenshot" => {
                let folder = self.path.join("screenshots");
                let path = folder.join(
                    chrono::Local::now()
                        .format("MiaoBili-%Y%m%d-%H%M%S-%3f.png")
                        .to_string(),
                );
                result = std::fs::create_dir_all(&folder)
                    .map_err(|e| e.to_string())
                    .and_then(|_| self.player.snapshot(&path));
                if result.is_ok() {
                    self.modal = None;
                    #[cfg(target_os = "android")]
                    self.save_document(path);
                    #[cfg(not(target_os = "android"))]
                    self.notify(format!("截图已保存至 {}", path.display()));
                }
            }
            "player.audioFocus" => result = self.player.set_audio_only(v == true),
            "player.pluginBypass" => {
                if v == true {
                    let nodes = self.player.active_nodes().to_vec();
                    result = self.player.set_nodes(vec![]);
                    if result.is_ok() {
                        self.media.bypassed = nodes
                    }
                } else {
                    result = self.player.set_nodes(self.media.bypassed.clone());
                    if result.is_ok() {
                        self.media.bypassed.clear()
                    }
                }
            }
            "player.pluginMove" => {
                let mut nodes = self.player.active_nodes().to_vec();
                if let (Some(a), Some(b)) = (v["from"].as_u64(), v["to"].as_u64())
                    && a < nodes.len() as u64
                    && b < nodes.len() as u64
                {
                    let entry = nodes.remove(a as usize);
                    nodes.insert(b as usize, entry);
                    result = self.player.set_nodes(nodes.clone());
                    if result.is_ok() && self.player.active_nodes() != nodes {
                        self.notify("已按插件的处理顺序要求排列。")
                    }
                }
            }
            "player.timerEnd" if matches!(s(&v), "end-of-track" | "end-of-queue") => {
                self.media.stop_at = Some(s(&v).to_owned());
                self.media.timer = None;
                self.modal = None;
            }
            "player.timer" => {
                self.media.stop_at = None;
                self.media.timer =
                    (n > 0.).then(|| Instant::now() + Duration::from_secs((n * 60.) as u64));
                self.modal = None
            }
            "player.cancelAutoNext" => result = self.queue.handle("queue.cancelAutoNext", v, ms),
            "player.confirmAutoNext" => result = self.queue.handle("queue.confirmAutoNext", v, ms),
            "player.clearLoop" => result = self.queue.handle("queue.loopClear", v, ms),
            "player.more" | "player.queue" | "player.sleep" => {
                let tab = key
                    .strip_prefix("player.")
                    .filter(|_| key != "player.more")
                    .unwrap_or(s(&v));
                if matches!(tab, "subtitles" | "tracks") {
                    let _ = self.tracks.handle("tracks.lines", json!({"page":0}));
                }
                if tab == "download" {
                    self.download_options();
                }
                if tab == "danmaku" {
                    let _ = self
                        .tracks
                        .handle("tracks.showStyle", json!({"enabled":true}));
                }
                self.scene.scroll("drawer", |s| {
                    s.jump_to([0., 0.])?;
                    Ok(())
                });
                self.drawer_parent = None;
                self.modal = Some(Modal::Drawer(tab.into()));
                if matches!(tab, "plugins" | "scenes" | "audioScenes") {
                    self.audio_scene("audioScenes.list", json!({}))
                }
                #[cfg(target_os = "android")]
                if matches!(tab, "plugins" | "scenes" | "audioScenes" | "extension") {
                    self.media.plugins = crate::plugin_support::builtins();
                    self.extensions_changed();
                }
                #[cfg(not(target_os = "android"))]
                {
                    let (tx, host) = (self.tx.clone(), self.host.clone());
                    self.runtime.spawn(async move {
                        if let Ok(v) = call(&host, "plugins.list", json!({})).await {
                            let _ = tx.send(Event::Plugins(v));
                        }
                    });
                }
            }
            "ui.enqueueAll" | "ui.playAll" | "ui.playChart" | "ui.queueAdd" => {
                let mut items = v["items"].as_array().cloned().unwrap_or_default();
                if key == "ui.playChart" {
                    for block in &self.screen.page.blocks {
                        if let Block::Grid(cards) = block {
                            for c in cards {
                                items.push(json!({"videoId":media_key(c),"title":c.title,"coverId":c.cover}));
                            }
                        }
                    }
                } else if key == "ui.queueAdd" {
                    items.push(self.screen.page.extra["detail"].clone())
                }
                let play = matches!(key, "ui.playAll" | "ui.playChart");
                self.queue.enqueue(items, play);
                if !play {
                    self.notify("已加入播放队列")
                }
            }
            "ui.effect" | "ui.effectRemove" => result = self.effect(v, key == "ui.effectRemove"),
            _ if key.starts_with("queue.") => {
                result = self.queue.handle(key, v, ms);
                if key == "queue.insertNext" && result.is_ok() {
                    self.notify("已设为下一个播放")
                }
            }
            _ if key.starts_with("tracks.") => result = self.tracks.handle(key, v),
            _ => result = Err(format!("无法执行操作 {key}")),
        }
        if let Err(e) = result {
            self.notify(e)
        }
        if let Some(patch) = self.tracks.take_settings_patch() {
            self.media.track_revision += 1;
            merge(&mut self.media.track_pending, patch);
            self.flush_track_settings();
        }
        self.invalidate()
    }
    pub(super) fn flush_track_settings(&mut self) {
        if self.media.track_saving || !self.media.track_pending.is_object() {
            return;
        }
        self.media.track_saving = true;
        let patch = self.media.track_pending.take();
        let (host, tx) = (self.host.clone(), self.tx.clone());
        self.runtime.spawn(async move {
            let result = call(&host, "settings.update", patch).await;
            let _ = tx.send(Event::TrackSaved(result));
        });
    }
    fn download_options(&mut self) {
        self.media.download_job += 1;
        self.media.downloads = json!({"downloadLoading":true});
        let (host, tx, id, job) = (
            self.host.clone(),
            self.tx.clone(),
            self.generation,
            self.media.download_job,
        );
        let mut input = json!({"detail":self.screen.page.extra["detail"]});
        if let Some(Action::Play {
            video_id, part_id, ..
        }) = &self.media.current
        {
            input["videoId"] = json!(video_id);
            input["partId"] = json!(part_id);
        }
        self.runtime.spawn(async move {
            let result = crate::download_batch::candidates(&host, input).await;
            let _ = tx.send(Event::DownloadOptions(id, job, result));
        });
    }
}

impl App {
    pub(super) fn audio_scene(&mut self, method: &'static str, payload: Value) {
        if method == "audioScenes.apply" {
            if !self.media.playing() {
                self.notify("请先开始播放");
                return;
            }
            let Some(nodes) = payload["nodes"].as_array().filter(|v| !v.is_empty()) else {
                self.notify("此场景没有可用的音效，已保留当前设置");
                return;
            };
            match self.player.set_nodes(nodes.clone()) {
                Ok(()) => {
                    self.media.bypassed.clear();
                    self.notify("已应用音效场景")
                }
                Err(e) => self.notify(e),
            }
            return;
        }
        let (tx, host, id) = (self.tx.clone(), self.host.clone(), self.generation);
        self.media.scene_job = self.media.scene_job.wrapping_add(1);
        let job = self.media.scene_job;
        self.runtime.spawn(async move {
            let result = crate::plugin_support::scene_action(&host, method, payload).await;
            let _ = tx.send(Event::Scenes(id, job, method, result));
        });
    }
    pub(super) fn receive_scene(&mut self, method: &str, result: crate::model::Result<Value>) {
        let data = match result {
            Ok(data) => data,
            Err(e) => {
                self.notify(e);
                return;
            }
        };
        match method {
            "audioScenes.restore" => {
                let skipped = data["skippedCount"].as_u64().unwrap_or(0);
                if !self.media.playing() {
                    return;
                }
                if data["nodes"].as_array().is_none_or(Vec::is_empty) {
                    self.notify("场景的音效均不可用，已保留当前设置");
                } else if skipped > 0 {
                    self.dispatch(Action::Confirm(
                        format!("有 {skipped} 项音效不可用。应用其余音效？"),
                        Box::new(Action::Run("audioScenes.apply", data)),
                    ));
                } else {
                    self.audio_scene("audioScenes.apply", data)
                }
            }
            "audioScenes.list" => {
                self.media.scenes = data;
                self.invalidate()
            }
            _ => {
                self.notify(match method {
                    "audioScenes.remove" => "已删除音效场景",
                    "audioScenes.rename" => "已重命名音效场景",
                    _ => "已保存音效场景",
                });
                self.audio_scene("audioScenes.list", json!({}));
            }
        }
    }
}
