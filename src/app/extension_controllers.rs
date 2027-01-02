//! Owner-thread side of the controller bridge. The worker has no
//! reference to App, Media3, JNI, the gateway or the application JS runtime.
use super::*;
use crate::extension_controller::{Dialog, Request};

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn label(value: &str) -> String {
    value.chars().take(160).collect()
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
            if item["enabled"] == true
                && item["controller"] == true
                && self.controllers.compatible(item)
            {
                let target = json!({"id": item["id"], "revision": item["revision"]});
                if self
                    .controllers
                    .has_instance(s(&item["id"]), s(&item["revision"]))
                {
                    ready_inventory.push(item.clone());
                    continue;
                }
                match self.fetch_extension_script("controller", &target, "未找到插件控制器")
                {
                    Some(res) => {
                        resolved.insert(
                            (s(&item["id"]).to_owned(), s(&item["revision"]).to_owned()),
                            res,
                        );
                        ready_inventory.push(item.clone());
                    }
                    None => {
                        // A pending script is still installed. Omitting the ID
                        // here would purge its private store on every upgrade.
                        ready_inventory.push(json!({"id":item["id"],"enabled":false}));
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
                let key = (
                    s(&target["id"]).to_owned(),
                    s(&target["revision"]).to_owned(),
                );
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
        let q = self.queue.controller();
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
            let matched = room == 0 && q["videoId"] == video && q["partId"] == part;
            let author = if matched { s(&q["author"]) } else { "" };
            let author_id = if matched { s(&q["authorId"]) } else { "" };
            let chapters = if matched { items(&q["chapters"]) } else { &[] };
            media = json!({
                "kind":if room>0 {"live"} else {"video"}, "videoId":video, "partId":part, "roomId":room,
                "title":label(title), "author":label(author),
                "authorId":author_id,
                "durationMs":status.duration_ms,
                "coverRef":(!cover.is_empty()).then(||format!("cover:{}",self.media.controller_epoch)),
                "chapters":chapters
            });
        }
        let loaded = media.is_object();
        // Only current, already-filtered on-screen text is visible to scripts.
        let subtitle = if loaded {
            self.tracks.subtitle(status.position_ms)
        } else {
            Default::default()
        };
        let danmaku: Vec<_> = if loaded && !status.live {
            self.tracks
                .visible_danmaku(&self.scene.script.stage_surface().borrow())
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
            "queue":q["queue"]
        })
    }

    pub(super) fn controller_action(&mut self, data: Value) {
        if !self.extensions.accepts(&data)
            || !self.extensions.items().iter().any(|v| {
                v["id"] == data["id"]
                    && v["enabled"] == true
                    && v["controller"] == true
                    && self.controllers.compatible(v)
            })
        {
            return;
        }
        if data.get("message").is_some() && !self.extensions.mounted(&data) {
            self.notify("插件面板已关闭或重载");
            return;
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
            let pending = self.extensions.items().iter().any(|item| {
                item["pendingController"] == true
                    && item["id"] == check["id"]
                    && item["revision"] == check["revision"]
                    && item["enabled"] == true
            });
            match self.plugin_decision(
                &json!({"type":"activation","pending":pending,"ok":check["ok"]==true}),
            ) {
                Ok(plan) if pending && matches!(s(&plan["op"]), "commit" | "recover") => {
                    if let Some(message) = plan["message"].as_str() {
                        self.notify(message.to_owned());
                    }
                    self.extension_request("controllerChecked", &check);
                }
                Ok(_) => {}
                Err(e) => self.notify(e),
            }
        }
        for request in commands {
            let outcome = self.apply_controller_command(engine, &request);
            self.controllers.ack(&request, outcome);
        }
        if changed
            && (matches!(self.screen.route.name, "plugin" | "plugins")
                || self.active_drawer.is_some())
        {
            self.invalidate();
        }
        if self.controllers.due(now) {
            let player = self.controller_snapshot();
            self.controllers.update(now, &player);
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

    fn apply_controller_command(
        &mut self,
        engine: &mut UiEngine,
        request: &Request,
    ) -> &'static str {
        let mut target = request.target();
        if !request.current() || !self.extensions.accepts(&target) {
            return "stale";
        }
        let Some(item) = self.extensions.items().iter().find(|item| {
            item["id"] == request.id()
                && item["enabled"] == true
                && item["controller"] == true
                && self.controllers.compatible(item)
        }) else {
            return "stale";
        };
        let command = &request.data;
        let key = s(&command["command"]);
        let value = &command["value"];
        // Only project facts relevant to this single request. The original
        // request (including files, URLs and overlay text) remains native.
        let mut event = json!({"type":"command","command":key});
        match key {
            "connect" | "get" | "send" | "close" => {}
            "open" | "save" => {
                if !request.gesture {
                    return "invalid";
                }
                event["gesture"] = json!(true);
            }
            "setMany" => {
                if !super::extensions::valid_patch(item, value) {
                    return "invalid";
                }
                target["values"] = value.clone();
            }
            "set" => {
                let Some(index) = items(&item["parameters"])
                    .iter()
                    .position(|p| p["id"].is_string() && p["id"] == command["id"])
                else {
                    return "invalid";
                };
                let Some(num) = value.as_f64().filter(|n| (0.0..=1.).contains(n)) else {
                    return "invalid";
                };
                target["index"] = json!(index);
                target["value"] = json!(num);
            }
            "resetParameters" => {}
            "run" | "cancel" => {
                if key == "run" {
                    if !super::extensions::declared(item, "tasks", &command["id"]) {
                        return "invalid";
                    }
                    target["task"] = command["id"].clone();
                }
                event["running"] = json!(item["running"] == true);
            }
            "play" | "pause" | "seek" | "volume" | "speed" | "quality" | "audioQuality"
            | "overlay" | "previous" | "next" | "select" => {
                if command["epoch"].as_u64() != Some(self.media.controller_epoch) {
                    return "stale";
                }
                let status = &self.player.status;
                let mut player = json!({"active":self.media.playing()});
                match key {
                    "play" | "pause" => {
                        player["paused"] = json!(status.paused);
                        player["ended"] = json!(status.ended);
                        player["failed"] = json!(status.error.is_some());
                        if key == "play" && !self.media.playing() {
                            player["dormant"] = json!(self.queue.dormant_item().is_some());
                        }
                    }
                    "previous" => player["available"] = json!(self.queue.can_prev()),
                    "next" => player["available"] = json!(self.queue.can_next()),
                    "select" => {
                        let Some(index) =
                            value["index"].as_u64().and_then(|v| u32::try_from(v).ok())
                        else {
                            return "invalid";
                        };
                        if !value["revision"].is_string()
                            || !value["videoId"].is_string()
                            || !value["partId"].is_string()
                        {
                            return "invalid";
                        }
                        // Read the latest owner-thread projection at dispatch, never
                        // the worker's sampled queue. Only this row crosses the VM.
                        let queue = &self.queue.controller()["queue"];
                        player["selection"] = json!({"index":index,"revision":value["revision"],"videoId":value["videoId"],"partId":value["partId"]});
                        if let Some(row) = items(&queue["items"]).get(index as usize) {
                            player["row"] = json!({"index":index,"revision":queue["revision"],"videoId":row["videoId"],"partId":row["partId"]});
                        }
                    }
                    "overlay" => {}
                    _ => {
                        let Some(n) = value.as_f64().filter(|v| v.abs() <= 9007199254740991.)
                        else {
                            return "invalid";
                        };
                        if matches!(key, "seek" | "quality" | "audioQuality") && !value.is_u64() {
                            return "invalid";
                        }
                        event["value"] = json!(n);
                        player["live"] = json!(status.live);
                        player["failed"] = json!(status.error.is_some());
                        if matches!(key, "quality" | "audioQuality") {
                            player["offline"] = json!(status.offline);
                            player["loading"] = json!(status.loading);
                            let (current, options) = if key == "quality" {
                                (status.quality, &status.qualities)
                            } else {
                                (status.audio_quality, &status.audio_qualities)
                            };
                            player["current"] = json!(current);
                            player["options"] = json!(options);
                        }
                    }
                }
                event["player"] = player;
            }
            _ => return "unavailable",
        }
        let plan = match self.plugin_decision(&event) {
            Ok(plan) => plan,
            Err(e) => {
                self.notify(e);
                return "unavailable";
            }
        };
        match s(&plan["status"]) {
            "accepted" => {}
            "invalid" => return "invalid",
            "busy" => return "busy",
            "stale" => return "stale",
            "unavailable" => return "unavailable",
            _ => {
                self.notify("无效的控制器回执");
                return "unavailable";
            }
        }
        match (s(&plan["intent"]), key) {
            ("network", "connect" | "get") => {
                let wake = self.wake.clone();
                if self
                    .controllers
                    .start_network(request, self.runtime.handle(), move || {
                        wake.wake();
                    })
                    .is_err()
                {
                    return "invalid";
                }
            }
            ("socket", "send" | "close") => return self.controllers.socket_command(request),
            ("document", "open" | "save") => {
                match self.controllers.begin_document(request, &self.path) {
                    Ok(Some(dialog)) => self.show_controller_dialog(dialog),
                    Ok(None) => {}
                    Err(e) => {
                        self.notify(e.to_string());
                        return "invalid";
                    }
                }
            }
            ("parameter", "set" | "setMany" | "resetParameters") | ("task", "run" | "cancel") => {
                self.extension_request(key, &target)
            }
            ("overlay", "overlay") => {
                if self
                    .controllers
                    .set_overlays(request, self.media.controller_epoch)
                    .is_err()
                {
                    return "invalid";
                }
                self.invalidate();
            }
            ("toggle", "play" | "pause") => self.media_action(engine, "player.toggle", Value::Null),
            ("seek", "seek") => self.media_action(engine, "player.seek", value.clone()),
            ("speed", "speed") => self.media_action(engine, "player.speed", value.clone()),
            ("volume", "volume") => self.media_action(engine, "player.volume", value.clone()),
            ("quality", "quality") => self.media_action(engine, "player.quality", value.clone()),
            ("audioQuality", "audioQuality") => {
                self.media_action(engine, "player.audioQuality", value.clone())
            }
            ("previous", "previous") => self.media_action(engine, "player.prev", Value::Null),
            ("next", "next") => self.media_action(engine, "player.next", Value::Null),
            ("select", "select") => {
                // Queue's TS handler rechecks revision and identity at mutation.
                let row = &event["player"]["selection"];
                if let Err(error) =
                    self.queue
                        .handle("queue.play", row.clone(), self.player.status.position_ms)
                {
                    self.notify(error);
                    return "unavailable";
                }
                self.invalidate();
            }
            ("", "play" | "pause" | "quality" | "audioQuality") => {}
            _ => {
                self.notify("无效的控制器操作");
                return "unavailable";
            }
        }
        "accepted"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m01_delayed_select_is_stale_after_aba_and_only_fresh_action_plays() {
        let root = tempfile::tempdir().unwrap();
        let mut engine = UiEngine::new();
        let mut app = App::new_for_test(root.path().into(), true, &mut engine).unwrap();
        app.runtime
            .block_on(
                app.host
                    .dispatch("settings.update", json!({"enablePlayQueue":true})),
            )
            .unwrap();
        app.queue.handle("queue.refresh", Value::Null, 0).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !app.queue.enabled() {
            assert!(Instant::now() < deadline, "queue settings not applied");
            app.queue.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
        app.queue.enqueue(
            vec![
                json!({"videoId":"BV1","partId":"1"}),
                json!({"videoId":"BV1","partId":u64::MAX,"coverId":"fixture-private-cover"}),
            ],
            false,
        );
        let id = "test.select";
        let item = json!({"api":3,"id":id,"revision":"r1","controller":true,"enabled":true});
        app.extensions
            .update(json!({"device":{"hostApi":3},"items":[item],"scanned":true,"complete":true}));
        app.controllers.set_device(app.extensions.device());
        app.controllers.sync(root.path(), &[item], || {}, |_| Ok(r#"
            globalThis.__mbxActivate = ctx => {
              const results = [];
              ctx.on('result', r => { results.push(r.status); ctx.publish({results}); });
              ctx.player.action('pick','选曲', () => {
                const {queue,epoch} = ctx.player.snapshot();
                if (ctx.host.api() !== 3 || JSON.stringify(queue).includes('fixture-private-cover') ||
                    !ctx.player.select(1,epoch,queue.revision)) throw Error('select failed');
              });
            };
        "#.into()));
        let mut poll = |app: &mut App, count: usize| {
            loop {
                app.poll_controllers(&mut engine, Instant::now());
                assert!(
                    app.controllers.error(id).is_none(),
                    "{:?}",
                    app.controllers.error(id)
                );
                if !app.controllers.actions(id).is_empty()
                    && items(&app.controllers.state(id)["results"]).len() >= count
                {
                    return;
                }
                assert!(
                    Instant::now() < deadline,
                    "missing controller result {count}"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        poll(&mut app, 0);
        let pick = json!({"id":id,"revision":"r1","action":"pick"});
        let epoch = app.media.controller_epoch;
        app.controller_action(pick.clone());
        // The worker already owns the snapshot. Restore the very same row
        // before the owner thread drains its request.
        app.queue.handle("queue.up", json!({"index":1}), 0).unwrap();
        app.queue
            .handle("queue.down", json!({"index":0}), 0)
            .unwrap();
        assert_eq!(app.media.controller_epoch, epoch);
        poll(&mut app, 1);
        assert_eq!(app.controllers.state(id)["results"], json!(["stale"]));
        assert!(app.queue.take_action().is_none());
        app.controller_action(pick);
        poll(&mut app, 2);
        assert_eq!(
            app.controllers.state(id)["results"],
            json!(["stale", "accepted"])
        );
        assert!(
            matches!(app.queue.take_action(), Some(Action::Play { part_id, .. }) if part_id == u64::MAX.to_string())
        );
        assert!(app.queue.take_action().is_none());
    }
}
