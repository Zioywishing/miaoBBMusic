use super::*;
pub(super) enum CoverSource {
    Card {
        decor: Option<std::rc::Rc<crate::scene::CoverDecor>>,
        scale: f32,
        snapshot: Option<sk::Image>,
    },
    Stage {
        live: bool,
        resume: Option<Value>,
    },
}

pub(super) enum Transition {
    Cover {
        key: String,
        from: CoverAnchor,
        img: sk::Image,
        source: CoverSource,
        start: Instant,
    },
    Full {
        from: [f32; 4],
        start: Instant,
    },
}
pub(super) struct Media {
    pub downloads: Value,
    pub downloads_key: Option<(String, String)>,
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
    pub locked: bool,
    pub visible: bool,
    pub transition: Option<Transition>,
    pub last: Instant,
    pub scrub: Option<u64>,
    pub gesture: Value,
    pub boost: bool,
    pub brightness: f32,
    pub plugins: Vec<Value>,
    pub timer: Option<Instant>,
    pub stop_at: Option<String>,
    pub bypassed: Vec<Value>,
    pub last_cue: String,
    pub moving_comments: bool,
    pub last_volume: f32,
    pub surface: super::render::Stage,
    pub stage_sig: Option<super::render::StageSignature>,
    pub video_node: Option<lim_ui_core::NodeId>,
    pub frame: Option<sk::Image>,
    pub serial: Option<u64>,
    pub poster: Option<sk::Image>,
    pub color_matrix: Option<[f32; 20]>,
    pub pending_screenshot: Option<PathBuf>,
}
impl Media {
    pub fn new(_path: &std::path::Path) -> Self {
        Self {
            downloads: Value::Null,
            downloads_key: None,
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
            locked: false,
            visible: false,
            transition: None,
            last: crate::motion::now(),
            scrub: None,
            gesture: Value::Null,
            boost: false,
            brightness: 1.,
            plugins: vec![],
            timer: None,
            stop_at: None,
            bypassed: vec![],
            last_cue: String::new(),
            moving_comments: false,
            last_volume: 1.,
            surface: Default::default(),
            stage_sig: None,
            video_node: None,
            frame: None,
            serial: None,
            poster: None,
            color_matrix: None,
            pending_screenshot: None,
        }
    }
    pub fn playing(&self) -> bool {
        self.current.is_some()
    }
    pub fn show(&mut self) {
        self.last = crate::motion::now();
        self.visible = true
    }
    pub fn expand(&mut self, key: String, from: CoverAnchor, img: sk::Image, source: CoverSource) {
        self.poster = Some(img.clone());
        self.transition = Some(Transition::Cover {
            key,
            from,
            img,
            source,
            start: crate::motion::now(),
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
            json!({"scrubMs":self.scrub,"gestureHud":self.gesture,"stageBrightness":self.brightness,"boostActive":self.boost,"screenLocked":self.locked,
          "coarsePointer":coarse,"danmakuEnabled":tracks.danmaku_enabled(),"subtitleActive":tracks.subtitles_enabled(),
          "sleepLabel":self.timer.map(|end|format!("{} 分钟",end.saturating_duration_since(crate::motion::now()).as_secs().div_ceil(60)))}),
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
                r.name == "live"
                    && (r.params["roomId"] == *room_id
                        || screen.page.extra["room"]["roomId"] == *room_id
                        || (screen.page.extra["room"]["shortId"].as_u64().unwrap_or(0) > 0
                            && screen.page.extra["room"]["shortId"] == *room_id))
            }
            _ => false,
        }
    }
    pub(super) fn start_media(&mut self, engine: &mut UiEngine, a: Action) {
        let same = self.media.same(&a);
        let stage = self.in_stage();
        self.drawer_parent = None;
        self.close_modal(true);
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
                    let mut play_payload = json!({
                        "videoId": video_id,
                        "partId": part_id,
                        "title": title,
                        "coverUrl": cover,
                        "startMs": start_ms,
                    });
                    if matches!(self.screen.route.name, "detail" | "player")
                        && self.screen.page.extra["cloudResumePending"] == true
                        && self.screen.page.extra["videoId"] == *video_id
                        && self.screen.page.extra["partId"] == *part_id
                    {
                        play_payload["cloudResume"] =
                            catalog::build_cloud_resume_payload(&self.screen.page.extra);
                    }
                    self.player.play(play_payload);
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
            self.finish_extension_update();
            self.media.controller_epoch = self.media.controller_epoch.wrapping_add(1);
        }
        self.media.current = Some(a);
        self.media.route = Some(route.clone());
        self.media.visible = self.player.status.audio_only;
        if !same {
            self.tab_cache.invalidate_prefix("me");
            self.media.downloads = Value::Null;
            self.media.downloads_key = None;
            self.media.download_job += 1;
            self.media.serial = None;
            self.media.frame = None;
            if !matches!(
                self.media.transition,
                Some(Transition::Cover {
                    source: CoverSource::Card { .. },
                    ..
                })
            ) {
                self.media.poster = None
            }
        }
        if !self.in_stage() {
            self.navigate(engine, route, stage)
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
        self.finish_extension_update();
        self.tracks.clear();
        let _ = self.queue.handle("queue.close", Value::Null, 0);
        self.drawer_parent = None;
        self.pip = false;
        self.media.locked = false;
        self.media.current = None;
        self.media.route = None;
        if self.media.fullscreen {
            self.media.fullscreen = false;
            self.host_io.request_fullscreen(false);
        }
        self.media.downloads = Value::Null;
        self.media.downloads_key = None;
        self.media.rect = None;
        self.media.frame = None;
        self.media.poster = None;
        self.media.timer = None;
        self.media.stop_at = None;
        self.media.transition = None;
        self.close_modal(true);
        self.invalidate()
    }
    pub fn set_fullscreen(&mut self, value: bool) {
        if self.fullscreen() == value || !self.in_stage() {
            return;
        }
        self.drawer_parent = None;
        self.close_modal(true);
        self.media.transition = if self.reduced {
            None
        } else {
            self.media.rect.map(|from| Transition::Full {
                from,
                start: crate::motion::now(),
            })
        };
        self.pip = false;
        self.overlays.begin_fullscreen();
        // A fullscreen flight takes over the current stage, not the previous page.
        self.previous = None;
        self.outgoing = None;
        self.animation = None;
        self.media.fullscreen = value;
        self.media.locked = false;
        self.host_io.request_fullscreen(value);
        self.media.visible = self.keep_video_controls();
        self.invalidate()
    }
    pub(super) fn sync_os_fullscreen(&mut self, enabled: bool) {
        if self.media.fullscreen != enabled {
            self.media.fullscreen = enabled;
            if enabled {
                self.pip = false;
            } else {
                self.media.locked = false;
            }
            self.media.transition = None;
            self.invalidate();
        }
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn stage_video_dimensions(&self) -> (u32, u32) {
        let info = &self.player.status.stream_info;
        let w = info["videoWidth"].as_u64().unwrap_or(0) as u32;
        let h = info["videoHeight"].as_u64().unwrap_or(0) as u32;
        if w > 0 && h > 0 {
            return (w, h);
        }
        if let Some(frame) = &self.media.frame
            && frame.width() > 0
            && frame.height() > 0
        {
            return (frame.width() as u32, frame.height() as u32);
        }
        if let Some(poster) = &self.media.poster
            && poster.width() > 0
            && poster.height() > 0
        {
            return (poster.width() as u32, poster.height() as u32);
        }
        (0, 0)
    }
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn portrait_video(&self) -> bool {
        let (w, h) = self.stage_video_dimensions();
        w > 0 && h > w
    }
    pub(super) fn poll_media(&mut self, engine: &mut UiEngine, now: Instant) {
        let ended = self.player.status.ended;
        let ready = self.player.status.video_ready;
        let status = self.player.status.clone();
        if self.player.poll() {
            if let Some(cloud_res) = self.player.take_cloud_resume()
                && matches!(self.screen.route.name, "detail" | "player")
                && self.screen.page.extra["videoId"] == cloud_res.video_id
            {
                let page = self.screen.edit();
                page.extra["progressChecked"] = json!(true);
                page.extra["cloudResumePending"] = json!(false);
                if let Some(err) = cloud_res.error {
                    page.extra["cloudProgressError"] = json!(err);
                } else {
                    page.extra["cloudProgress"] = cloud_res.cloud_progress;
                    if let Some(map) = page.extra.as_object_mut() {
                        map.remove("cloudProgressError");
                    }
                }
                page.extra["partId"] = json!(cloud_res.part_id);
                page.extra["startMs"] = json!(cloud_res.start_ms);
                for block in &mut page.blocks {
                    match block {
                        Block::Hero(card) => {
                            if let Action::Play {
                                part_id, start_ms, ..
                            } = &mut card.action
                            {
                                *part_id = cloud_res.part_id.clone();
                                *start_ms = cloud_res.start_ms;
                            }
                        }
                        Block::Buttons(buttons) => {
                            for button in buttons {
                                if let Action::Replace(r) = &button.action
                                    && r.name == "detail"
                                    && !r.params["partId"].is_null()
                                    && r.params["startMs"] == 0
                                {
                                    button.active = r.params["partId"] == cloud_res.part_id;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if cloud_res.part_changed {
                    if let Some(Action::Play {
                        part_id, start_ms, ..
                    }) = &mut self.media.current
                    {
                        *part_id = cloud_res.part_id.clone();
                        *start_ms = cloud_res.start_ms;
                    }
                    if let Some(route) = &mut self.media.route {
                        route.params["partId"] = json!(cloud_res.part_id);
                        route.params["startMs"] = json!(cloud_res.start_ms);
                    }
                    self.tracks.open(&cloud_res.video_id, &cloud_res.part_id);
                    if self.in_stage() {
                        self.queue.context(&self.screen.page.extra);
                    }
                    self.fetch_chapters();
                }
                self.invalidate();
            }
            let pos = self.player.status.position_ms;
            if let Some(ms) = self.queue.loop_seek(pos) {
                self.player.seek(ms)
            } else if !ended && self.player.status.ended {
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
                        && (matches!(
                            &self.modal,
                            Some(Modal::Drawer(s))
                                if matches!(
                                    s.as_str(),
                                    "tracks"
                                        | "subtitles"
                                        | "chapters"
                                        | "lyrics"
                                        | "queue"
                                        | "loop"
                                        | "sleep"
                                )
                        ) || ["watchSide", "watchMobile", "watchQueue"].iter().any(|k| {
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
            self.dispatch(engine, a)
        }
        if let Some(t) = &self.media.transition {
            let start = match t {
                Transition::Full { start, .. } | Transition::Cover { start, .. } => *start,
            };
            if crate::motion::elapsed(&start) >= Duration::from_secs_f32(crate::motion::SPATIAL) {
                if matches!(
                    t,
                    Transition::Cover {
                        source: CoverSource::Stage { .. },
                        ..
                    }
                ) {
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
        } else if self.can_auto_hide_controls()
            && now.saturating_duration_since(self.media.last).as_millis()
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
    }

    pub(super) fn can_auto_hide_controls(&self) -> bool {
        self.media.visible
            && !self.keep_video_controls()
            && self.in_stage()
            && (self.media.locked
                || (!self.player.status.paused
                    && !self.player.status.loading
                    && !self.player.status.ended))
            && self.modal.is_none()
            && self.pointer.is_none()
    }

    pub(super) fn verify_applied_effects(&self, targets: &[Value]) -> crate::model::Result<()> {
        let applied =
            crate::plugin_support::select(self.player.active_nodes(), self.extensions.items())?;
        if applied.len() != targets.len()
            || applied.iter().zip(targets).any(|(a, t)| {
                a["id"] != t["id"]
                    || t["values"].as_object().is_none_or(|fields| {
                        fields.iter().any(|(name, value)| {
                            (a["values"][name].as_f64().unwrap_or(-1.)
                                - value.as_f64().unwrap_or(-2.))
                            .abs()
                                > 0.00001
                        })
                    })
            })
        {
            return Err("音效场景未能应用".into());
        }
        Ok(())
    }

    pub(super) fn finish_effects(
        &mut self,
        intent: super::extensions::EffectsIntent,
        result: crate::model::Result<()>,
    ) {
        use super::extensions::EffectsIntent;
        match result {
            Ok(()) => match intent {
                EffectsIntent::ApplyScene => {
                    self.media.bypassed.clear();
                    self.notify("已应用音效场景");
                }
                EffectsIntent::BypassOn(nodes) => {
                    self.media.bypassed = nodes;
                }
                EffectsIntent::BypassOff => {
                    self.media.bypassed.clear();
                }
                EffectsIntent::Move(requested) => {
                    if self.player.active_nodes() != requested {
                        self.notify("已按插件的处理顺序要求排列。");
                    }
                }
            },
            Err(e) => self.notify(e),
        }
    }

    fn apply_effects(
        &mut self,
        nodes: Vec<Value>,
        intent: super::extensions::EffectsIntent,
    ) -> crate::model::Result<()> {
        let targets = crate::plugin_support::select(&nodes, self.extensions.items())?;
        match self
            .platform
            .extension_command("effects", &json!({"items": targets}))
        {
            crate::platform::ExtensionOutcome::Immediate(reply) => {
                if self.apply_extension_reply("effects", reply) {
                    let verified = self.verify_applied_effects(&targets);
                    self.finish_effects(intent, verified);
                }
            }
            crate::platform::ExtensionOutcome::Pending(seq) => {
                self.ext_bridge.latest_effects_seq = seq;
                self.ext_bridge
                    .pending_effects
                    .insert(seq, super::extensions::PendingEffects { targets, intent });
            }
        }
        Ok(())
    }
    fn keep_video_controls(&self) -> bool {
        !self.fullscreen()
            && !self.pip
            && !self.player.status.live
            && self.player.status.audio_only
            && matches!(self.screen.route.name, "detail" | "player")
    }

    pub(super) fn media_action(&mut self, engine: &mut UiEngine, key: &'static str, v: Value) {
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
            "player.lock" => {
                if self.fullscreen() && !self.pip && self.w > self.h {
                    self.media.locked = !self.media.locked;
                    if self.media.locked {
                        self.drawer_parent = None;
                        self.close_modal(true);
                    }
                }
            }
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
                #[cfg(target_os = "android")]
                {
                    if self.player.status.audio_only {
                        result = Err("纯音频模式暂不支持截帧".into());
                    } else if !self.player.status.video_ready || self.media.frame.is_none() {
                        result = Err("当前没有可截取的视频画面".into());
                    } else if self.document.is_some() || self.media.pending_screenshot.is_some() {
                        result = Err("请先完成当前文件操作".into());
                    } else {
                        result = std::fs::create_dir_all(&folder).map_err(|e| e.to_string());
                        if result.is_ok() {
                            self.close_modal(true);
                            self.media.pending_screenshot = Some(path);
                            self.dirty = true;
                        }
                    }
                }
                #[cfg(not(target_os = "android"))]
                {
                    result = std::fs::create_dir_all(&folder)
                        .map_err(|e| e.to_string())
                        .and_then(|_| self.player.snapshot(&path));
                    if result.is_ok() {
                        self.close_modal(true);
                        if self.platform.uses_native_document_picker() {
                            self.save_document(path);
                        } else {
                            self.notify(format!("截图已保存至 {}", path.display()));
                        }
                    }
                }
            }
            "player.audioFocus" => result = self.player.set_audio_only(v == true),
            "player.pluginBypass" => {
                if v == true {
                    let nodes = self.player.active_nodes().to_vec();
                    result = self
                        .apply_effects(vec![], super::extensions::EffectsIntent::BypassOn(nodes));
                } else {
                    result = self.apply_effects(
                        self.media.bypassed.clone(),
                        super::extensions::EffectsIntent::BypassOff,
                    );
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
                    result = self.apply_effects(
                        nodes.clone(),
                        super::extensions::EffectsIntent::Move(nodes),
                    );
                }
            }
            "player.timerEnd" if matches!(s(&v), "end-of-track" | "end-of-queue") => {
                self.media.stop_at = Some(s(&v).to_owned());
                self.media.timer = None;
                self.close_modal(true);
            }
            "player.timer" => {
                self.media.stop_at = None;
                self.media.timer =
                    (n > 0.).then(|| crate::motion::now() + Duration::from_secs((n * 60.) as u64));
                self.close_modal(true);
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
                self.scene.scroll(engine, "drawer", |s| {
                    s.jump_to([0., 0.])?;
                    Ok(())
                });
                self.drawer_parent = None;
                if tab == "queue" {
                    self.scene.watch.drawer_episode.reset();
                    if let Some(p) = self.screen.route.params.as_object_mut() {
                        p.remove("drawerSeason");
                        p.remove("drawerQuery");
                    }
                }
                self.modal = Some(Modal::Drawer(tab.into()));
                if matches!(tab, "plugins" | "scenes" | "audioScenes") {
                    self.audio_scene("audioScenes.list", json!({}))
                }
                if matches!(tab, "plugins" | "scenes" | "audioScenes" | "extension") {
                    self.extensions_changed();
                }
            }
            "ui.enqueueAll" | "ui.playAll" | "ui.playChart" | "ui.queueAdd" => {
                let play = matches!(key, "ui.playAll" | "ui.playChart");
                if !play && self.settings["enablePlayQueue"] != true {
                    return;
                }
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
                self.queue.enqueue(items, play);
                if !play {
                    self.notify("已加入播放队列")
                }
            }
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
        let mut input = json!({"detail":self.screen.page.extra["detail"]});
        let key = if let Some(Action::Play {
            video_id, part_id, ..
        }) = &self.media.current
        {
            input["videoId"] = json!(video_id);
            input["partId"] = json!(part_id);
            (video_id.clone(), part_id.clone())
        } else {
            (
                s(&self.screen.page.extra["videoId"]).to_owned(),
                s(&self.screen.page.extra["partId"]).to_owned(),
            )
        };
        if !key.0.is_empty()
            && self.media.downloads_key.as_ref() == Some(&key)
            && self.media.downloads["downloadCandidates"].is_array()
        {
            return;
        }
        self.media.downloads_key = (!key.0.is_empty()).then_some(key);
        self.media.download_job += 1;
        self.media.downloads = json!({"downloadLoading":true});
        let (host, tx, id, job) = (
            self.host.clone(),
            self.tx.clone(),
            self.generation,
            self.media.download_job,
        );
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
            if let Err(e) =
                self.apply_effects(nodes.clone(), super::extensions::EffectsIntent::ApplyScene)
            {
                self.notify(e);
            }
            return;
        }
        let (tx, host, id) = (self.tx.clone(), self.host.clone(), self.generation);
        self.media.scene_job = self.media.scene_job.wrapping_add(1);
        let job = self.media.scene_job;
        let installed = self.extensions.items().to_vec();
        self.runtime.spawn(async move {
            let result =
                crate::plugin_support::scene_action(&host, &installed, method, payload).await;
            let _ = tx.send(Event::Scenes(id, job, method, result));
        });
    }
    pub(super) fn receive_scene(
        &mut self,
        engine: &mut UiEngine,
        method: &str,
        result: crate::model::Result<Value>,
    ) {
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
                    self.dispatch(
                        engine,
                        Action::Confirm(
                            format!("有 {skipped} 项音效不可用。应用其余音效？"),
                            Box::new(Action::Run("audioScenes.apply", data)),
                        ),
                    );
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
