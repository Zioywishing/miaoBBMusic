//! Cross-platform MBX 2 extension command dispatch via `PlatformBridge`.
//!
//! Desktop/Headless execute synchronously against `desktop_store::Store`, while
//! Android enqueues non-blocking `PlatformCommand::ExtensionCommand` requests
//! resolved asynchronously through `PlatformEvent::ExtensionReply` and a local
//! revision-scoped script cache (zero synchronous JNI blocking).
use super::*;
use crate::platform::ExtensionOutcome;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct ExtensionBridgeState {
    scripts: HashMap<(String, String, String), std::result::Result<String, String>>,
    pending_scripts: HashMap<u64, (String, String, String)>,
}

fn script_key(kind: &str, target: &Value) -> (String, String, String) {
    (
        kind.to_owned(),
        s(&target["id"]).to_owned(),
        s(&target["revision"]).to_owned(),
    )
}

fn extract_script(reply: std::result::Result<Value, String>, fallback: &str) -> std::result::Result<String, String> {
    let val = reply?;
    val["script"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| val["error"].as_str().unwrap_or(fallback).to_owned())
}

impl App {
    pub(super) fn extensions_changed(&mut self) {
        self.extension_request("state", &json!({}));
    }

    pub(super) fn extension_request(&mut self, method: &str, data: &Value) {
        match self.platform.extension_command(method, data) {
            ExtensionOutcome::Immediate(reply) => self.apply_extension_reply(method, reply),
            ExtensionOutcome::Pending(_) => {}
        }
    }

    pub(super) fn apply_extension_reply(
        &mut self,
        method: &str,
        reply: std::result::Result<Value, String>,
    ) {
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

    pub(super) fn on_extension_reply(
        &mut self,
        seq: u64,
        method: String,
        reply: std::result::Result<Value, String>,
    ) {
        if let Some(key) = self.ext_bridge.pending_scripts.remove(&seq) {
            let fallback = if key.0 == "panel" {
                "未找到插件面板"
            } else {
                "未找到插件控制器"
            };
            let script = extract_script(reply, fallback);
            let kind = key.0.clone();
            self.ext_bridge.scripts.insert(key, script);
            if kind == "panel" {
                self.extensions.release();
                self.invalidate();
            } else {
                self.sync_controllers();
            }
            return;
        }
        self.apply_extension_reply(&method, reply);
    }

    pub(super) fn fetch_extension_script(
        &mut self,
        kind: &str,
        target: &Value,
        fallback: &str,
    ) -> Option<std::result::Result<String, String>> {
        let key = script_key(kind, target);
        if let Some(cached) = self.ext_bridge.scripts.get(&key) {
            return Some(cached.clone());
        }
        if self.ext_bridge.pending_scripts.values().any(|k| k == &key) {
            return None;
        }
        match self.platform.extension_command(kind, target) {
            ExtensionOutcome::Immediate(reply) => Some(extract_script(reply, fallback)),
            ExtensionOutcome::Pending(seq) => {
                self.ext_bridge.pending_scripts.insert(seq, key);
                None
            }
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

    pub(super) fn poll_extensions(&mut self, engine: &mut UiEngine, now: Instant) {
        self.poll_controllers(engine, now);
        let in_drawer = matches!(&self.modal, Some(Modal::Drawer(t)) if t == "extension")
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
        // Pre-fetch asynchronously when running on Android so sync_panel never blocks.
        if let Some(item) = self
            .extensions
            .items()
            .iter()
            .find(|item| item["id"] == id && item["enabled"] == true && item["panel"] != false)
            .cloned()
        {
            let target = json!({"id": item["id"], "revision": item["revision"]});
            if let Some(script) = self.fetch_extension_script("panel", &target, "未找到插件面板")
                && self.extensions.sync_panel(&id, |_| script)
            {
                self.invalidate();
            }
        } else if self.extensions.sync_panel(&id, |_| Err("未找到插件面板".into())) {
            self.invalidate();
        }
    }

    pub(super) fn finish_extension_update(&mut self) {
        if let Some(request) = self.extensions.take_deferred() {
            self.extension_request("install", &request);
        }
    }

    pub(super) fn extension_action(&mut self, engine: &mut UiEngine, key: &'static str, mut arg: Value) {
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
                    self.dispatch(engine, Action::Back);
                }
            }
            "controller" => self.controller_action(arg),
            "graph" | "move" => {
                self.extension_request(method, &arg);
                self.invalidate();
            }
            "open" => {
                self.extensions.drawer_id = s(&arg["id"]).to_owned();
                self.media_action(engine, "player.more", json!("extension"));
            }
            "reload" => {
                self.extensions.release();
                self.invalidate();
            }
            "enable" | "disable" | "set" | "setMany" | "resetParameters" | "run" | "cancel"
            | "modelSelect" | "modelRemove" | "modelImport" | "modelCancel" => {
                // UI hits from a stale, hidden or unloaded panel have no authority.
                let id = s(&arg["id"]);
                let shown = matches!(&self.modal, Some(Modal::Drawer(t)) if t == "extension" && self.extensions.drawer_id == id)
                    || (self.screen.route.name == "plugin"
                        && self.screen.route.params["extension"] == true
                        && self.screen.route.params["id"] == id);
                if !shown {
                    return;
                }
                if self.platform.platform_id() == "android"
                    && method == "enable"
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
