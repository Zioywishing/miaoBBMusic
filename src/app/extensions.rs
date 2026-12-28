//! Cross-platform MBX 2 extension command dispatch via `PlatformBridge`.
//!
//! Desktop/Headless execute synchronously against `desktop_store::Store`, while
//! Android enqueues non-blocking `PlatformCommand::ExtensionCommand` requests
//! resolved asynchronously through `PlatformEvent::ExtensionReply` and a local
//! revision-scoped script cache (zero synchronous JNI blocking).
use super::*;
use crate::platform::ExtensionOutcome;
use std::collections::HashMap;

pub(super) enum EffectsIntent {
    ApplyScene,
    BypassOn(Vec<Value>),
    BypassOff,
    Move(Vec<Value>),
}

pub(super) struct PendingEffects {
    pub targets: Vec<Value>,
    pub intent: EffectsIntent,
}

#[derive(Default)]
pub(super) struct ExtensionBridgeState {
    /// Positive revision-scoped script cache (`Ok` only — errors are never permanently locked).
    scripts: HashMap<(String, String, String), String>,
    /// Transient per-mount script load errors to avoid spamming retries on every tick;
    /// cleared on `reload`, panel close, or catalog change.
    script_errors: HashMap<(String, String, String), String>,
    pending_scripts: HashMap<u64, (String, String, String)>,
    pending_back: HashMap<u64, String>,
    pub(super) pending_effects: HashMap<u64, PendingEffects>,
    pub(super) latest_effects_seq: u64,
    panel_was_visible: bool,
}

impl ExtensionBridgeState {
    pub(super) fn invalidate_plugin(&mut self, id: &str) {
        if id.is_empty() {
            self.scripts.clear();
            self.script_errors.clear();
            self.pending_scripts.clear();
        } else {
            self.scripts.retain(|k, _| k.1 != id);
            self.script_errors.retain(|k, _| k.1 != id);
            self.pending_scripts.retain(|_, k| k.1 != id);
        }
    }

    pub(super) fn clear_panel_errors(&mut self) {
        self.script_errors.retain(|k, _| k.0 != "panel");
    }

    pub(super) fn prune_to_catalog(&mut self, items: &[Value]) {
        self.script_errors.clear();
        self.scripts.retain(|k, _| {
            items
                .iter()
                .any(|item| item["id"] == k.1 && item["revision"] == k.2 && item["enabled"] == true)
        });
    }
}

fn script_key(kind: &str, target: &Value) -> (String, String, String) {
    (
        kind.to_owned(),
        s(&target["id"]).to_owned(),
        s(&target["revision"]).to_owned(),
    )
}

fn extract_script(
    reply: std::result::Result<Value, String>,
    fallback: &str,
) -> std::result::Result<String, String> {
    let val = reply?;
    val["script"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| val["error"].as_str().unwrap_or(fallback).to_owned())
}

fn structural_item(item: &Value) -> Value {
    let mut copy = item.clone();
    if let Some(obj) = copy.as_object_mut()
        && let Some(stats) = obj.get("stats").cloned()
    {
        // Keep only status-bearing stats fields so live frame/telemetry counter
        // ticks alone never force 750 ms full-scene rebuilds or audio re-syncs.
        let active_frames = stats["frames"].as_u64().unwrap_or(0) > 0;
        let mut kept = json!({
            "ready": stats["ready"],
            "windowState": stats["windowState"],
            "modelState": stats["modelState"],
            "hasFrames": active_frames,
        });
        if item["frameMode"] == "interpolate" {
            kept["detail"] = stats["detail"].clone();
            kept["effectiveFps"] = stats["effectiveFps"].clone();
            kept["inserted"] = stats["inserted"].clone();
            kept["late"] = stats["late"].clone();
        }
        obj.insert("stats".into(), kept);
    }
    copy
}

fn structural_catalog(items: &[Value]) -> Vec<Value> {
    items.iter().map(structural_item).collect()
}

fn structural_state_changed(old_items: &[Value], new_state: &Value) -> bool {
    let new_items = new_state["items"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if old_items.len() != new_items.len() {
        return true;
    }
    structural_catalog(old_items) != structural_catalog(new_items)
}

impl App {
    pub(super) fn extensions_changed(&mut self) {
        self.extension_request("state", &json!({}));
    }

    pub(super) fn extension_request(&mut self, method: &str, data: &Value) {
        match self.platform.extension_command(method, data) {
            ExtensionOutcome::Immediate(reply) => {
                self.apply_extension_reply(method, reply);
            }
            ExtensionOutcome::Pending(_) => {}
        }
    }

    /// Applies an extension catalog reply and returns `true` if the reply
    /// carried a valid `items` array with no error message.
    pub(super) fn apply_extension_reply(
        &mut self,
        method: &str,
        reply: std::result::Result<Value, String>,
    ) -> bool {
        match reply {
            Ok(state) => {
                if !state["items"].is_array() {
                    if method != "state" {
                        self.notify(state["error"].as_str().unwrap_or("无法读取插件状态"));
                    }
                    return false;
                }
                let has_error = !s(&state["error"]).is_empty();
                if method != "state" && has_error {
                    self.notify(s(&state["error"]).to_owned());
                }
                let was_active = self.extensions.active_audio_count();
                let structural = method != "state"
                    || structural_state_changed(self.extensions.items(), &state)
                    || state["preview"].is_object();
                // Only a catalog snapshot determines removals. A picker validation
                // error is independent of the last successfully enumerated catalog.
                let complete = state["scanned"] == true && state["complete"] == true;
                let changed = self.extensions.update(state);
                if complete && changed && structural {
                    self.ext_bridge.prune_to_catalog(self.extensions.items());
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
                let panel_open = self.screen.route.name == "plugin"
                    && self.screen.route.params["extension"] == true
                    || matches!(&self.modal, Some(Modal::Drawer(t)) if t == "extension");
                let viewing_custom_panel = panel_open && {
                    let id = if matches!(&self.modal, Some(Modal::Drawer(t)) if t == "extension") {
                        self.extensions.drawer_id.as_str()
                    } else {
                        s(&self.screen.route.params["id"])
                    };
                    self.extensions
                        .items()
                        .iter()
                        .any(|i| i["id"] == id && i["enabled"] == true && i["panel"] != false)
                };
                if changed
                    && (was_active != self.extensions.active_audio_count()
                        || (structural
                            && (matches!(
                                self.screen.route.name,
                                "settings" | "plugin" | "plugins"
                            ) || matches!(&self.modal, Some(Modal::Drawer(_)))))
                        || viewing_custom_panel)
                {
                    self.invalidate()
                }
                !has_error
            }
            Err(e) if method != "state" => {
                self.notify(e);
                false
            }
            Err(_) => false,
        }
    }

    pub(super) fn on_extension_reply(
        &mut self,
        engine: &mut UiEngine,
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
            let kind = key.0.clone();
            match extract_script(reply, fallback) {
                Ok(script) => {
                    self.ext_bridge.script_errors.remove(&key);
                    self.ext_bridge.scripts.insert(key, script);
                }
                Err(err) => {
                    // Never lock a failing script permanently into the positive cache.
                    self.ext_bridge.scripts.remove(&key);
                    self.ext_bridge.script_errors.insert(key, err);
                }
            }
            if kind == "panel" {
                self.invalidate();
            } else {
                self.sync_controllers();
            }
            return;
        }
        let pending_fx = self.ext_bridge.pending_effects.remove(&seq);
        let pending_back = self.ext_bridge.pending_back.remove(&seq);
        let ok = self.apply_extension_reply(&method, reply);
        if let Some(pending) = pending_fx
            && seq == self.ext_bridge.latest_effects_seq
            && ok
        {
            let verified = self.verify_applied_effects(&pending.targets);
            self.finish_effects(pending.intent, verified);
            self.invalidate();
        }
        if let Some(id) = pending_back
            && ok
            && self.screen.route.name == "plugin"
            && (id.is_empty() || s(&self.screen.route.params["id"]) == id)
        {
            self.back(engine);
        }
    }

    pub(super) fn fetch_extension_script(
        &mut self,
        kind: &str,
        target: &Value,
        fallback: &str,
    ) -> Option<std::result::Result<String, String>> {
        let key = script_key(kind, target);
        if let Some(cached) = self.ext_bridge.scripts.get(&key) {
            return Some(Ok(cached.clone()));
        }
        if let Some(err) = self.ext_bridge.script_errors.get(&key) {
            return Some(Err(err.clone()));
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
            || matches!(self.popup.closing(), Some(Modal::Drawer(t)) if t == "extension")
            || self
                .drawer_parent
                .as_ref()
                .is_some_and(|(t, _)| t == "extension");
        let in_page =
            self.screen.route.name == "plugin" && self.screen.route.params["extension"] == true;
        let visible = in_drawer || in_page;
        if !visible {
            if self.ext_bridge.panel_was_visible {
                self.ext_bridge.panel_was_visible = false;
                self.extensions.release();
                self.ext_bridge.clear_panel_errors();
            }
            if !self.controllers.watches_stats() {
                self.extensions.next_stats = None;
                return;
            }
        } else {
            self.ext_bridge.panel_was_visible = true;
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
        } else if self
            .extensions
            .sync_panel(&id, |_| Err("未找到插件面板".into()))
        {
            self.invalidate();
        }
    }

    pub(super) fn finish_extension_update(&mut self) {
        if let Some(request) = self.extensions.take_deferred() {
            self.extension_request("install", &request);
        }
    }

    pub(super) fn extension_action(
        &mut self,
        engine: &mut UiEngine,
        key: &'static str,
        mut arg: Value,
    ) {
        let Some(method) = key.strip_prefix("extension.") else {
            return;
        };
        if method == "refresh" {
            self.ext_bridge.script_errors.clear();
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
            self.ext_bridge.script_errors.clear();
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
                let id = s(&arg["id"]).to_owned();
                self.ext_bridge.invalidate_plugin(&id);
                let on_detail = self.screen.route.name == "plugin";
                match self.platform.extension_command(method, &arg) {
                    ExtensionOutcome::Immediate(reply) => {
                        let ok = self.apply_extension_reply(method, reply);
                        if ok && on_detail {
                            self.dispatch(engine, Action::Back);
                        }
                    }
                    ExtensionOutcome::Pending(seq) => {
                        if on_detail {
                            self.ext_bridge.pending_back.insert(seq, id);
                        }
                    }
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
                self.ext_bridge.invalidate_plugin(s(&arg["id"]));
                self.extensions.release();
                self.sync_controllers();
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
                if matches!(method, "enable" | "disable") {
                    self.ext_bridge.invalidate_plugin(id);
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
