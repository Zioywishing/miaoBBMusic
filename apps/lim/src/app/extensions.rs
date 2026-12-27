//! Android plugin discovery and DSP belong to LimExtensions. Only JSON control
//! data crosses JNI on the Activity looper. No plugin code can call this bridge.
use super::*;

impl App {
    pub(super) fn extensions_changed(&mut self) {
        self.extension_request("state", &json!({}));
    }

    pub(super) fn extension_request(&mut self, method: &str, data: &Value) {
        #[cfg(target_os = "android")]
        let reply = android::extension_command(method, data);
        #[cfg(not(target_os = "android"))]
        let reply = self.desktop_plugins.command(method, data);
        match reply {
            Ok(state) => {
                if !state["items"].is_array() {
                    if method != "state" {
                        self.notify(state["error"].as_str().unwrap_or("无法读取插件状态"));
                    }
                    return;
                }
                if method != "state" && !s(&state["error"]).is_empty() {
                    self.notify(s(&state["error"]).to_owned());
                }
                let was_active = self.extensions.active_audio_count();
                // Only a catalog snapshot determines removals. A picker validation
                // error is independent of the last successfully enumerated catalog.
                let complete = state["scanned"] == true && state["complete"] == true;
                let changed = self.extensions.update(state);
                if complete && changed {
                    self.player.sync_effects(self.extensions.items());
                    self.media.plugins = self
                        .extensions
                        .items()
                        .iter()
                        .filter(|i| i["effect"].is_object())
                        .cloned()
                        .collect();
                    self.sync_controllers();
                }
                if changed
                    && (was_active != self.extensions.active_audio_count()
                        || matches!(self.screen.route.name, "settings" | "plugin" | "plugins")
                        || matches!(&self.modal, Some(Modal::Drawer(_))))
                {
                    self.invalidate()
                }
            }
            Err(e) if method != "state" => self.notify(e),
            Err(_) => {}
        }
    }
    pub(super) fn load_extension_page(&mut self, route: &Route) -> bool {
        if !matches!(route.name, "plugin" | "plugins") {
            return false;
        }
        self.screen.page = Page::default().into();
        self.screen.stale = false;
        if route.name == "plugin" {
            self.screen.route.params["extension"] = true.into();
            self.extensions_changed();
        } else if route.name == "plugins" {
            self.extension_request("refresh", &json!({}));
        } else {
            self.extensions_changed();
        }
        true
    }
    pub(super) fn poll_extensions(&mut self, now: Instant) {
        self.poll_controllers();
        let in_drawer = matches!(&self.modal,Some(Modal::Drawer(t)) if t=="extension")
            || self
                .drawer_parent
                .as_ref()
                .is_some_and(|(t, _)| t == "extension");
        let in_page =
            self.screen.route.name == "plugin" && self.screen.route.params["extension"] == true;
        let visible = in_drawer || in_page;
        if !visible {
            self.extensions.release();
            if !self.controllers.watches_stats() {
                self.extensions.next_stats = None;
                return;
            }
        }
        let due = self.extensions.next_stats.is_none_or(|t| now >= t);
        if due && self.pointer.is_none() {
            self.extensions.next_stats = Some(now + Duration::from_millis(750));
            self.extensions_changed();
        }
        if !visible {
            return;
        }
        let id = if in_drawer {
            self.extensions.drawer_id.clone()
        } else {
            s(&self.screen.route.params["id"]).to_string()
        };
        let actions = self.controllers.actions(&id);
        let controller_state = self.controllers.state(&id).clone();
        let err = self.controllers.error(&id).map(str::to_owned);
        if self.extensions.controller_view(
            &id,
            actions,
            controller_state,
            err,
            self.controllers.task(&id).clone(),
        ) {
            self.invalidate();
        }
        if self.extensions.sync_panel(&id, |target| {
            #[cfg(target_os = "android")]
            let reply = android::extension_command("panel", target)?;
            #[cfg(not(target_os = "android"))]
            let reply = self.desktop_plugins.command("panel", target)?;
            reply["script"].as_str().map(str::to_owned).ok_or_else(|| {
                reply["error"]
                    .as_str()
                    .unwrap_or("未找到插件面板")
                    .to_string()
            })
        }) {
            self.invalidate();
        }
    }
    pub(super) fn finish_extension_update(&mut self) {
        if let Some(request) = self.extensions.take_deferred() {
            self.extension_request("install", &request);
        }
    }

    pub(super) fn extension_action(&mut self, key: &'static str, mut arg: Value) {
        let Some(method) = key.strip_prefix("extension.") else {
            return;
        };
        if method == "refresh" {
            self.extension_request("refresh", &json!({}));
            return;
        }
        if method == "defer" && self.screen.route.name == "plugins" {
            if self.extensions.defer(&arg) {
                if !self.media.playing() || self.player.status.ended {
                    self.finish_extension_update();
                }
                self.invalidate();
            } else {
                self.notify("插件版本已变，请重新打开。");
            }
            return;
        }
        if matches!(method, "import" | "install" | "discard") && self.screen.route.name == "plugins"
        {
            if !arg.is_object() {
                arg = json!({});
            }
            self.extension_request(method, &arg);
            return;
        }
        if !self.extensions.accepts(&arg) {
            self.notify("插件版本已变，请重新打开。");
            self.extensions_changed();
            return;
        }
        match method {
            "remove" | "rollback" if matches!(self.screen.route.name, "plugins" | "plugin") => {
                self.extension_request(method, &arg);
                if self.screen.route.name == "plugin" {
                    self.dispatch(Action::Back);
                }
            }
            "controller" => self.controller_action(arg),
            "graph" | "move" => {
                self.extension_request(method, &arg);
                self.invalidate();
            }
            "open" => {
                self.extensions.drawer_id = s(&arg["id"]).to_owned();
                self.media_action("player.more", json!("extension"));
            }
            "reload" => {
                self.extensions.release();
                self.invalidate();
            }
            "enable" | "disable" | "set" | "setMany" | "resetParameters" | "run" | "cancel"
            | "modelSelect" | "modelRemove" | "modelImport" | "modelCancel" => {
                // UI hits from a stale, hidden or unloaded panel have no authority.
                let id = s(&arg["id"]);
                let shown = matches!(&self.modal,Some(Modal::Drawer(t)) if t=="extension" && self.extensions.drawer_id==id)
                    || (self.screen.route.name == "plugin"
                        && self.screen.route.params["extension"] == true
                        && self.screen.route.params["id"] == id);
                if !shown {
                    return;
                }
                #[cfg(target_os = "android")]
                if method == "enable"
                    && let Some(item) = self.extensions.items().iter().find(|i| i["id"] == id)
                    && let Some(initial) =
                        crate::plugin_support::previous_settings(&self.path, item)
                {
                    arg["initial"] = initial;
                }
                if method == "set" {
                    let Some(v) = arg["value"].as_f64().filter(|v| v.is_finite()) else {
                        return;
                    };
                    arg["value"] = v.clamp(0., 1.).into();
                }
                self.extension_request(method, &arg);
                self.invalidate();
            }
            _ => {}
        }
    }
}
