//! Android owner-thread side of the controller bridge. The worker has no
//! reference to App, Media3, JNI, the gateway or the application JS runtime.
use super::*;
use crate::extension_controller::{Dialog, Request};

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn label(value: &str) -> String {
    value.chars().take(160).collect()
}

fn queue_item(item: &Value) -> Value {
    json!({
        "videoId":s(&item["videoId"]), "partId":s(&item["partId"]),
        "title":label(s(&item["title"])), "author":label(s(&item["authorName"])),
        "authorId":s(&item["authorId"]), "durationMs":item["durationMs"].as_u64().unwrap_or(0)
    })
}

impl App {
    pub(super) fn sync_controllers(&mut self) {
        self.controllers.set_device(self.extensions.device());
        let inventory = self.extensions.inventory().into_owned();
        // Resolve scripts upfront via PlatformBridge (immediate on desktop,
        // non-blocking cache + async ExtensionCommand on Android).
        let mut resolved = std::collections::HashMap::new();
        let mut ready_inventory = Vec::with_capacity(inventory.len());
        for item in inventory.iter() {
            if item["enabled"] == true && item["controller"] == true {
                let target = json!({"id": item["id"], "revision": item["revision"]});
                match self.fetch_extension_script("controller", &target, "未找到插件控制器") {
                    Some(res) => {
                        resolved.insert(
                            (s(&item["id"]).to_owned(), s(&item["revision"]).to_owned()),
                            res,
                        );
                        ready_inventory.push(item.clone());
                    }
                    None => {
                        // Still awaiting async PlatformEvent::ExtensionReply on Android.
                    }
                }
            } else {
                ready_inventory.push(item.clone());
            }
        }
        let wake = self.wake.clone();
        let changed = self.controllers.sync(
            &self.path,
            &ready_inventory,
            move || {
                wake.wake();
            },
            |target| {
                let key = (s(&target["id"]).to_owned(), s(&target["revision"]).to_owned());
                resolved
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| Err("未找到插件控制器".into()))
            },
        );
        if changed {
            self.invalidate();
        }
    }

    fn controller_snapshot(&self) -> Value {
        let status = &self.player.status;
        let q = self.queue.extra();
        let queue: Vec<_> = items(&q["items"])
            .iter()
            .take(100)
            .map(queue_item)
            .collect();
        let mut media = Value::Null;
        if let Some(current) = &self.media.current {
            let (video, part, room, title, cover) = match current {
                Action::Play {
                    video_id,
                    part_id,
                    title,
                    cover,
                    ..
                } => (
                    video_id.as_str(),
                    part_id.as_str(),
                    0,
                    title.as_str(),
                    cover.as_str(),
                ),
                Action::Live {
                    room_id,
                    title,
                    cover,
                } => ("", "", *room_id, title.as_str(), cover.as_str()),
                _ => ("", "", 0, "", ""),
            };
            let row = items(&q["items"])
                .iter()
                .find(|v| v["videoId"] == video && v["partId"] == part)
                .unwrap_or(&Value::Null);
            let extra = &self.screen.page.extra;
            let focused = room == 0 && extra["videoId"] == video && extra["partId"] == part;
            let detail = if focused {
                &extra["detail"]
            } else {
                &Value::Null
            };
            let author = q["authorName"]
                .as_str()
                .or_else(|| detail["creator"].as_str())
                .unwrap_or_default();
            let chapters:Vec<_> = items(&extra["chapters"]).iter().take(if focused {64} else {0}).map(|v|json!({
                "title":label(s(&v["title"])), "fromMs":v["fromMs"].as_u64().unwrap_or_default(),
                "toMs":v["toMs"].as_u64().unwrap_or_default()
            })).collect();
            media = json!({
                "kind":if room>0 {"live"} else {"video"}, "videoId":video, "partId":part, "roomId":room,
                "title":label(title), "author":label(author),
                "authorId":row["authorId"].as_str().unwrap_or_else(||s(&detail["authorId"])),
                "durationMs":status.duration_ms,
                "coverRef":(!cover.is_empty()).then(||format!("cover:{}",self.media.controller_epoch)),
                "chapters":chapters
            });
        }
        let loaded = media.is_object();
        // Only current, already-filtered on-screen text is visible to scripts.
        let subtitle = self.tracks.subtitle(status.position_ms);
        let danmaku: Vec<_> = if loaded && !status.live {
            self.tracks
                .danmaku(status.position_ms)
                .into_iter()
                .take(32)
                .map(|(text, x, y, color)| json!({"text":label(&text),"x":x,"y":y,"color":color}))
                .collect()
        } else {
            Vec::new()
        };
        json!({
            // controller_epoch changes on start, stop and media replacement.
            "epoch":self.media.controller_epoch, "media":media,
            "playing":loaded && !status.paused && !status.ended && !status.loading && status.error.is_none(),
            "paused":status.paused, "ended":status.ended, "loading":status.loading, "live":status.live,
            "canSeek":loaded && !status.live && status.error.is_none(),
            "positionMs":status.position_ms, "durationMs":status.duration_ms, "speed":status.speed,
            "volume":status.volume, "quality":status.quality, "audioQuality":status.audio_quality,
            "qualities":status.qualities, "audioQualities":status.audio_qualities,
            "offline":status.offline, "audioOnly":status.audio_only,
            "tracks":{"subtitle":subtitle.chars().take(512).collect::<String>(),"danmaku":danmaku},
            "queue":{"items":queue,"currentIndex":q["currentIndex"],"playMode":q["playMode"],
                "canNext":q["canNext"],"canPrevious":q["canPrev"]}
        })
    }

    pub(super) fn controller_action(&mut self, data: Value) {
        if !self.extensions.accepts(&data)
            || !self
                .extensions
                .items()
                .iter()
                .any(|v| v["id"] == data["id"] && v["enabled"] == true && v["controller"] == true)
        {
            return;
        }
        // A message may originate only from the mounted panel. Registered
        // menu actions are also available when that panel is closed.
        if data.get("message").is_some() {
            let id = s(&data["id"]);
            let shown = matches!(&self.modal,Some(Modal::Drawer(t)) if t=="extension" && self.extensions.drawer_id==id)
                || (self.screen.route.name == "plugin"
                    && self.screen.route.params["extension"] == true
                    && self.screen.route.params["id"] == id);
            if !shown {
                return;
            }
        }
        let player = self.controller_snapshot();
        if let Err(error) = self.controllers.invoke(&data, &player) {
            self.notify(error.to_string());
        }
    }

    pub(super) fn poll_controllers(&mut self, engine: &mut UiEngine, now: Instant) {
        if self
            .controllers
            .overlay_changed(self.media.controller_epoch, self.player.status.position_ms)
        {
            self.invalidate();
        }
        self.controllers.poll_network();
        if let Some(dialog) = self.controllers.poll_document() {
            self.show_controller_dialog(dialog);
        }
        let (changed, commands) = self.controllers.drain();
        while let Some(check) = self.controllers.activation_result() {
            if self.extensions.items().iter().any(|item| {
                item["pendingController"] == true
                    && item["id"] == check["id"]
                    && item["revision"] == check["revision"]
                    && item["enabled"] == true
            }) {
                self.extension_request("controllerChecked", &check);
            }
        }
        for request in commands {
            let outcome = self.apply_controller_command(engine, &request);
            self.controllers.ack(&request, outcome);
        }
        if changed
            && (matches!(self.screen.route.name, "plugin" | "plugins")
                || matches!(&self.modal, Some(Modal::Drawer(_))))
        {
            self.invalidate();
        }
        if self.controllers.due(now) {
            let player = self.controller_snapshot();
            self.controllers.update(now, &player);
            self.controller_next_due = Some(now + Duration::from_millis(250));
        } else if self.controller_next_due.is_some_and(|due| now >= due) {
            self.controller_next_due = None;
        }
    }

    fn show_controller_dialog(&mut self, dialog: Dialog) {
        match dialog {
            Dialog::Open(ticket) => self.controller_open_document(ticket),
            Dialog::Save(ticket, path, name) => self.controller_save_document(ticket, path, name),
        }
    }
    pub(super) fn controller_document_result(
        &mut self,
        ticket: u64,
        result: std::result::Result<Option<PathBuf>, String>,
    ) {
        self.controllers.document_result(ticket, result);
    }

    fn apply_controller_command(&mut self, engine: &mut UiEngine, request: &Request) -> &'static str {
        let mut target = request.target();
        if !request.current() || !self.extensions.accepts(&target) {
            return "stale";
        }
        let Some(item) = self.extensions.items().iter().find(|item| {
            item["id"] == request.id() && item["enabled"] == true && item["controller"] == true
        }) else {
            return "stale";
        };
        let command = &request.data;
        let key = s(&command["command"]);
        let value = &command["value"];
        // Only a declared parameter or task of this exact package can be
        // changed. No script-provided method name reaches the JNI bridge.
        match key {
            "connect" | "get" => {
                let wake = self.wake.clone();
                return match self.controllers.start_network(
                    request,
                    self.runtime.handle(),
                    move || {
                        wake.wake();
                    },
                ) {
                    Ok(()) => "accepted",
                    Err(_) => "invalid",
                };
            }
            "send" | "close" => return self.controllers.socket_command(request),
            "open" | "save" if request.gesture => {
                return match self.controllers.begin_document(request, &self.path) {
                    Ok(Some(dialog)) => {
                        self.show_controller_dialog(dialog);
                        "accepted"
                    }
                    Ok(None) => "accepted",
                    Err(e) => {
                        self.notify(e.to_string());
                        "invalid"
                    }
                };
            }
            "setMany" => {
                let Some(patch) = value.as_object() else {
                    return "invalid";
                };
                if patch.is_empty()
                    || patch.iter().any(|(key, v)| {
                        !v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n))
                            || !items(&item["parameters"])
                                .iter()
                                .any(|p| p["id"] == key.as_str())
                    })
                {
                    return "invalid";
                }
                target["values"] = value.clone();
                self.extension_request("setMany", &target);
                return "accepted";
            }
            "resetParameters" => {
                self.extension_request("resetParameters", &target);
                return "accepted";
            }
            "set" => {
                let Some(index) = items(&item["parameters"])
                    .iter()
                    .position(|p| p["id"].is_string() && p["id"] == command["id"])
                else {
                    return "invalid";
                };
                let Some(normalized) = value.as_f64().filter(|n| (0.0..=1.0).contains(n)) else {
                    return "invalid";
                };
                target["index"] = json!(index);
                target["value"] = json!(normalized);
                self.extension_request("set", &target);
                return "accepted";
            }
            "run" => {
                if item["running"] == true {
                    return "busy";
                }
                if !items(&item["tasks"])
                    .iter()
                    .any(|task| task["id"].is_string() && task["id"] == command["id"])
                {
                    return "invalid";
                }
                target["task"] = command["id"].clone();
                self.extension_request("run", &target);
                return "accepted";
            }
            "cancel" => {
                if item["running"] != true {
                    return "unavailable";
                }
                self.extension_request("cancel", &target);
                return "accepted";
            }
            _ => {}
        }
        if command["epoch"].as_u64() != Some(self.media.controller_epoch) {
            return "stale";
        }
        let active = self.media.playing();
        let status = &self.player.status;
        match key {
            "overlay" if active => {
                if self
                    .controllers
                    .set_overlays(request, self.media.controller_epoch)
                    .is_err()
                {
                    return "invalid";
                }
                self.invalidate();
            }
            "play" => {
                if !active && self.queue.dormant_item().is_none() {
                    return "unavailable";
                }
                if !active || status.paused || status.ended || status.error.is_some() {
                    self.media_action(engine, "player.toggle", Value::Null);
                }
            }
            "pause" if active => {
                if !status.paused && !status.ended && status.error.is_none() {
                    self.media_action(engine, "player.toggle", Value::Null);
                }
            }
            "seek" if active && !status.live && status.error.is_none() => {
                let Some(ms) = value.as_u64().filter(|n| *n <= i64::MAX as u64) else {
                    return "invalid";
                };
                self.media_action(engine, "player.seek", json!(ms));
            }
            "speed" if active && !status.live => {
                if !value.as_f64().is_some_and(|v| (0.25..=4.).contains(&v)) {
                    return "invalid";
                }
                self.media_action(engine, "player.speed", value.clone());
            }
            "volume" if active => {
                if !value.as_f64().is_some_and(|v| (0.0..=1.).contains(&v)) {
                    return "invalid";
                }
                self.media_action(engine, "player.volume", value.clone());
            }
            "quality" | "audioQuality" if active && !status.offline && !status.loading => {
                let Some(q) = value.as_u64().and_then(|v| u32::try_from(v).ok()) else {
                    return "invalid";
                };
                let (options, current, action) = if key == "quality" {
                    (&status.qualities, status.quality, "player.quality")
                } else if !status.live {
                    (
                        &status.audio_qualities,
                        status.audio_quality,
                        "player.audioQuality",
                    )
                } else {
                    return "unavailable";
                };
                if !options.contains(&q) {
                    return "unavailable";
                }
                if q != current {
                    self.media_action(engine, action, value.clone());
                }
            }
            "previous" if self.queue.can_prev() => self.media_action(engine, "player.prev", Value::Null),
            "next" if self.queue.can_next() => self.media_action(engine, "player.next", Value::Null),
            "select" => {
                if !value["index"].is_u64()
                    || !value["videoId"].is_string()
                    || !value["partId"].is_string()
                {
                    return "invalid";
                }
                // Queue::handle also checks the old BV and CID against this
                // index, covering edits that did not change the play epoch.
                if self
                    .queue
                    .handle("queue.play", value.clone(), status.position_ms)
                    .is_err()
                {
                    return "stale";
                }
                self.invalidate();
            }
            _ => return "unavailable",
        }
        "accepted"
    }
}
