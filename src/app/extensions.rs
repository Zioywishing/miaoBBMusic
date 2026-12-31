//! Cross-platform MBX 3 extension command dispatch via `PlatformBridge`.
//!
//! Desktop/Headless execute synchronously against `desktop_store::Store`, while
//! Android enqueues non-blocking `PlatformCommand::ExtensionCommand` requests
//! resolved asynchronously through `PlatformEvent::ExtensionReply` and a local
//! revision-scoped script cache (zero synchronous JNI blocking).
use super::*;
use crate::platform::ExtensionOutcome;
use std::collections::HashMap;

struct PendingEffects {
    targets: Vec<Value>,
    intent: String,
    nodes: Vec<Value>,
}

struct Removal {
    ready: bool,
    awaiting: Option<u64>,
}

#[derive(Default, serde::Deserialize)]
struct Surface {
    panel: Option<String>,
    interactive: bool,
    load: Option<String>,
}

#[derive(Default)]
pub(super) struct ExtensionBridgeState {
    /// Positive revision-scoped script cache (`Ok` only — errors are never permanently locked).
    scripts: HashMap<(String, String, String), String>,
    /// Transient per-mount script load errors to avoid spamming retries on every tick;
    /// cleared on `reload`, panel close, or catalog change.
    script_errors: HashMap<(String, String, String), String>,
    pending_scripts: HashMap<u64, (String, String, String)>,
    pending: HashMap<u64, (String, String)>,
    removal: Option<Removal>,
    effects: Option<(u64, PendingEffects)>,
    surface_key: Option<(u64, String, String, String, bool, bool, bool)>,
    surface: Surface,
    panel_id: String,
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
        let current = |k: &(String, String, String)| {
            items
                .iter()
                .any(|item| item["id"] == k.1 && item["revision"] == k.2 && item["enabled"] == true)
        };
        self.scripts.retain(|k, _| current(k));
        self.pending_scripts.retain(|_, k| current(k));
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

fn rows(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn identity(v: &Value) -> Value {
    json!({"id":s(&v["id"]),"revision":s(&v["revision"])})
}

fn preview(v: &Value) -> Value {
    if !v.is_object() {
        return Value::Null;
    }
    json!({"id":s(&v["id"]),"revision":s(&v["revision"]),"signerChanged":v["signerChanged"]==true,
        "native":v["native"]==true,"effect":v["effect"].is_object()})
}

// Never pass a platform catalogue to the application VM. It contains native
// service paths, providers, model URLs and arbitrary task/telemetry data.
fn describe(v: &Value, method: &str) -> Value {
    if !matches!(
        method,
        "catalog" | "enable" | "remove" | "rollback" | "graph"
    ) && !method.starts_with("model")
    {
        return json!({"id":s(&v["id"]),"revision":s(&v["revision"]),"name":"",
            "enabled":v["enabled"]==true,"controller":v["controller"]==true,
            "running":v["running"]==true,"ready":v["connected"]==true && v["stats"]["ready"]==true,
            "pcm":v["pcm"]==true});
    }
    let models: Vec<_> = rows(&v["models"])
        .iter()
        .map(|m| {
            json!({
                "id":s(&m["id"]),"name":s(&m["name"]),"local":m["local"]==true,
                "mb":format!("{:.1}",m["size_bytes"].as_f64().unwrap_or(0.)/1e6)
            })
        })
        .collect();
    let mut out = json!({"id":s(&v["id"]),"revision":s(&v["revision"]),"name":s(&v["name"]),
        "native":v["native"]==true,"effect":v["effect"].is_object(),"controller":v["controller"]==true,
        "enabled":v["enabled"]==true,"error":!s(&v["error"]).is_empty(),
        "ready":v["connected"]==true && v["stats"]["ready"]==true,
        "window":v["window"]==true,"pcm":v["pcm"]==true,"bundled":v["bundled"]==true,
        "rollback":v["rollback"]==true,"hasBuiltin":v["hasBuiltin"]==true,
        "running":v["running"]==true,"transferring":v["modelProgress"].is_number(),
        "selectedModel":s(&v["selectedModel"]),"models":models});
    if method == "catalog" {
        out["kind"] = json!(s(&v["kind"]));
        out["signed"] = json!(v["signed"] == true);
    }
    if method == "graph" {
        out["saved"] = json!(
            rows(&v["graph"]["saved"])
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
        );
        out["presets"] = json!(
            rows(&v["graphPresets"])
                .iter()
                .map(|v| s(&v["id"]))
                .collect::<Vec<_>>()
        );
        out["routed"] = json!(!s(&v["graph"]["active"]).is_empty());
    }
    out
}

fn public_error(error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if error.contains(['/', '\\'])
        || [
            "token=",
            "authorization",
            "cookie",
            "bearer ",
            "sessdata",
            "password=",
            "secret=",
        ]
        .iter()
        .any(|k| lower.contains(*k))
    {
        "插件操作失败，请检查插件来源、权限和文件状态".into()
    } else {
        error.chars().take(256).collect()
    }
}

impl App {
    pub(super) fn plugin_decision(&self, event: &Value) -> crate::model::Result<Value> {
        self.scene
            .script
            .program()
            .plugins(event)
            .map_err(|_| "插件操作处理失败，请重试".into())
    }
    pub(super) fn extensions_changed(&mut self) {
        if !self
            .ext_bridge
            .pending
            .values()
            .any(|(method, _)| method == "state")
        {
            self.extension_request("state", &json!({}));
        }
    }
    pub(super) fn extension_request(&mut self, method: &str, data: &Value) {
        match self.platform.extension_command(method, data) {
            ExtensionOutcome::Immediate(reply) => {
                self.apply_extension_reply(method, reply);
            }
            ExtensionOutcome::Pending(seq) => {
                if matches!(method, "rollback" | "remove")
                    && let Some(request) = &mut self.ext_bridge.removal
                {
                    request.awaiting = Some(seq);
                }
                self.ext_bridge
                    .pending
                    .insert(seq, (method.into(), s(&data["id"]).into()));
            }
        }
    }
    pub(super) fn apply_extension_reply(
        &mut self,
        method: &str,
        reply: std::result::Result<Value, String>,
    ) -> bool {
        let mut state = match reply {
            Ok(state) if state["items"].is_array() => state,
            other => {
                let err = match other {
                    Ok(v) => v["error"].as_str().unwrap_or("无法读取插件状态").to_owned(),
                    Err(e) => e,
                };
                let sanitized = public_error(&err);
                self.notify(sanitized.clone());
                if matches!(method, "state" | "refresh") {
                    self.extensions.state["error"] = json!(sanitized);
                    self.extensions.state["loading"] = json!(false);
                    self.invalidate();
                }
                if matches!(method, "remove" | "rollback") {
                    self.ext_bridge.removal = None;
                }
                return false;
            }
        };
        let failed = !s(&state["error"]).is_empty();
        if failed {
            let error = public_error(s(&state["error"]));
            if method != "state" || self.extensions.state["error"] != error {
                self.notify(error.clone());
            }
            state["error"] = json!(error);
        }
        if let Some(items) = state["items"].as_array_mut() {
            for item in items {
                if let Some(error) = item["error"].as_str().filter(|v| !v.is_empty()) {
                    item["error"] = json!(public_error(error));
                }
            }
        }
        let complete = state["scanned"] == true && state["complete"] == true;
        if !complete {
            // Incomplete scans can report loading/errors. Absence never revokes
            // an existing activation or purges its private data.
            for key in ["items", "unavailable", "device", "preview"] {
                if !self.extensions.state[key].is_null() {
                    state[key] = self.extensions.state[key].clone();
                } else if key == "items" {
                    state[key] = json!([]);
                }
            }
        }
        let structural = method != "state"
            || structural_state_changed(self.extensions.items(), &state)
            || [
                "mbx",
                "loading",
                "preview",
                "error",
                "scanned",
                "complete",
                "unavailable",
                "device",
            ]
            .iter()
            .any(|k| self.extensions.state[*k] != state[*k]);
        if structural || self.ext_bridge.removal.is_some() {
            let awaiting = self
                .ext_bridge
                .removal
                .as_ref()
                .is_none_or(|r| r.awaiting.is_some());
            let detail = if self.screen.route.name == "plugin" {
                s(&self.screen.route.params["id"])
            } else {
                ""
            };
            let event = json!({"type":"catalog","scanned":state["scanned"]==true,"complete":state["complete"]==true,
                "loading":state["loading"]==true,"failed":failed,"awaiting":awaiting,"page":self.generation,"detail":detail,
                "preview":preview(&state["preview"]),
                "items":rows(&state["items"]).iter().map(|v|describe(v,"catalog")).collect::<Vec<_>>()});
            let view = match self.plugin_decision(&event) {
                Ok(v) => v,
                Err(e) => {
                    self.notify(e);
                    self.ext_bridge.removal = None;
                    return false;
                }
            };
            if let Some(r) = &mut self.ext_bridge.removal
                && r.awaiting.is_none()
            {
                if view["back"] == true {
                    r.ready = true;
                } else if view["wait"] != true {
                    self.ext_bridge.removal = None;
                }
            }
            self.extensions.view = view;
        }
        let was_active = self.extensions.active_audio_count();
        let changed = self.extensions.update(state);
        if structural {
            self.extensions
                .observe_preview(&self.scene.script.program());
        }
        if complete && self.extensions.view["complete"] == true && changed {
            if structural {
                self.ext_bridge.prune_to_catalog(self.extensions.items());
                self.extensions.project_scene();
                #[cfg(not(target_os = "android"))]
                self.player.sync_effects(self.extensions.items());
            }
            if structural || self.controllers.watches_stats() {
                self.sync_controllers();
            }
        }
        if changed
            && (was_active != self.extensions.active_audio_count()
                || (structural
                    && (matches!(self.screen.route.name, "settings" | "plugin" | "plugins")
                        || matches!(&self.modal, Some(Modal::Drawer(_)))))
                || self.extensions.items().iter().any(|i| {
                    i["id"] == self.ext_bridge.panel_id
                        && i["enabled"] == true
                        && i["panel"] != false
                }))
        {
            self.invalidate()
        }
        complete && !failed
    }

    fn finish_removal(&mut self, engine: &mut UiEngine) {
        if !self.ext_bridge.removal.as_ref().is_some_and(|r| r.ready) {
            return;
        }
        self.ext_bridge.removal = None;
        let detail = if self.screen.route.name == "plugin" {
            s(&self.screen.route.params["id"])
        } else {
            ""
        };
        let event = json!({"type":"finishRemoval","page":self.generation,"detail":detail,"open":self.modal.is_some()});
        if self.plugin_decision(&event) == Ok(json!(true)) {
            self.back(engine);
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
            if key.0 != method
                || !self.extensions.items().iter().any(|item| {
                    item["id"] == key.1 && item["revision"] == key.2 && item["enabled"] == true
                })
            {
                return;
            }
            let panel = key.0 == "panel";
            match extract_script(
                reply,
                if panel {
                    "未找到插件面板"
                } else {
                    "未找到插件控制器"
                },
            ) {
                Ok(script) => {
                    self.ext_bridge.script_errors.remove(&key);
                    self.ext_bridge.scripts.insert(key, script);
                }
                Err(e) => {
                    self.ext_bridge.scripts.remove(&key);
                    self.ext_bridge.script_errors.insert(key, public_error(&e));
                }
            }
            if panel {
                self.invalidate()
            } else {
                self.sync_controllers()
            }
            return;
        }
        let Some((expected, _)) = self.ext_bridge.pending.remove(&seq) else {
            return;
        };
        if method != expected {
            self.notify("插件回包类型不匹配");
            if matches!(expected.as_str(), "remove" | "rollback") {
                self.ext_bridge.removal = None;
            }
            return;
        }
        let removal = self
            .ext_bridge
            .removal
            .as_ref()
            .is_some_and(|r| r.awaiting == Some(seq));
        if removal && let Some(r) = &mut self.ext_bridge.removal {
            r.awaiting = None;
        }
        let latest = self
            .ext_bridge
            .effects
            .as_ref()
            .is_some_and(|(id, _)| *id == seq);
        if method == "effects" && !latest {
            return;
        }
        let stale = match self.plugin_decision(&json!({"type":"sequence","seq":seq.to_string()})) {
            Ok(value) => value != true,
            Err(error) => {
                self.notify(error);
                return;
            }
        };
        let ok = if stale {
            reply.is_ok_and(|v| {
                v["items"].is_array()
                    && s(&v["error"]).is_empty()
                    && v["complete"] == true
                    && v["scanned"] == true
            })
        } else {
            self.apply_extension_reply(&method, reply)
        };
        if stale && removal {
            if ok {
                self.extensions_changed();
            } else {
                self.ext_bridge.removal = None;
                self.notify("插件变更未完成");
            }
        }
        if latest
            && let Some((_, pending)) = self.ext_bridge.effects.take()
            && ok
        {
            self.finish_effects(pending);
        }
        self.finish_removal(engine);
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
            ExtensionOutcome::Immediate(reply) => {
                let script = extract_script(reply, fallback).map_err(|e| public_error(&e));
                if let Ok(value) = &script {
                    self.ext_bridge.scripts.insert(key, value.clone());
                }
                Some(script)
            }
            ExtensionOutcome::Pending(seq) => {
                self.ext_bridge.pending_scripts.insert(seq, key);
                None
            }
        }
    }

    pub(super) fn load_extension_page(&mut self, route: &Route) {
        self.screen.page = Page::default().into();
        self.screen.stale = false;
        let event = json!({"type":"surface","page":route.name,"detail":s(&route.params["id"]),
            "drawer":"","parent":false,"closing":false,"blocked":false});
        match self.scene.script.program().plugins::<Surface>(&event) {
            Ok(plan) => match plan.load.as_deref() {
                Some("state") => {
                    self.patch_route(json!({"extension":true}));
                    self.extensions_changed();
                }
                Some("refresh") => self.extension_request("refresh", &json!({})),
                _ => self.notify("插件页面不可用"),
            },
            Err(_) => self.notify("无法打开插件页面"),
        }
    }

    // Only enter the VM when a navigation or modal input changes. A parent
    // drawer and the outgoing frame retain a mount, but cannot send messages.
    fn sync_plugin_surface(&mut self) {
        let drawer = match &self.modal {
            Some(Modal::Drawer(t)) => t.as_str(),
            _ => "",
        };
        let parent = self
            .drawer_parent
            .as_ref()
            .is_some_and(|(t, _)| t == "extension");
        let closing = matches!(self.closing_modal.get(), Some(Modal::Drawer(t)) if t == "extension");
        let detail = if self.screen.route.name == "plugin"
            && self.screen.route.params["extension"] == true
        {
            s(&self.screen.route.params["id"])
        } else {
            ""
        };
        let id = if drawer == "extension" || parent || closing {
            self.extensions.drawer_id.as_str()
        } else {
            detail
        };
        let page = self.screen.route.name;
        let blocked = self.modal.is_some();
        if self.ext_bridge.surface_key.as_ref().is_some_and(|k| {
            k.0 == self.generation
                && k.1 == page
                && k.2 == id
                && k.3 == drawer
                && k.4 == parent
                && k.5 == closing
                && k.6 == blocked
        }) {
            return;
        }
        let key = (
            self.generation,
            page.to_owned(),
            id.to_owned(),
            drawer.to_owned(),
            parent,
            closing,
            blocked,
        );
        let event = json!({"type":"surface","page":page,"detail":detail,"drawer":drawer,
            "parent":parent,"closing":closing,"blocked":blocked});
        let plan = self.scene.script.program().plugins::<Surface>(&event);
        let plan = match plan {
            Ok(plan) => plan,
            Err(_) => {
                self.notify("插件面板状态更新失败");
                Surface::default()
            }
        };
        let next = if plan.panel.is_some() {
            key.2.clone()
        } else {
            String::new()
        };
        if self.ext_bridge.panel_id != next
            || self.ext_bridge.surface.panel != plan.panel
            || self
                .ext_bridge
                .surface_key
                .as_ref()
                .is_some_and(|old| old.0 != self.generation)
        {
            self.extensions
                .clear_panel_host(&mut self.scene.script.extension_panel_host().borrow_mut());
            self.ext_bridge.clear_panel_errors();
        }
        self.ext_bridge.surface_key = Some(key);
        self.ext_bridge.surface = plan;
        self.ext_bridge.panel_id = next;
    }

    pub(super) fn poll_extensions(&mut self, engine: &mut UiEngine, now: Instant) {
        self.finish_removal(engine);
        self.poll_controllers(engine, now);
        self.sync_plugin_surface();
        let visible = !self.ext_bridge.panel_id.is_empty();
        if !visible && !self.controllers.watches_stats() {
            self.extensions.next_stats = None;
            return;
        }
        let due = self.extensions.next_stats.is_none_or(|t| now >= t);
        if due && self.pointer.is_none() {
            self.extensions.next_stats = Some(now + Duration::from_millis(750));
            self.extensions_changed();
        }
        if !visible {
            return;
        }
        let id = self.ext_bridge.panel_id.clone();
        let actions = self.controllers.actions(&id);
        let controller_state = self.controllers.state(&id).clone();
        let err = self.controllers.error(&id).map(public_error);
        if self.extensions.controller_view(
            &id,
            actions,
            controller_state,
            err,
            self.controllers.task(&id).clone(),
        ) {
            self.invalidate();
        }
        if self.extensions.panel_loaded(&id) {
            return;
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
        if let Some(request) = self.extensions.take_deferred(&self.scene.script.program()) {
            let state = &self.extensions.state;
            let pending = self
                .ext_bridge
                .pending
                .values()
                .any(|(m, _)| matches!(m.as_str(), "install" | "discard"));
            match self.plugin_decision(&json!({"type":"playbackBoundary","pending":pending,
                "loading":state["loading"]==true,"complete":state["scanned"]==true && state["complete"]==true})){
                Ok(plan) if plan["op"]=="install"=>self.extension_request("install",&request),
                Ok(plan) if plan["op"]=="reject"=>self.notify(s(&plan["error"]).to_owned()),
                Ok(_)=>{}
                Err(e)=>self.notify(e),
            }
            self.invalidate();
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
        self.sync_plugin_surface();
        let id = s(&arg["id"]).to_owned();
        let item = self.extensions.items().iter().find(|v| v["id"] == id);
        let shown = self.ext_bridge.surface.interactive && self.ext_bridge.panel_id == id;
        if (arg.get("mount").is_some() || arg.get("message").is_some())
            && (!shown || !self.extensions.mounted(&arg))
        {
            self.notify("插件面板已关闭或重载");
            return;
        }
        let state = &self.extensions.state;
        let pending = self.ext_bridge.pending.values().any(|(m, k)| {
            m == method && k == &id && !matches!(method, "set" | "setMany" | "controller" | "move")
        });
        let mut event = json!({"type":"action","method":method,"page":self.screen.route.name,
            "target":identity(&arg),"item":item.map(|v|describe(v,method)),
            "preview":preview(&state["preview"]),"shown":shown,"loading":state["loading"]==true,
            "pending":pending,"playing":self.media.playing() && !self.player.status.ended,
            "message":arg.get("message").is_some(),"model":s(&arg["model"]),
            "replacingWindow":self.extensions.items().iter().any(|i|i["window"]==true && i["enabled"]==true),
            "confirmed":s(&arg["confirmed"])});
        match method {
            "graph" => {
                event["op"] = json!(s(&arg["op"]));
                // Imported graphs are opaque. The native parser owns exact
                // bytes, integer slots, dependency revisions and graph limits.
                event["preset"] = if arg["op"] == "import" {
                    json!(if s(&arg["preset"]).trim().is_empty() {
                        ""
                    } else {
                        "present"
                    })
                } else {
                    json!(s(&arg["preset"]))
                };
            }
            "move" => {
                event["delta"] = json!(arg["delta"].as_i64().and_then(|v| i32::try_from(v).ok()))
            }
            "set" => {
                event["value"] = json!(
                    arg["value"]
                        .as_f64()
                        .filter(|v| v.abs() <= 9007199254740991.)
                )
            }
            "install" | "defer"
                if arg["base"] != item.map(|v| v["revision"].clone()).unwrap_or_default() =>
            {
                self.notify("插件版本已变化，请重新导入");
                return;
            }
            "enable" if item.is_some_and(|i| i["selectedModel"] != arg["model"]) => {
                self.notify("模型已切换，请重新确认");
                return;
            }
            _ => {}
        }
        let plan = match self.plugin_decision(&event) {
            Ok(plan) => plan,
            Err(e) => {
                self.notify(e);
                return;
            }
        };
        let op = s(&plan["op"]);
        match op {
            "reject" => {
                self.notify(s(&plan["error"]).to_owned());
                if plan["refresh"] == true {
                    self.extensions_changed();
                }
                return;
            }
            "refresh" => {
                self.ext_bridge.script_errors.clear();
                self.extension_request("refresh", &json!({}));
                return;
            }
            "defer" => {
                if self.extensions.defer(&self.scene.script.program(), &arg) {
                    self.invalidate()
                } else {
                    self.notify("插件版本已变，请重新打开。")
                }
                return;
            }
            "install" => {
                self.extension_request("install", &identity(&arg));
                return;
            }
            "drawer" => {
                self.extensions.drawer_id = id;
                self.media_action(engine, "player.more", json!("extension"));
                return;
            }
            "invoke" => {
                self.controller_action(arg);
                return;
            }
            "reload" => {
                self.controllers.retry_failed(&id);
                self.ext_bridge.invalidate_plugin(&id);
                self.extensions
                    .clear_panel_host(&mut self.scene.script.extension_panel_host().borrow_mut());
                self.sync_controllers();
                self.invalidate();
                return;
            }
            "change" | "enable" | "set" | "send" => {}
            _ => {
                self.notify("无效的插件操作");
                return;
            }
        }
        // This is an authority boundary: only these exact methods and these
        // fields may reach PlatformBridge. No action name comes from a panel.
        let mut data = identity(&arg);
        match method {
            "import" => data = json!({}),
            "install" | "discard" => {}
            _ if !self.extensions.accepts(&arg) => {
                self.notify("插件版本已变，请重新打开。");
                return;
            }
            "remove" | "rollback" => {
                if self.screen.route.name == "plugin" {
                    if let Err(error) = self.plugin_decision(&json!({"type":"issuedRemoval",
                        "target":data,"page":self.generation}))
                    {
                        self.notify(error);
                        return;
                    }
                    self.ext_bridge.removal = Some(Removal {
                        ready: false,
                        awaiting: None,
                    });
                }
                self.ext_bridge.invalidate_plugin(&id);
            }
            "enable" | "disable" => {
                self.ext_bridge.invalidate_plugin(&id);
            }
            "modelCancel" | "resetParameters" | "cancel" => {}
            "modelSelect" | "modelRemove" | "modelImport" => data["model"] = arg["model"].take(),
            "move" => data["delta"] = arg["delta"].take(),
            "graph" => {
                data["op"] = arg["op"].take();
                data["preset"] = arg["preset"].take();
            }
            "run" if item.is_some_and(|i| declared(i, "tasks", &arg["task"])) => {
                data["task"] = arg["task"].take()
            }
            "set"
                if item.is_some_and(|i| {
                    arg["index"]
                        .as_u64()
                        .is_some_and(|n| n < rows(&i["parameters"]).len() as u64)
                }) =>
            {
                data["index"] = arg["index"].take();
                data["value"] = plan["value"].clone();
            }
            "setMany" if item.is_some_and(|i| valid_patch(i, &arg["values"])) => {
                data["values"] = arg["values"].take()
            }
            _ => {
                self.notify("未声明的插件参数或任务");
                return;
            }
        }
        self.extension_request(method, &data);
        self.finish_removal(engine);
        self.invalidate();
    }
}

pub(super) fn declared(item: &Value, field: &str, id: &Value) -> bool {
    id.is_string() && rows(&item[field]).iter().any(|v| v["id"] == *id)
}
pub(super) fn valid_patch(item: &Value, value: &Value) -> bool {
    value.as_object().is_some_and(|map| {
        !map.is_empty()
            && map.iter().all(|(id, v)| {
                v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n))
                    && rows(&item["parameters"])
                        .iter()
                        .any(|p| p["id"] == id.as_str())
            })
    })
}

impl App {
    pub(super) fn audio_scene(&mut self, method: &'static str, mut payload: Value) {
        if let Err(e) = self.request_scene(method, &mut payload) {
            self.notify(public_error(&e));
        }
    }

    fn request_scene(
        &mut self,
        method: &'static str,
        payload: &mut Value,
    ) -> crate::model::Result<()> {
        let mut plan=self.plugin_decision(&json!({"type":"scene","method":method,"id":payload["id"].as_str(),
            "name":payload["name"].as_str(),"count":payload["nodes"].as_array().map(Vec::len),
            "edges":!payload["edges"].is_null() && !payload["edges"].as_array().is_some_and(Vec::is_empty),
            "playing":self.media.playing()}))?;
        match s(&plan["op"]) {
            "reject" => return Err(s(&plan["error"]).into()),
            "apply" => {
                let event = json!({"type":"applyScene","job":payload["job"],"epoch":payload["epoch"],"current":self.media.controller_epoch});
                if self.plugin_decision(&event)? != true {
                    return Err("播放或场景已变化，请重新选择".into());
                }
                return self.apply_effects(rows(&payload["nodes"]).to_vec(), "apply", Vec::new());
            }
            _ => {}
        }
        let op = serde_json::from_value::<crate::plugin_support::StoreOp>(plan["op"].take())
            .map_err(|_| "无效的场景操作")?;
        if matches!(op, crate::plugin_support::StoreOp::Save) {
            plan["nodes"] = payload["nodes"].take();
        }
        let (tx, host, id) = (self.tx.clone(), self.host.clone(), self.generation);
        let job = self
            .plugin_decision(&json!({"type":"requestScene"}))?
            .as_u64()
            .ok_or("场景请求失败")?;
        let epoch = self.media.controller_epoch;
        self.runtime.spawn(async move {
            let mut result = crate::plugin_support::store(&host, op, plan).await;
            if method == "audioScenes.restore"
                && let Ok(data) = &mut result
            {
                data["epoch"] = json!(epoch);
            }
            let _ = tx.send(Event::Scenes(id, job, epoch, method, result));
        });
        Ok(())
    }

    pub(super) fn receive_scene(
        &mut self,
        engine: &mut UiEngine,
        job: u64,
        method: &str,
        result: crate::model::Result<Value>,
    ) {
        let data = match result {
            Ok(data) => data,
            Err(e) => {
                self.notify(public_error(&e));
                return;
            }
        };
        if method == "audioScenes.restore"
            && data["epoch"].as_u64() != Some(self.media.controller_epoch)
        {
            return;
        }
        let (plan, nodes) = match crate::plugin_support::resolve(
            &self.scene.script.program(),
            method,
            &data,
            self.extensions.items(),
            self.media.playing(),
        ) {
            Ok(value) => value,
            Err(e) => {
                self.notify(e);
                return;
            }
        };
        match s(&plan["op"]) {
            "show" => {
                self.media.scenes = data;
                self.invalidate();
            }
            "ignore" => {}
            "refresh" => {
                self.notify(s(&plan["message"]).to_owned());
                self.audio_scene("audioScenes.list", json!({}));
            }
            "apply" | "confirm" => {
                let payload = json!({"nodes":nodes,"job":job,"epoch":self.media.controller_epoch});
                let action = Action::Run("audioScenes.apply", payload);
                if plan["op"] == "confirm" {
                    self.dispatch(
                        engine,
                        Action::Confirm(s(&plan["prompt"]).into(), Box::new(action)),
                    );
                } else {
                    self.dispatch(engine, action);
                }
            }
            "reject" => self.notify(s(&plan["error"]).to_owned()),
            _ => self.notify("无法处理音效场景"),
        }
    }

    pub(super) fn plugin_effect_action(&mut self, key: &str, v: Value) -> crate::model::Result<()> {
        let active = self.extensions.active_nodes();
        let plan = self.plugin_decision(
            &json!({"type":"effects","count":active.len(),"saved":self.media.bypassed.len(),
            "bypass":if key=="player.pluginBypass"{v.as_bool()}else{None},
            "from":v["from"].as_u64().and_then(|n|u32::try_from(n).ok()),
            "to":v["to"].as_u64().and_then(|n|u32::try_from(n).ok())}),
        )?;
        match s(&plan["op"]) {
            "bypassOn" => self.apply_effects(vec![], "bypassOn", active.to_vec()),
            "bypassOff" => self.apply_effects(self.media.bypassed.clone(), "bypassOff", vec![]),
            "move" => {
                let order = rows(&plan["order"]);
                if order.len() != active.len() {
                    return Err("音效顺序已变化".into());
                }
                let nodes = order
                    .iter()
                    .map(|i| {
                        i.as_u64()
                            .and_then(|v| usize::try_from(v).ok())
                            .and_then(|v| active.get(v))
                            .cloned()
                            .ok_or("音效顺序已变化")
                    })
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                self.apply_effects(nodes.clone(), "move", nodes)
            }
            "reject" => Err(s(&plan["error"]).into()),
            _ => Err("无效的音效操作".into()),
        }
    }

    fn apply_effects(
        &mut self,
        nodes: Vec<Value>,
        intent: &str,
        remember: Vec<Value>,
    ) -> crate::model::Result<()> {
        let targets = crate::plugin_support::select(&nodes, self.extensions.items())?;
        let pending = PendingEffects {
            targets,
            intent: intent.to_owned(),
            nodes: remember,
        };
        if let Some((seq, _)) = self.ext_bridge.effects.take() {
            self.ext_bridge.pending.remove(&seq);
        }
        match self
            .platform
            .extension_command("effects", &json!({"items":pending.targets}))
        {
            ExtensionOutcome::Immediate(reply) => {
                if self.apply_extension_reply("effects", reply) {
                    self.finish_effects(pending);
                }
            }
            ExtensionOutcome::Pending(seq) => {
                self.ext_bridge
                    .pending
                    .insert(seq, ("effects".into(), String::new()));
                self.ext_bridge.effects = Some((seq, pending));
            }
        }
        Ok(())
    }

    fn finish_effects(&mut self, pending: PendingEffects) {
        let actual =
            crate::plugin_support::select(self.extensions.active_nodes(), self.extensions.items());
        let verified = actual
            .as_ref()
            .is_ok_and(|v| verify_applied(v, &pending.targets));
        let plan = match self.plugin_decision(&json!({"type":"applied","intent":pending.intent,
            "verified":verified,"reordered":self.extensions.active_nodes()!=pending.nodes}))
        {
            Ok(plan) => plan,
            Err(e) => {
                self.notify(e);
                return;
            }
        };
        match s(&plan["op"]) {
            "clear" if verified => self.media.bypassed.clear(),
            "remember" if verified => self.media.bypassed = pending.nodes,
            "keep" if verified => {}
            "reject" => self.notify(s(&plan["error"]).to_owned()),
            _ => self.notify("音效场景未能应用"),
        }
        if let Some(message) = plan["message"].as_str().filter(|m| !m.is_empty()) {
            self.notify(message.to_owned());
        }
        self.invalidate();
    }
}

fn verify_applied(actual: &[Value], expected: &[Value]) -> bool {
    actual.len() == expected.len()
        && actual.iter().zip(expected).all(|(a, t)| {
            a["id"] == t["id"]
                && a["revision"] == t["revision"]
                && t["values"].as_object().is_some_and(|fields| {
                    fields.iter().all(|(name, v)| {
                        a["values"][name]
                            .as_f64()
                            .zip(v.as_f64())
                            .is_some_and(|(x, y)| (x - y).abs() <= 0.00001)
                    })
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, UiEngine, App) {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = UiEngine::new();
        let mut app = App::new_for_test(dir.path().into(), true, &mut engine).unwrap();
        app.platform = Box::new(crate::platform::AndroidBridgePlatform::new());
        (dir, engine, app)
    }
    fn state(revision: &str) -> Value {
        json!({"scanned":true,"complete":true,"mbx":true,"items":[
            {"id":"test.fx","revision":revision,"name":"test","enabled":true,
            "effect":{"node":"eq"},"connected":true,"panel":false,"stats":{"ready":true},
            "parameters":[{"id":"x","default":0.0}],"values":[0.125]}]})
    }
    #[test]
    fn incomplete_inventory_and_duplicate_replies_do_not_revoke_the_installed_revision() {
        let (_dir, mut engine, mut app) = fixture();
        app.apply_extension_reply("state", Ok(state("1")));
        assert!(!app.apply_extension_reply(
            "state",
            Ok(json!({"scanned":true,"complete":false,"items":[]}))
        ));
        assert_eq!(app.extensions.items()[0]["revision"], "1");
        assert!(!app.apply_extension_reply("import", Err("文件读取失败".into())));
        assert_eq!(app.extensions.active_nodes().len(), 1);
        app.extension_request("refresh", &json!({}));
        app.extension_request("state", &json!({}));
        app.on_extension_reply(&mut engine, 2, "state".into(), Ok(state("2")));
        app.on_extension_reply(&mut engine, 1, "refresh".into(), Ok(state("1")));
        app.on_extension_reply(&mut engine, 2, "state".into(), Ok(state("1")));
        assert_eq!(app.extensions.items()[0]["revision"], "2");
        assert!(app.ext_bridge.pending.is_empty());
    }
    #[test]
    fn action_uses_vm_and_only_sends_declared_fields_to_android() {
        let (_dir, mut engine, mut app) = fixture();
        app.screen.route = Route::new("plugin", json!({"extension":true,"id":"test.fx"}));
        app.apply_extension_reply("state", Ok(state("1")));
        let mut arg =
            json!({"id":"test.fx","revision":"1","index":0,"value":1.25,"unused":"private"});
        app.extension_action(&mut engine, "extension.set", arg.clone());
        let commands = app.platform.drain_commands();
        assert!(
            matches!(commands.as_slice(),[PlatformCommand::ExtensionCommand{method,payload,..}]
            if method=="set" && payload==&json!({"id":"test.fx","revision":"1","index":0,"value":1}))
        );
        arg["index"] = json!(1);
        app.extension_action(&mut engine, "extension.set", arg);
        assert!(app.platform.drain_commands().is_empty());
    }

    #[test]
    fn only_last_verified_effect_can_commit_bypass() {
        let (_dir, mut engine, mut app) = fixture();
        app.apply_extension_reply("state", Ok(state("1")));
        let nodes = app.extensions.active_nodes().to_vec();
        app.plugin_effect_action("player.pluginBypass", json!(true))
            .unwrap();
        app.plugin_effect_action("player.pluginBypass", json!(true))
            .unwrap();
        let dry = json!({"scanned":true,"complete":true,"items":[]});
        app.on_extension_reply(&mut engine, 1, "effects".into(), Ok(dry.clone()));
        assert!(app.media.bypassed.is_empty());
        assert_eq!(app.extensions.active_nodes(), nodes);
        app.on_extension_reply(&mut engine, 2, "effects".into(), Ok(state("1")));
        assert!(app.media.bypassed.is_empty());
        app.plugin_effect_action("player.pluginBypass", json!(true))
            .unwrap();
        app.on_extension_reply(&mut engine, 3, "effects".into(), Ok(dry));
        assert_eq!(app.media.bypassed, nodes);
        app.apply_extension_reply("state", Ok(state("2")));
        assert!(
            app.plugin_effect_action("player.pluginBypass", json!(false))
                .is_err()
        );
    }

    #[test]
    fn delayed_remove_cannot_pop_a_new_detail_even_with_same_id() {
        let (_dir, mut engine, mut app) = fixture();
        app.screen.route = Route::new("plugin", json!({"extension":true,"id":"test.fx"}));
        app.apply_extension_reply("state", Ok(state("1")));
        let prompt = app.extensions.view["items"]["test.fx"]["remove"].clone();
        app.extension_action(
            &mut engine,
            "extension.remove",
            json!({"id":"test.fx","revision":"1","confirmed":prompt}),
        );
        let mut loading = state("1");
        loading["loading"] = true.into();
        app.on_extension_reply(&mut engine, 1, "remove".into(), Ok(loading));
        assert!(app.ext_bridge.removal.is_some());
        app.generation += 1;
        app.apply_extension_reply(
            "state",
            Ok(json!({"scanned":true,"complete":true,"items":[]})),
        );
        app.finish_removal(&mut engine);
        assert!(app.ext_bridge.removal.is_none());
        assert_eq!(app.screen.route.name, "plugin");
    }

    #[test]
    fn native_only_fields_and_unsafe_numbers_do_not_cross_management_boundary() {
        let item = json!({"id":"test","revision":"9007199254740993",
            "error":"private","nativeService":{"assets":"private"},"task":{"path":"private"},
            "models":[{"name":"safe","url":"private","size_bytes":2000000}],
            "stats":{"frames":u64::MAX},"filter":"private"});
        for method in ["catalog", "graph", "set", "enable"] {
            let data = describe(&item, method);
            assert_eq!(data["revision"], "9007199254740993");
            assert!(!data.to_string().contains("private"));
            assert!(crate::extension_controller::exact_integers(&data));
        }
        assert!(!public_error("token=private").contains("private"));
        assert!(!public_error("load /private/test").contains("private"));
    }
}
