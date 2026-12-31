//! The platform owns plugin discovery and storage. A private LIM view can only
//! change its own parameters or run its own declared tasks. Playback, navigation,
//! authorization and file access stay with the host.
//!
//! Main-page UI (`Plugins` & `Plugin`) is rendered purely in TS Signals; this
//! module owns only plugin state, consent, sandboxed panel sessions, read-only
//! view projections, and host-authoritative intent resolution.

#![forbid(unsafe_code)]

use crate::{
    bindings::{extension_panel_host::ExtensionPanelHostStore, ui_intents::ExtensionActionOp},
    extension_panel::{Frame, Interaction, Panel},
    model::Action,
};
use serde_json::{Value, json};
use std::time::Instant;

pub(crate) fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub(crate) fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(crate) fn target(item: &Value) -> Value {
    json!({"id":item["id"],"revision":item["revision"]})
}

pub(crate) fn find<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    list(&state["items"])
        .iter()
        .find(|i| !id.is_empty() && i["id"] == id)
}

pub(crate) fn same(a: &Value, b: &Value) -> bool {
    a["id"] == b["id"] && a["revision"] == b["revision"] && !s(&a["revision"]).is_empty()
}

pub(crate) fn consent(prompt: &str, key: &'static str, mut arg: Value) -> Action {
    if prompt.is_empty() {
        return Action::None;
    }
    arg["confirmed"] = prompt.into();
    Action::Confirm(prompt.into(), Box::new(Action::Run(key, arg)))
}

pub(crate) fn parameter(item: &Value, index: usize, value: f32) -> Action {
    if !value.is_finite() || index >= list(&item["parameters"]).len() {
        return Action::None;
    }
    let mut arg = target(item);
    arg["index"] = index.into();
    arg["value"] = value.clamp(0., 1.).into();
    Action::Run("extension.set", arg)
}

pub(crate) fn task(item: &Value, id: &str) -> Action {
    if !list(&item["tasks"]).iter().any(|t| t["id"] == id) || item["running"] == true {
        return Action::None;
    }
    let mut arg = target(item);
    arg["task"] = id.into();
    Action::Run("extension.run", arg)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelErrorCode {
    InvalidPanelSize,
    PanelLoadFailed,
    PanelRenderFailed,
}

impl PanelErrorCode {
    fn as_str(self) -> &'static str {
        match self {
            Self::InvalidPanelSize => "invalidPanelSize",
            Self::PanelLoadFailed => "panelLoadFailed",
            Self::PanelRenderFailed => "panelRenderFailed",
        }
    }
}

#[derive(Debug)]
struct PanelError {
    code: PanelErrorCode,
    detail: String,
}

struct Session {
    mount: String,
    key: Value,
    panel: Result<Panel, PanelError>,
    last_input: Option<(Value, f32, f32)>,
    frame: Option<Frame>,
    revision: u64,
}

enum PanelSessionState<'a> {
    Ready {
        frame: &'a Frame,
        mount: &'a str,
        revision: u64,
    },
    Error {
        code: PanelErrorCode,
        detail: &'a str,
    },
    Loading,
}

pub(crate) enum PanelRenderState<'a> {
    Ready {
        frame: &'a Frame,
        mount: &'a str,
        #[allow(dead_code)]
        revision: u64,
    },
    Error(&'a str),
    Loading,
}

#[derive(Default)]
pub(crate) struct Extensions {
    pub(crate) state: Value,
    // Materialize only the ordered, normalized scene for the last complete
    // catalogue. A partial directory cannot authorize removal or replacement.
    scene: Vec<Value>,
    pub(crate) view: Value,
    serial: u64,
    deferred: bool,
    controller: (String, Vec<(String, String)>, Value, Option<String>, Value),
    pub(crate) drawer_id: String,
    pub(crate) next_stats: Option<Instant>,
    session: Option<Session>,
}

impl Extensions {
    pub fn active_audio_count(&self) -> usize {
        self.items()
            .iter()
            .filter(|p| {
                p["connected"] == true
                    && p["enabled"] == true
                    && (p["window"] == true || p["pcm"] == true)
            })
            .count()
    }

    pub fn connected(&self) -> bool {
        self.active_audio_count() != 0
    }

    pub fn controller_view(
        &mut self,
        id: &str,
        actions: Vec<(String, String)>,
        data: Value,
        error: Option<String>,
        task: Value,
    ) -> bool {
        let next = (id.to_owned(), actions, data, error, task);
        if self.controller == next {
            return false;
        }
        self.controller = next;
        true
    }

    pub(crate) fn controller_parts(
        &self,
    ) -> (&str, &[(String, String)], &Value, Option<&str>, &Value) {
        (
            &self.controller.0,
            &self.controller.1,
            &self.controller.2,
            self.controller.3.as_deref(),
            &self.controller.4,
        )
    }

    pub fn device(&self) -> &Value {
        &self.state["device"]
    }

    /// Corrupt revisions are stopped, but retain per-author storage until the
    /// user actually removes the plugin. Keep missing records out of the menu.
    pub fn inventory(&self) -> std::borrow::Cow<'_, [Value]> {
        let mut inventory = std::borrow::Cow::Borrowed(self.items());
        for id in list(&self.state["unavailable"]) {
            inventory.to_mut().push(json!({"id":id,"enabled":false}));
        }
        inventory
    }

    pub fn active_nodes(&self) -> &[Value] {
        &self.scene
    }

    pub fn project_scene(&mut self) {
        self.scene = crate::plugin_support::active(self.items());
    }

    pub fn items(&self) -> &[Value] {
        list(&self.state["items"])
    }

    pub fn update(&mut self, state: Value) -> bool {
        if state == self.state {
            return false;
        }
        if !self.controller.0.is_empty()
            && !find(&state, &self.controller.0).is_some_and(|item| {
                item["enabled"] == true
                    && find(&self.state, &self.controller.0).is_some_and(|old| same(item, old))
            })
        {
            self.controller = Default::default();
        }
        if let Some(old) = &self.session
            && !find(&state, s(&old.key["id"]))
                .is_some_and(|i| i["enabled"] == true && same(i, &old.key))
        {
            self.session = None;
        }
        self.state = state;
        true
    }

    fn consent(&mut self, owner: &crate::bindings::Program, op: &str, key: &Value) -> Value {
        let preview = &self.state["preview"];
        let base = find(&self.state, s(&preview["id"])).map(target);
        let result = owner
            .plugins::<Value>(&json!({"type":op,"target":target(key),
            "preview":target(preview),"base":base}))
            .unwrap_or(Value::Null);
        self.deferred = result == true;
        result
    }

    pub fn observe_preview(&mut self, owner: &crate::bindings::Program) {
        self.consent(owner, "observePreview", &Value::Null);
    }

    pub fn defer(&mut self, owner: &crate::bindings::Program, key: &Value) -> bool {
        self.consent(owner, "consent", key) == true
    }

    pub fn take_deferred(&mut self, owner: &crate::bindings::Program) -> Option<Value> {
        let item = self.consent(owner, "consume", &Value::Null);
        item.is_object().then_some(item)
    }

    pub fn accepts(&self, arg: &Value) -> bool {
        find(&self.state, s(&arg["id"])).is_some_and(|i| same(i, arg))
    }

    pub fn panel_loaded(&self, id: &str) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.key["id"] == id)
    }

    pub fn mounted(&self, arg: &Value) -> bool {
        self.session.as_ref().is_some_and(|session| {
            session.frame.is_some() && same(&session.key, arg) && arg["mount"] == session.mount
        })
    }

    pub fn release(&mut self) {
        self.session = None;
        self.controller = Default::default();
    }

    /// Drops the active sandboxed panel session and clears all cached panel
    /// pictures from `panel_host` (called when leaving the plugin page or
    /// tearing down a panel session).
    pub fn clear_panel_host(&mut self, panel_host: &mut ExtensionPanelHostStore) {
        self.release();
        panel_host.clear_pictures();
    }

    pub fn sync_panel(
        &mut self,
        id: &str,
        load: impl FnOnce(&Value) -> Result<String, String>,
    ) -> bool {
        let Some(item) =
            find(&self.state, id).filter(|item| item["enabled"] == true && item["panel"] != false)
        else {
            return self.session.take().is_some();
        };
        if self
            .session
            .as_ref()
            .is_some_and(|old| same(item, &old.key))
        {
            return false;
        }
        let key = target(item);
        let panel = match load(&key) {
            Err(detail) => Err(PanelError {
                code: PanelErrorCode::PanelLoadFailed,
                detail,
            }),
            Ok(script) => {
                if script.is_empty() || script.len() > 256 * 1024 {
                    Err(PanelError {
                        code: PanelErrorCode::InvalidPanelSize,
                        detail: String::new(),
                    })
                } else {
                    Panel::new(&script).map_err(|e| PanelError {
                        code: PanelErrorCode::PanelLoadFailed,
                        detail: format!("{e:#}"),
                    })
                }
            }
        };
        self.serial = self.serial.wrapping_add(1);
        self.session = Some(Session {
            mount: self.serial.to_string(),
            key,
            panel,
            last_input: None,
            frame: None,
            revision: 0,
        });
        true
    }

    fn render_panel_session_detailed(
        &mut self,
        id: &str,
        w: f32,
        dpr: f32,
        dark: bool,
        playing: bool,
    ) -> PanelSessionState<'_> {
        let Some(item) = find(&self.state, id) else {
            return PanelSessionState::Loading;
        };
        let Some(session) = &mut self.session else {
            return PanelSessionState::Loading;
        };
        if !same(item, &session.key) {
            return PanelSessionState::Loading;
        }
        let width = w.clamp(1.0, 2048.0);
        let model = json!({
            "controller": self.controller.2,
            "dark": dark,
            "playing": playing,
            "values": item["values"],
            "running": item["running"] == true,
            "task": item["task"].as_object().cloned().unwrap_or_default(),
            "stats": item["stats"].as_object().cloned().unwrap_or_default(),
        });
        let input = (model, width, dpr);
        if session.last_input.as_ref() != Some(&input)
            && let Ok(panel) = &mut session.panel
        {
            match panel.render(&input.0, width, dpr) {
                Ok(frame) => {
                    session.revision = session.revision.wrapping_add(1);
                    session.frame = Some(frame);
                    session.last_input = Some(input);
                }
                Err(e) => {
                    session.panel = Err(PanelError {
                        code: PanelErrorCode::PanelRenderFailed,
                        detail: e.to_string(),
                    });
                    session.frame = None;
                }
            }
        }
        if let Some(frame) = &session.frame {
            PanelSessionState::Ready {
                frame,
                mount: &session.mount,
                revision: session.revision,
            }
        } else if let Err(err) = &session.panel {
            PanelSessionState::Error {
                code: err.code,
                detail: &err.detail,
            }
        } else {
            PanelSessionState::Loading
        }
    }

    /// Renders or reuses the isolated sandbox panel `Frame` for `id`.
    pub(crate) fn render_panel_session(
        &mut self,
        id: &str,
        w: f32,
        dpr: f32,
        dark: bool,
        playing: bool,
    ) -> PanelRenderState<'_> {
        match self.render_panel_session_detailed(id, w, dpr, dark, playing) {
            PanelSessionState::Ready {
                frame,
                mount,
                revision,
            } => PanelRenderState::Ready {
                frame,
                mount,
                revision,
            },
            PanelSessionState::Error { code, detail } => PanelRenderState::Error(if detail.is_empty() {
                code.as_str()
            } else {
                detail
            }),
            PanelSessionState::Loading => PanelRenderState::Loading,
        }
    }

    pub fn catalog_facts(&self, attached: bool) -> Value {
        json!({
            "mbx": self.state["mbx"] == true,
            "busy": self.state["loading"] == true,
            "scanning": self.state.is_null() || self.state["loading"] == true || !self.state["items"].is_array(),
            "empty": self.items().is_empty(),
            "failed": !s(&self.state["error"]).is_empty(),
            "preview": self.state["preview"].is_object(),
            "replacing": self.view["preview"]["replace"] == true,
            "deferred": self.deferred,
            "attached": attached,
        })
    }

    pub fn package_facts(&self, id: &str, playing: bool) -> Value {
        let Some(item) = find(&self.state, id) else {
            return json!({
                "present": false,
                "loading": self.state.is_null() || self.state["loading"] == true || !self.state["items"].is_array()
            });
        };
        let stats = &item["stats"];
        let view = &self.view["items"][id];
        let controller = (self.controller.0 == id).then(|| {
            let task = &self.controller.4;
            let job = task.as_object().filter(|t| !t.is_empty()).map(|_| {
                json!({
                    "running": task["running"] == true,
                    "cancelled": task["cancelled"] == true,
                    "message": !s(&task["message"]).is_empty(),
                    "failed": task["failed"] == true,
                    "artifact": task["artifact"].is_object(),
                })
            });
            json!({
                "commands": !self.controller.1.is_empty(),
                "error": self.controller.3.is_some(),
                "job": job,
            })
        });
        json!({
            "present": true,
            "error": !s(&item["error"]).is_empty(),
            "mbx": self.state["mbx"] == true,
            "enabled": item["enabled"] == true,
            "signed": item["signed"] == true,
            "bundled": item["bundled"] == true,
            "remove": !s(&view["remove"]).is_empty(),
            "rollback": !s(&view["rollback"]).is_empty(),
            "model": list(&item["models"]).iter().any(|m| m["id"] == item["selectedModel"]),
            "progress": item["modelProgress"].is_u64(),
            "importing": item["modelImport"] == true,
            "connected": item["connected"] == true,
            "ready": stats["ready"] == true,
            "running": item["running"] == true,
            "phase": !s(&stats["windowState"]).is_empty(),
            "modelState": stats["modelState"].is_string(),
            "video": item["video"] == true,
            "service": item["kind"] == "service",
            "effect": item["effect"].is_object(),
            "script": item["native"] == false,
            "task": item["kind"] == "task",
            "frames": stats["frames"].as_u64().unwrap_or(0) > 0,
            "interpolate": item["frameMode"] == "interpolate",
            "playing": playing,
            "panel": item["panel"] != false,
            "window": item["window"] == true,
            "pcm": item["pcm"] == true,
            "order": item["order"].as_u64().unwrap_or(0),
            "count": self.items().iter().filter(|i| i["pcm"] == true).count(),
            "controller": controller,
        })
    }

    /// Read-only projection for the pure TS `Plugins` catalog page (`PluginsCatalogProjection`).
    pub fn catalog_projection(&self, attached: bool) -> Value {
        let mbx = self.state["mbx"] == true;
        let busy = self.state["loading"] == true;
        let scanning =
            self.state.is_null() || busy || !self.state["items"].is_array();
        let preview = if mbx && self.state["preview"].is_object() {
            let p = &self.state["preview"];
            let plan = &self.view["preview"];
            let bytes = p["sizeBytes"].as_u64().unwrap_or(0);
            let size_label = if bytes < 1024 {
                format!("{bytes} B")
            } else if bytes < 1024 * 1024 {
                format!("{:.1} KiB", bytes as f64 / 1024.)
            } else {
                format!("{:.1} MiB", bytes as f64 / 1_048_576.)
            };
            let replacing = plan["replace"] == true;
            json!({
                "id": s(&p["id"]),
                "name": s(&p["name"]),
                "version": s(&p["version"]),
                "author": s(&p["author"]),
                "signed": p["signed"] == true,
                "signerShort": s(&p["signer"]).chars().take(12).collect::<String>(),
                "sizeLabel": size_label,
                "warning": s(&plan["warning"]),
                "replacing": replacing,
                "deferred": self.deferred,
                "canDefer": !self.deferred && replacing && attached,
            })
        } else {
            Value::Null
        };

        let items: Vec<Value> = self
            .items()
            .iter()
            .map(|item| {
                let id = s(&item["id"]);
                let view = &self.view["items"][id];
                json!({
                    "id": id,
                    "name": s(&item["name"]),
                    "version": s(&item["version"]),
                    "kindLabel": s(&view["kind"]),
                    "originLabel": s(&view["origin"]),
                    "statusLabel": s(&view["status"]),
                    "openable": s(&view["page"]) == "plugin",
                })
            })
            .collect();

        json!({
            "mbx": mbx,
            "busy": busy,
            "scanning": scanning,
            "error": s(&self.state["error"]),
            "attached": attached,
            "preview": preview,
            "items": items,
        })
    }

    /// Read-only projection for the pure TS `Plugin` detail page (`PluginDetailProjection`),
    /// synchronously updating `ExtensionPanelHostStore` when an isolated panel is active.
    pub fn detail_projection(
        &mut self,
        id: &str,
        panel_width: f32,
        dpr: f32,
        dark: bool,
        playing: bool,
        panel_host: &mut ExtensionPanelHostStore,
    ) -> Value {
        let loading = self.state.is_null()
            || self.state["loading"] == true
            || !self.state["items"].is_array();
        let mbx = self.state["mbx"] == true;
        let Some(has_panel) =
            find(&self.state, id).map(|item| item["enabled"] == true && item["panel"] != false)
        else {
            panel_host.clear_pictures();
            return json!({
                "pluginId": id,
                "present": false,
                "loading": loading,
                "mbx": mbx,
                "item": Value::Null,
            });
        };

        panel_host.retain_only(Some(id));
        let panel_json = if has_panel {
            match self.render_panel_session_detailed(id, panel_width, dpr, dark, playing) {
                PanelSessionState::Ready {
                    frame,
                    mount,
                    revision,
                } => {
                    panel_host.set_frame(id, mount, revision, Some(frame.picture.clone()));
                    let hits: Vec<Value> = frame
                        .hits
                        .iter()
                        .enumerate()
                        .filter(|(_, hit)| {
                            let [left, top, width, height] = hit.rect;
                            hit.rect.iter().all(|n| n.is_finite())
                                && width > 0.0
                                && height > 0.0
                                && left >= 0.0
                                && top >= 0.0
                                && left + width <= panel_width + 0.01
                                && top + height <= frame.height + 0.01
                        })
                        .map(|(hit_index, hit)| match &hit.action {
                            Interaction::Slider(param_index) => json!({
                                "hitIndex": hit_index,
                                "rect": hit.rect,
                                "kind": "slider",
                                "paramIndex": param_index,
                            }),
                            _ => json!({
                                "hitIndex": hit_index,
                                "rect": hit.rect,
                                "kind": "click",
                            }),
                        })
                        .collect();
                    json!({
                        "state": "ready",
                        "error": "",
                        "errorCode": Value::Null,
                        "height": frame.height,
                        "mount": mount,
                        "revision": revision,
                        "hits": hits,
                    })
                }
                PanelSessionState::Error { code, detail } => {
                    panel_host.remove_picture(id);
                    json!({
                        "state": "error",
                        "error": detail,
                        "errorCode": code.as_str(),
                        "height": 0.0,
                        "mount": "",
                        "revision": 0,
                        "hits": [],
                    })
                }
                PanelSessionState::Loading => {
                    panel_host.remove_picture(id);
                    json!({
                        "state": "loading",
                        "error": "",
                        "errorCode": Value::Null,
                        "height": 0.0,
                        "mount": "",
                        "revision": 0,
                        "hits": [],
                    })
                }
            }
        } else {
            panel_host.remove_picture(id);
            Value::Null
        };

        let Some(item) = find(&self.state, id) else {
            return json!({
                "pluginId": id,
                "present": false,
                "loading": loading,
                "mbx": mbx,
                "item": Value::Null,
            });
        };

        let view = &self.view["items"][id];
        let stats = &item["stats"];
        let enabled = item["enabled"] == true;
        let connected = item["connected"] == true;
        let ready = stats["ready"] == true;
        let running = item["running"] == true;
        let is_ready = connected && ready;

        let toggle_kind = match s(&view["toggle"]) {
            "modelCancel" => "modelCancel",
            "disable" => "disable",
            "enable" => "enable",
            _ => "none",
        };

        let models_list = list(&item["models"]);
        let models = models_list
            .iter()
            .find(|m| m["id"] == item["selectedModel"])
            .map(|current| {
                let items: Vec<Value> = models_list
                    .iter()
                    .map(|m| {
                        let size_bytes = m["size_bytes"]
                            .as_u64()
                            .or_else(|| {
                                m["size_bytes"]
                                    .as_f64()
                                    .filter(|v| v.is_finite() && *v >= 0.0)
                                    .map(|v| v as u64)
                            })
                            .unwrap_or(0);
                        json!({
                            "id": s(&m["id"]),
                            "name": s(&m["name"]),
                            "sizeBytes": size_bytes,
                            "local": m["local"] == true,
                            "selected": m["id"] == current["id"],
                        })
                    })
                    .collect();
                json!({
                    "selectedId": s(&current["id"]),
                    "selectedName": s(&current["name"]),
                    "selectedFilename": s(&current["filename"]),
                    "progress": item["modelProgress"].as_u64(),
                    "importing": item["modelImport"] == true,
                    "canRemoveModel": !s(&view["modelRemove"]).is_empty(),
                    "items": items,
                })
            });

        let (status_kind, status_detail): (&'static str, &str) = if !is_ready {
            ("custom", s(&view["status"]))
        } else if running {
            ("running", "")
        } else if !s(&stats["windowState"]).is_empty() {
            ("window", s(&stats["windowState"]))
        } else if stats["modelState"].is_string() {
            ("model", s(&stats["modelState"]))
        } else if item["video"] == true {
            ("video", s(&item["videoStatus"]))
        } else if item["kind"] == "service" {
            ("service", "")
        } else if item["effect"].is_object() {
            if playing {
                ("effectPlaying", "")
            } else {
                ("effectWaiting", "")
            }
        } else if item["native"] == false {
            ("controller", "")
        } else if item["kind"] == "task" {
            ("task", "")
        } else if playing && stats["frames"].as_u64().unwrap_or(0) > 0 {
            ("audioPlaying", "")
        } else {
            ("audioWaiting", "")
        };

        let frame_stats = if item["frameMode"] == "interpolate"
            && stats["frames"].as_u64().unwrap_or(0) > 0
        {
            json!({
                "detail": s(&stats["detail"]),
                "effectiveFps": stats["effectiveFps"].as_f64().unwrap_or(0.0),
                "inserted": stats["inserted"].as_u64().unwrap_or(0),
                "late": stats["late"].as_u64().unwrap_or(0),
            })
        } else {
            Value::Null
        };

        let controller = (self.controller.0 == id).then(|| {
            let task = &self.controller.4;
            let job = task.as_object().filter(|t| !t.is_empty()).map(|_| {
                let job_running = task["running"] == true;
                let cancelled = task["cancelled"] == true;
                let failed = task["failed"] == true;
                json!({
                    "message": s(&task["message"]),
                    "progress": task["progress"].as_f64().unwrap_or(0.0),
                    "running": job_running,
                    "cancelled": cancelled,
                    "failed": failed,
                    "hasArtifact": task["artifact"].is_object(),
                })
            });
            let commands: Vec<Value> = self
                .controller
                .1
                .iter()
                .map(|(k, label)| json!({"key": k, "label": label}))
                .collect();
            json!({
                "error": self.controller.3,
                "job": job,
                "commands": commands,
            })
        });

        let params_list = list(&item["parameters"]);
        let presets: Vec<Value> = list(&item["presets"])
            .iter()
            .enumerate()
            .map(|(index, preset)| {
                let selected = preset["values"].as_object().is_some_and(|map| {
                    map.iter().all(|(key, value)| {
                        params_list
                            .iter()
                            .position(|p| p["id"] == *key)
                            .is_some_and(|n| {
                                (item["values"][n].as_f64().unwrap_or(-1.0)
                                    - value.as_f64().unwrap_or(-2.0))
                                .abs()
                                    < 0.00001
                            })
                    })
                });
                json!({
                    "index": index,
                    "label": s(&preset["label"]),
                    "active": selected,
                })
            })
            .collect();

        let parameters: Vec<Value> = params_list
            .iter()
            .enumerate()
            .map(|(index, param)| {
                let f = item["values"][index]
                    .as_f64()
                    .unwrap_or_default()
                    .clamp(0.0, 1.0);
                let lo = param["min"].as_f64().unwrap_or(0.0);
                let hi = param["max"].as_f64().unwrap_or(1.0);
                let step = param["step"].as_f64().unwrap_or(0.0);
                let is_boolean = step == 1.0 && lo == 0.0 && hi == 1.0;
                let display_text = if param["min"].is_number() {
                    let val = crate::plugin_support::physical(param, f);
                    let text = format!("{val:.2}");
                    format!(
                        "{}{}",
                        text.trim_end_matches('0').trim_end_matches('.'),
                        s(&param["unit"])
                    )
                } else {
                    format!("{:.0}%", f * 100.0)
                };
                json!({
                    "index": index,
                    "id": s(&param["id"]),
                    "label": s(&param["label"]),
                    "value": f,
                    "displayText": display_text,
                    "isBoolean": is_boolean,
                    "min": lo,
                    "max": hi,
                    "step": step,
                })
            })
            .collect();

        let tasks: Vec<Value> = list(&item["tasks"])
            .iter()
            .map(|t| json!({"id": s(&t["id"]), "label": s(&t["label"])}))
            .collect();

        let task_result_text = if item["task"].as_object().is_some_and(|v| !v.is_empty()) {
            item["task"]["message"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| item["task"].to_string())
        } else {
            String::new()
        };

        let routing = if item["window"] == true {
            let active = s(&item["graph"]["active"]);
            let presets: Vec<Value> = list(&item["graphPresets"])
                .iter()
                .map(|p| {
                    json!({
                        "id": s(&p["id"]),
                        "label": s(&p["label"]),
                    })
                })
                .collect();
            let saved: Vec<&str> = list(&item["graph"]["saved"])
                .iter()
                .filter_map(Value::as_str)
                .collect();
            json!({
                "ready": is_ready,
                "active": active,
                "presets": presets,
                "saved": saved,
            })
        } else {
            Value::Null
        };

        let pcm_count = self.items().iter().filter(|i| i["pcm"] == true).count();
        let order = if item["pcm"] == true && is_ready && pcm_count > 1 {
            let idx = item["order"].as_u64().unwrap_or(0) as usize;
            json!({
                "index": idx,
                "count": pcm_count,
                "canUp": idx > 0,
                "canDown": idx + 1 < pcm_count,
            })
        } else {
            Value::Null
        };

        json!({
            "pluginId": id,
            "present": true,
            "loading": false,
            "mbx": mbx,
            "item": {
                "id": id,
                "name": s(&item["name"]),
                "author": s(&item["author"]),
                "version": s(&item["version"]),
                "description": s(&item["description"]),
                "enabled": enabled,
                "connected": connected,
                "ready": ready,
                "running": running,
                "error": s(&item["error"]),
                "buttonLabel": s(&view["button"]),
                "toggleKind": toggle_kind,
                "signed": item["signed"] == true,
                "bundled": item["bundled"] == true,
                "signerShort": s(&item["signer"]).chars().take(16).collect::<String>(),
                "canRemove": !s(&view["remove"]).is_empty(),
                "removeLabel": s(&view["label"]),
                "canRollback": !s(&view["rollback"]).is_empty(),
                "models": models,
                "statusKind": status_kind,
                "statusDetail": status_detail,
                "frameStats": frame_stats,
                "controller": controller,
                "hasPanel": item["panel"] != false,
                "panel": panel_json,
                "presets": presets,
                "parameters": parameters,
                "tasks": tasks,
                "taskResultText": task_result_text,
                "routing": routing,
                "order": order,
            }
        })
    }

    /// Resolves a strictly validated TS `ExtensionActionOp` into the authoritative
    /// host `Action` (including consent dialogs, revision checks, and sandbox hits).
    pub fn resolve_intent(&self, op: &ExtensionActionOp) -> Action {
        let preview_confirm = |key: &'static str| {
            let preview = &self.state["preview"];
            if !preview.is_object() {
                return Action::None;
            }
            let plan = &self.view["preview"];
            let prompt = s(&plan["confirm"]);
            let mut arg = target(preview);
            arg["base"] = find(&self.state, s(&preview["id"]))
                .map(|v| v["revision"].clone())
                .unwrap_or_default();
            if prompt.is_empty() {
                Action::Run(key, arg)
            } else {
                consent(prompt, key, arg)
            }
        };

        match op {
            ExtensionActionOp::Import => {
                if self.state["loading"] == true {
                    Action::None
                } else {
                    Action::Run("extension.import", Value::Null)
                }
            }
            ExtensionActionOp::Refresh => Action::Run("extension.refresh", Value::Null),
            ExtensionActionOp::Install => preview_confirm("extension.install"),
            ExtensionActionOp::Defer => preview_confirm("extension.defer"),
            ExtensionActionOp::Discard => {
                let preview = &self.state["preview"];
                if preview.is_object() {
                    Action::Run("extension.discard", target(preview))
                } else {
                    Action::None
                }
            }
            ExtensionActionOp::Enable { id } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let view = &self.view["items"][id];
                let mut arg = target(item);
                arg["model"] = item["selectedModel"].clone();
                consent(s(&view["enable"]), "extension.enable", arg)
            }
            ExtensionActionOp::Disable { id } => find(&self.state, id)
                .map_or(Action::None, |item| Action::Run("extension.disable", target(item))),
            ExtensionActionOp::ModelCancel { id } => find(&self.state, id).map_or(
                Action::None,
                |item| Action::Run("extension.modelCancel", target(item)),
            ),
            ExtensionActionOp::Remove { id } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let view = &self.view["items"][id];
                consent(s(&view["remove"]), "extension.remove", target(item))
            }
            ExtensionActionOp::Rollback { id } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let view = &self.view["items"][id];
                consent(s(&view["rollback"]), "extension.rollback", target(item))
            }
            ExtensionActionOp::Reload { id } => find(&self.state, id)
                .map_or(Action::None, |item| Action::Run("extension.reload", target(item))),
            ExtensionActionOp::Cancel { id } => find(&self.state, id)
                .map_or(Action::None, |item| Action::Run("extension.cancel", target(item))),
            ExtensionActionOp::ModelSelect { id, model } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg["model"] = json!(model);
                Action::Run("extension.modelSelect", arg)
            }
            ExtensionActionOp::ModelRemove { id, model } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let view = &self.view["items"][id];
                let mut arg = target(item);
                arg["model"] = json!(model);
                consent(s(&view["modelRemove"]), "extension.modelRemove", arg)
            }
            ExtensionActionOp::ModelImport { id, model } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg["model"] = json!(model);
                Action::Run("extension.modelImport", arg)
            }
            ExtensionActionOp::Move { id, delta } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg["delta"] = json!(delta);
                Action::Run("extension.move", arg)
            }
            ExtensionActionOp::SetParam {
                id,
                param_id,
                value,
            } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let ready = item["connected"] == true && item["stats"]["ready"] == true;
                if !ready {
                    return Action::None;
                }
                let target_param_id = param_id.trim();
                if target_param_id.is_empty() {
                    return Action::None;
                }
                let params = list(&item["parameters"]);
                let Some(resolved_index) = params.iter().position(|p| s(&p["id"]) == target_param_id)
                else {
                    return Action::None;
                };
                let param = &params[resolved_index];
                let lo = param["min"].as_f64().unwrap_or(0.0);
                let hi = param["max"].as_f64().unwrap_or(1.0);
                let step = param["step"].as_f64().unwrap_or(0.0);
                let clamped = f64::from(*value).clamp(0.0, 1.0);
                let quantized = if hi > lo && step > 0.0 {
                    ((clamped * (hi - lo) / step).round() * step / (hi - lo)).clamp(0.0, 1.0)
                } else {
                    clamped
                };
                parameter(item, resolved_index, quantized as f32)
            }
            ExtensionActionOp::SetPreset { id, preset_label } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let ready = item["connected"] == true && item["stats"]["ready"] == true;
                if !ready {
                    return Action::None;
                }
                let target_label = preset_label.trim();
                if target_label.is_empty() {
                    return Action::None;
                }
                let presets = list(&item["presets"]);
                let Some(preset) = presets.iter().find(|p| s(&p["label"]) == target_label) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg["values"] = preset["values"].clone();
                Action::Run("extension.setMany", arg)
            }
            ExtensionActionOp::RunTask { id, task_id } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let ready = item["connected"] == true && item["stats"]["ready"] == true;
                if !ready {
                    return Action::None;
                }
                task(item, task_id)
            }
            ExtensionActionOp::ControllerAction { id, action_key } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                if self.controller.0 != *id
                    || !self.controller.1.iter().any(|(k, _)| k == action_key)
                {
                    return Action::None;
                }
                let mut arg = target(item);
                arg["action"] = json!(action_key);
                Action::Run("extension.controller", arg)
            }
            ExtensionActionOp::ControllerJob { id, cancel } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg[if *cancel {
                    "cancelTask"
                } else {
                    "saveArtifact"
                }] = true.into();
                Action::Run("extension.controller", arg)
            }
            ExtensionActionOp::GraphPreset { id, preset } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg["op"] = json!("preset");
                arg["preset"] = json!(preset);
                Action::Run("extension.graph", arg)
            }
            ExtensionActionOp::GraphOp {
                id,
                graph_op,
                value,
            } => {
                let Some(item) = find(&self.state, id) else {
                    return Action::None;
                };
                let mut arg = target(item);
                arg["op"] = json!(graph_op.as_str());
                arg["preset"] = json!(value);
                Action::Run("extension.graph", arg)
            }
            ExtensionActionOp::PanelHit {
                id,
                hit_index,
                mount,
                revision,
            } => self.resolve_panel_hit_checked(id, *hit_index, mount.as_str(), *revision),
            ExtensionActionOp::PanelSlider {
                id,
                hit_index,
                value,
                mount,
                param_index,
            } => self.resolve_panel_slider_checked(
                id,
                *hit_index,
                mount.as_deref(),
                *param_index,
                *value,
            ),
        }
    }

    /// Resolves a declarative panel click hit against the active sandboxed
    /// session, rejecting stale clicks whose `(mount, revision)` no longer
    /// matches the currently mounted frame.
    pub(crate) fn resolve_panel_hit_checked(
        &self,
        id: &str,
        hit_index: usize,
        mount: &str,
        revision: u64,
    ) -> Action {
        if mount.is_empty() {
            return Action::None;
        }
        let Some(item) = find(&self.state, id) else {
            return Action::None;
        };
        let ready = item["connected"] == true && item["stats"]["ready"] == true;
        if !ready {
            return Action::None;
        }
        let Some(session) = &self.session else {
            return Action::None;
        };
        if !same(item, &session.key) {
            return Action::None;
        }
        if mount != session.mount || revision != session.revision {
            return Action::None;
        }
        let Some(hit) = session.frame.as_ref().and_then(|f| f.hits.get(hit_index)) else {
            return Action::None;
        };
        let mut action = match &hit.action {
            Interaction::Set(index, value) => parameter(item, *index, *value),
            Interaction::Task(task_id) => task(item, task_id),
            Interaction::Message(data) => {
                let mut arg = target(item);
                arg["message"] = data.clone();
                Action::Run("extension.controller", arg)
            }
            Interaction::Cancel if item["running"] == true => {
                Action::Run("extension.cancel", target(item))
            }
            Interaction::Cancel | Interaction::Slider(_) => Action::None,
        };
        if let Action::Run(_, arg) = &mut action {
            arg["mount"] = session.mount.clone().into();
        }
        action
    }

    /// Resolves a continuous panel slider drag update against the active
    /// sandboxed session. Checks `mount` (and `param_index` when provided) so
    /// switching or remounting rejects stale drags while `revision` bumps from
    /// parameter feedback never interrupt an ongoing drag.
    pub(crate) fn resolve_panel_slider_checked(
        &self,
        id: &str,
        hit_index: usize,
        mount: Option<&str>,
        param_index: Option<usize>,
        value: f32,
    ) -> Action {
        let Some(item) = find(&self.state, id) else {
            return Action::None;
        };
        let ready = item["connected"] == true && item["stats"]["ready"] == true;
        if !ready {
            return Action::None;
        }
        let Some(session) = &self.session else {
            return Action::None;
        };
        if !same(item, &session.key) {
            return Action::None;
        }
        if let Some(expected_mount) = mount
            && expected_mount != session.mount
        {
            return Action::None;
        }
        let Some(frame) = session.frame.as_ref() else {
            return Action::None;
        };
        let resolved_param = match param_index {
            Some(expected_param) => {
                let matches_slider = frame.hits.get(hit_index).is_some_and(|h| {
                    matches!(h.action, Interaction::Slider(p) if p == expected_param)
                }) || frame
                    .hits
                    .iter()
                    .any(|h| matches!(h.action, Interaction::Slider(p) if p == expected_param));
                if matches_slider {
                    expected_param
                } else {
                    return Action::None;
                }
            }
            None => match frame.hits.get(hit_index) {
                Some(hit) => match hit.action {
                    Interaction::Slider(p) => p,
                    _ => return Action::None,
                },
                None => return Action::None,
            },
        };
        let mut action = parameter(item, resolved_param, value);
        if let Action::Run(_, arg) = &mut action {
            arg["mount"] = session.mount.clone().into();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({
            "id": "test.external",
            "revision": "signed-1",
            "enabled": true,
            "connected": true,
            "pcm": true,
            "values": [0.5],
            "parameters": [{"id": "gain"}],
            "tasks": [{"id": "test"}]
        })
    }

    #[test]
    fn only_enabled_audio_paths_count_toward_the_playback_badge() {
        let mut host = Extensions::default();
        let mut item = sample();
        item["pcm"] = false.into();
        item["controller"] = true.into();
        host.update(json!({"items": [item], "unavailable": ["example.broken"]}));
        assert_eq!(host.active_audio_count(), 0);
        assert_eq!(host.items().len(), 1);
        let inventory = host.inventory();
        assert_eq!(inventory.len(), 2);
        assert_eq!(inventory[1], json!({"id": "example.broken", "enabled": false}));
        item["window"] = true.into();
        host.update(json!({"items": [item, sample()]}));
        assert_eq!(host.active_audio_count(), 2);
        item["connected"] = false.into();
        host.update(json!({"items": [item]}));
        assert!(!host.connected());
    }

    #[test]
    fn update_consent_is_one_shot_and_cannot_follow_a_changed_preview() {
        let owner = crate::script::Script::new().unwrap().program();
        let mut host = Extensions::default();
        let new = json!({"id": "test.external", "revision": "signed-2"});
        host.update(json!({"items": [sample()], "preview": new}));
        assert!(!host.defer(&owner, &target(&sample())));
        assert!(host.defer(&owner, &new));
        assert_eq!(host.take_deferred(&owner), Some(new.clone()));
        assert!(host.take_deferred(&owner).is_none());
        assert!(host.defer(&owner, &new));
        host.update(
            json!({"items": [sample()], "preview": {"id": "test.external", "revision": "signed-3"}}),
        );
        assert!(host.take_deferred(&owner).is_none());
        host.update(json!({"items": [sample()], "preview": new}));
        assert!(host.defer(&owner, &new));
        let mut changed = sample();
        changed["revision"] = json!("other");
        host.update(json!({"items": [changed], "preview": new}));
        assert!(host.take_deferred(&owner).is_none());
        host.update(json!({"items": [], "preview": new}));
        assert!(!host.defer(&owner, &new));
    }

    #[test]
    fn consent_and_panel_cache_are_bound_to_the_exact_install() {
        let mut host = Extensions::default();
        let item = sample();
        let key = target(&item);
        assert!(!host.accepts(&key));
        host.update(json!({"items": [item]}));
        assert!(host.accepts(&key) && host.connected());
        assert!(host.sync_panel("test.external", |_| Err("invalid".into())));
        assert!(!host.sync_panel("test.external", |_| panic!("failed panel mounted twice")));
        let mut replacement = item.clone();
        replacement["revision"] = "signed-2".into();
        host.update(json!({"items": [replacement]}));
        assert!(host.session.is_none() && !host.accepts(&key));
        replacement["enabled"] = false.into();
        host.update(json!({"items": [replacement]}));
        assert!(!host.sync_panel("test.external", |_| panic!("loaded without consent")));
        assert!(!host.connected());
    }

    #[test]
    fn panel_mount_changes_even_for_same_revision() {
        let mut host = Extensions::default();
        host.update(json!({"items": [sample()]}));
        let mut old = target(&sample());
        let mount = |host: &mut Extensions| {
            assert!(host.sync_panel("test.external", |_| Ok(
                "__mbxMountPanel(()=>({height:32,hits:[]}))".into()
            )));
            let session = host.session.as_mut().unwrap();
            session.frame = Some(
                session
                    .panel
                    .as_mut()
                    .unwrap()
                    .render(&json!({"values": [0.5]}), 320., 1.)
                    .unwrap(),
            );
            session.mount.clone()
        };
        old["mount"] = mount(&mut host).into();
        assert!(host.mounted(&old));
        host.release();
        assert!(!host.mounted(&old));
        let serial = mount(&mut host);
        assert!(!host.mounted(&old));
        old["mount"] = serial.into();
        assert!(host.mounted(&old));
    }

    #[test]
    fn interactions_are_limited_to_declared_parameters_and_tasks() {
        let mut item = sample();
        assert_eq!(parameter(&item, 1, 0.1), Action::None);
        assert_eq!(parameter(&item, 0, f32::NAN), Action::None);
        assert!(matches!(
            parameter(&item, 0, 1.5),
            Action::Run("extension.set", a)
                if a["value"] == 1.0 && a["revision"] == "signed-1" && a["id"] == "test.external"
        ));
        assert_eq!(task(&item, "settings.update"), Action::None);
        assert!(matches!(task(&item, "test"), Action::Run("extension.run", _)));
        item["running"] = true.into();
        assert_eq!(task(&item, "test"), Action::None);
    }

    #[test]
    fn detail_projection_guards_not_ready_and_resolves_panel_and_param_intents() {
        let mut ext = Extensions::default();
        let mut panel_host = ExtensionPanelHostStore::new();
        let loading = ext.detail_projection("test.external", 640., 1., false, false, &mut panel_host);
        assert_eq!(loading["present"], false);
        assert_eq!(loading["loading"], true);

        let not_ready = json!({
            "items": [{
                "id": "test.external",
                "revision": "signed-1",
                "name": "Test Effect",
                "author": "A",
                "version": "1.0",
                "enabled": true,
                "connected": true,
                "panel": false,
                "stats": {"ready": false},
                "values": [1.0, 0.5],
                "parameters": [
                    {"id": "bypass", "label": "Bypass", "min": 0, "max": 1, "step": 1},
                    {"id": "gain", "label": "Gain", "min": 0, "max": 10, "step": 0.5}
                ]
            }]
        });
        ext.update(not_ready);
        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::SetParam {
                id: "test.external".into(),
                param_id: "bypass".into(),
                value: 0.0,
            }),
            Action::None,
            "!ready must disable parameter updates"
        );

        let ready = json!({
            "items": [{
                "id": "test.external",
                "revision": "signed-1",
                "name": "Test Effect",
                "author": "A",
                "version": "1.0",
                "enabled": true,
                "connected": true,
                "panel": false,
                "frameMode": "interpolate",
                "window": true,
                "graph": { "active": "SceneA", "saved": ["SceneA", "SceneB"] },
                "graphPresets": [{ "id": "vocal", "label": "Vocal" }],
                "selectedModel": "m1",
                "models": [{ "id": "m1", "name": "Model 1", "filename": "m1.bin", "size_bytes": 12_500_000, "local": true }],
                "stats": {"ready": true, "frames": 10, "detail": "GPU", "effectiveFps": 60.0, "inserted": 5, "late": 1},
                "values": [1.0, 0.5],
                "parameters": [
                    {"id": "bypass", "label": "Bypass", "min": 0, "max": 1, "step": 1},
                    {"id": "gain", "label": "Gain", "min": 0, "max": 10, "step": 0.5}
                ]
            }]
        });
        ext.update(ready);
        ext.controller_view(
            "test.external",
            vec![("run".into(), "Run".into())],
            json!({}),
            None,
            json!({ "message": "Working", "progress": 0.5, "running": true, "cancelled": false, "failed": false, "artifact": { "name": "out.wav" } }),
        );
        let detail = ext.detail_projection("test.external", 640., 1., false, true, &mut panel_host);
        assert_eq!(detail["present"], true);
        assert_eq!(detail["item"]["statusKind"], "audioPlaying");
        assert_eq!(detail["item"]["statusDetail"], "");
        assert_eq!(detail["item"]["models"]["items"][0]["sizeBytes"], 12_500_000);
        assert_eq!(detail["item"]["frameStats"], json!({
            "detail": "GPU",
            "effectiveFps": 60.0,
            "inserted": 5,
            "late": 1
        }));
        assert_eq!(detail["item"]["controller"]["job"], json!({
            "message": "Working",
            "progress": 0.5,
            "running": true,
            "cancelled": false,
            "failed": false,
            "hasArtifact": true
        }));
        assert_eq!(detail["item"]["routing"], json!({
            "ready": true,
            "active": "SceneA",
            "presets": [{ "id": "vocal", "label": "Vocal" }],
            "saved": ["SceneA", "SceneB"]
        }));
        assert_eq!(detail["item"]["parameters"][0]["isBoolean"], true);
        assert_eq!(detail["item"]["parameters"][1]["isBoolean"], false);
        assert!(matches!(
            ext.resolve_intent(&ExtensionActionOp::SetParam {
                id: "test.external".into(),
                param_id: "bypass".into(),
                value: 0.0,
            }),
            Action::Run("extension.set", v) if v["index"] == 0 && v["value"] == 0.0
        ));
        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::GraphOp {
                id: "test.external".into(),
                graph_op: crate::bindings::ui_intents::ExtensionGraphOpKind::Restore,
                value: "SceneB".into(),
            }),
            Action::Run(
                "extension.graph",
                json!({ "id": "test.external", "revision": "signed-1", "op": "restore", "preset": "SceneB" })
            )
        );
    }

    const INTERACTIVE_PANEL_SCRIPT: &str = r#"
      const { engine: e, taffy: t } = __lim_core;
      const px = t.Dimension.length, inset = t.LengthPercentageAuto.length;
      const place = (x, y, w, h) => ({
        position: t.Position.Absolute,
        inset: { left: inset(x), top: inset(y) },
        size: { width: px(w), height: px(h) },
      });
      let sliderNode, btnNode;
      __mbxMountPanel((vp, root, s, w) => {
        if (!sliderNode) {
          sliderNode = e.createNode(vp);
          btnNode = e.createNode(vp);
          e.insertBefore(root, sliderNode, null);
          e.insertBefore(root, btnNode, null);
        }
        e.setStyle(sliderNode, place(10, 4, Math.max(40, w - 20), 20));
        e.setStyle(btnNode, place(10, 30, 120, 24));
        const shifted = s.values[0] >= 0.7;
        return {
          height: 60,
          hits: shifted
            ? [
                { node: btnNode, action: { kind: 'task', id: 'runB' } },
                { node: sliderNode, action: { kind: 'slider', index: 0 } },
              ]
            : [
                { node: sliderNode, action: { kind: 'slider', index: 0 } },
                { node: btnNode, action: { kind: 'task', id: 'runA' } },
              ],
        };
      });
    "#;

    fn ready_panel_item(id: &str, v0: f64) -> Value {
        json!({
            "id": id,
            "revision": "signed-1",
            "name": id,
            "author": "A",
            "version": "1.0",
            "enabled": true,
            "connected": true,
            "panel": true,
            "stats": { "ready": true },
            "values": [v0, 0.25],
            "parameters": [
                { "id": "gain", "label": "Gain" },
                { "id": "mix", "label": "Mix" }
            ],
            "tasks": [
                { "id": "runA", "label": "Run A" },
                { "id": "runB", "label": "Run B" }
            ]
        })
    }

    #[test]
    fn detail_projection_publishes_mount_and_evicts_stale_panel_pictures() {
        let mut ext = Extensions::default();
        let mut panel_host = ExtensionPanelHostStore::new();
        ext.update(json!({
            "items": [ready_panel_item("plugin.a", 0.4), ready_panel_item("plugin.b", 0.4)]
        }));

        assert!(ext.sync_panel("plugin.a", |_| Ok(INTERACTIVE_PANEL_SCRIPT.into())));
        let detail_a = ext.detail_projection("plugin.a", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(detail_a["item"]["panel"]["state"], "ready");
        assert_eq!(detail_a["item"]["panel"]["mount"], "1");
        assert_eq!(detail_a["item"]["panel"]["revision"], 1);
        assert_eq!(panel_host.cached_picture_count(), 1);

        // Switching to plugin.b starts a new mount ("2") at revision 1 and evicts plugin.a's picture.
        assert!(ext.sync_panel("plugin.b", |_| Ok(INTERACTIVE_PANEL_SCRIPT.into())));
        let detail_b = ext.detail_projection("plugin.b", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(detail_b["item"]["panel"]["state"], "ready");
        assert_eq!(detail_b["item"]["panel"]["mount"], "2");
        assert_eq!(detail_b["item"]["panel"]["revision"], 1);
        assert_eq!(panel_host.cached_picture_count(), 1);

        // Missing plugin clears panel_host cache completely.
        let missing = ext.detail_projection("plugin.missing", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(missing["present"], false);
        assert_eq!(panel_host.cached_picture_count(), 0);

        // Reloading and then clearing via clear_panel_host drops both session and cached pictures.
        let _ = ext.detail_projection("plugin.b", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(panel_host.cached_picture_count(), 1);
        ext.clear_panel_host(&mut panel_host);
        assert!(ext.session.is_none());
        assert_eq!(panel_host.cached_picture_count(), 0);
    }

    #[test]
    fn stale_panel_hits_are_rejected_while_continuous_sliders_survive_revision_bumps() {
        let mut ext = Extensions::default();
        let mut panel_host = ExtensionPanelHostStore::new();
        ext.update(json!({ "items": [ready_panel_item("plugin.a", 0.4)] }));
        assert!(ext.sync_panel("plugin.a", |_| Ok(INTERACTIVE_PANEL_SCRIPT.into())));

        let d1 = ext.detail_projection("plugin.a", 320.0, 1.0, false, false, &mut panel_host);
        let mount1 = d1["item"]["panel"]["mount"].as_str().unwrap().to_owned();
        let rev1 = d1["item"]["panel"]["revision"].as_u64().unwrap();
        assert_eq!(mount1, "1");
        assert_eq!(rev1, 1);

        // Valid (mount1, rev1) hit triggers runA.
        assert!(matches!(
            ext.resolve_panel_hit_checked("plugin.a", 1, &mount1, rev1),
            Action::Run("extension.run", arg) if arg["task"] == "runA" && arg["mount"] == "1"
        ));
        // Empty mount, wrong mount, or wrong revision is strictly rejected.
        assert_eq!(
            ext.resolve_panel_hit_checked("plugin.a", 1, "", rev1),
            Action::None
        );
        assert_eq!(
            ext.resolve_panel_hit_checked("plugin.a", 1, "999", rev1),
            Action::None
        );
        assert_eq!(
            ext.resolve_panel_hit_checked("plugin.a", 1, &mount1, rev1 + 1),
            Action::None
        );

        // Parameter change re-renders panel under the SAME mount ("1"), bumping revision 1 -> 2
        // and shifting hit indices ([Task("runB"), Slider(0)]).
        ext.update(json!({ "items": [ready_panel_item("plugin.a", 0.8)] }));
        let d2 = ext.detail_projection("plugin.a", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(d2["item"]["panel"]["mount"], "1");
        assert_eq!(d2["item"]["panel"]["revision"], 2);

        // Stale panelHit carrying rev1 is strictly rejected even though hit_index 0 is now clickable.
        assert_eq!(
            ext.resolve_panel_hit_checked("plugin.a", 0, &mount1, rev1),
            Action::None
        );
        assert_eq!(
            ext.resolve_panel_hit_checked("plugin.a", 1, &mount1, rev1),
            Action::None
        );
        // Fresh (mount1, rev2) click on hit_index 0 triggers runB.
        assert!(matches!(
            ext.resolve_panel_hit_checked("plugin.a", 0, &mount1, 2),
            Action::Run("extension.run", arg) if arg["task"] == "runB" && arg["mount"] == "1"
        ));

        // Continuous slider drag started on rev1 (hit_index=0, param_index=Some(0)) keeps working
        // smoothly across rev1 -> rev2 even after hit_index shifted to 1!
        assert!(matches!(
            ext.resolve_panel_slider_checked("plugin.a", 0, Some(&mount1), Some(0), 0.75),
            Action::Run("extension.set", arg)
                if arg["index"] == 0 && arg["value"] == 0.75 && arg["mount"] == "1"
        ));
        assert!(matches!(
            ext.resolve_panel_slider_checked("plugin.a", 1, Some(&mount1), Some(0), 0.9),
            Action::Run("extension.set", arg)
                if arg["index"] == 0 && arg["mount"] == "1"
        ));
        // Undeclared slider param_index is rejected.
        assert_eq!(
            ext.resolve_panel_slider_checked("plugin.a", 1, Some(&mount1), Some(1), 0.5),
            Action::None
        );

        // After remounting (mount changes "1" -> "2"), old drag carrying mount="1" is rejected.
        ext.clear_panel_host(&mut panel_host);
        assert!(ext.sync_panel("plugin.a", |_| Ok(INTERACTIVE_PANEL_SCRIPT.into())));
        let d3 = ext.detail_projection("plugin.a", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(d3["item"]["panel"]["mount"], "2");
        assert_eq!(
            ext.resolve_panel_slider_checked("plugin.a", 1, Some(&mount1), Some(0), 0.3),
            Action::None
        );
        assert!(matches!(
            ext.resolve_panel_slider_checked("plugin.a", 1, Some("2"), Some(0), 0.3),
            Action::Run("extension.set", arg) if arg["index"] == 0 && arg["mount"] == "2"
        ));

        // Verify resolve_intent end-to-end forwarding of (mount, revision) & (mount, param_index).
        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::PanelHit {
                id: "plugin.a".into(),
                hit_index: 0,
                mount: String::new(),
                revision: 1,
            }),
            Action::None
        );
        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::PanelHit {
                id: "plugin.a".into(),
                hit_index: 0,
                mount: mount1.clone(),
                revision: 1,
            }),
            Action::None
        );
        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::PanelHit {
                id: "plugin.a".into(),
                hit_index: 0,
                mount: "2".into(),
                revision: 99,
            }),
            Action::None
        );
        assert!(matches!(
            ext.resolve_intent(&ExtensionActionOp::PanelHit {
                id: "plugin.a".into(),
                hit_index: 0,
                mount: "2".into(),
                revision: 1,
            }),
            Action::Run("extension.run", arg) if arg["task"] == "runB" && arg["mount"] == "2"
        ));
        assert!(matches!(
            ext.resolve_intent(&ExtensionActionOp::PanelSlider {
                id: "plugin.a".into(),
                hit_index: 0,
                value: 0.65,
                mount: Some("2".into()),
                param_index: Some(0),
            }),
            Action::Run("extension.set", arg) if arg["index"] == 0 && arg["mount"] == "2"
        ));
    }

    #[test]
    fn set_param_and_set_preset_resolve_by_stable_identity_after_reorder_and_reject_missing() {
        let mut ext = Extensions::default();
        ext.update(json!({
            "items": [{
                "id": "demo.eq",
                "revision": "signed-2",
                "name": "Ten Band EQ",
                "enabled": true,
                "connected": true,
                "panel": false,
                "stats": { "ready": true },
                "values": [0.5, 1.0],
                "parameters": [
                    { "id": "gain", "label": "Master Gain", "min": -12, "max": 12, "step": 3 },
                    { "id": "bypass", "label": "Bypass", "min": 0, "max": 1, "step": 1 }
                ],
                "presets": [
                    { "label": "Vocal Boost", "values": { "gain": 0.75, "bypass": 1.0 } },
                    { "label": "Default", "values": { "gain": 0.5, "bypass": 1.0 } }
                ]
            }]
        }));

        assert!(matches!(
            ext.resolve_intent(&ExtensionActionOp::SetParam {
                id: "demo.eq".into(),
                param_id: "gain".into(),
                value: 0.2,
            }),
            Action::Run("extension.set", arg)
                if arg["index"] == 0 && (arg["value"].as_f64().unwrap() - 0.25).abs() < 1e-6
        ));

        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::SetParam {
                id: "demo.eq".into(),
                param_id: "removed_param".into(),
                value: 0.5,
            }),
            Action::None
        );

        assert!(matches!(
            ext.resolve_intent(&ExtensionActionOp::SetPreset {
                id: "demo.eq".into(),
                preset_label: "Vocal Boost".into(),
            }),
            Action::Run("extension.setMany", arg)
                if arg["values"] == json!({ "gain": 0.75, "bypass": 1.0 })
        ));

        assert_eq!(
            ext.resolve_intent(&ExtensionActionOp::SetPreset {
                id: "demo.eq".into(),
                preset_label: "Missing Preset".into(),
            }),
            Action::None
        );
    }

    #[test]
    fn panel_error_codes_report_invalid_size_and_load_failure_without_hardcoded_copy() {
        let mut ext = Extensions::default();
        let mut panel_host = ExtensionPanelHostStore::new();
        ext.update(json!({ "items": [ready_panel_item("plugin.err", 0.4)] }));

        assert!(ext.sync_panel("plugin.err", |_| Ok(String::new())));
        let empty_err =
            ext.detail_projection("plugin.err", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(empty_err["item"]["panel"]["state"], "error");
        assert_eq!(empty_err["item"]["panel"]["errorCode"], "invalidPanelSize");
        assert_eq!(empty_err["item"]["panel"]["error"], "");

        ext.release();
        assert!(ext.sync_panel("plugin.err", |_| Err("io failure".into())));
        let load_err =
            ext.detail_projection("plugin.err", 320.0, 1.0, false, false, &mut panel_host);
        assert_eq!(load_err["item"]["panel"]["state"], "error");
        assert_eq!(load_err["item"]["panel"]["errorCode"], "panelLoadFailed");
        assert_eq!(load_err["item"]["panel"]["error"], "io failure");
    }
}
