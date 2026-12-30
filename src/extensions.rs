//! The platform owns plugin discovery and storage. A private LIM view can only
//! change its own parameters or run its own declared tasks. Playback, navigation,
//! authorization and file access stay with the host.
use crate::{
    extension_panel::{Frame, Interaction, Panel},
    model::{Action, Button, Route},
    ui::Ui,
};
use serde_json::{Value, json};
use std::time::Instant;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn target(item: &Value) -> Value {
    json!({"id":item["id"],"revision":item["revision"]})
}
fn find<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    list(&state["items"])
        .iter()
        .find(|i| !id.is_empty() && i["id"] == id)
}
fn same(a: &Value, b: &Value) -> bool {
    a["id"] == b["id"] && a["revision"] == b["revision"] && !s(&a["revision"]).is_empty()
}
fn consent(prompt: &str, key: &'static str, mut arg: Value) -> Action {
    if prompt.is_empty() {
        return Action::None;
    }
    arg["confirmed"] = prompt.into();
    Action::Confirm(prompt.into(), Box::new(Action::Run(key, arg)))
}

fn parameter(item: &Value, index: usize, value: f32) -> Action {
    if !value.is_finite() || index >= list(&item["parameters"]).len() {
        return Action::None;
    }
    let mut arg = target(item);
    arg["index"] = index.into();
    arg["value"] = value.clamp(0., 1.).into();
    Action::Run("extension.set", arg)
}
fn task(item: &Value, id: &str) -> Action {
    if !list(&item["tasks"]).iter().any(|t| t["id"] == id) || item["running"] == true {
        return Action::None;
    }
    let mut arg = target(item);
    arg["task"] = id.into();
    Action::Run("extension.run", arg)
}

struct Session {
    mount: String,
    key: Value,
    panel: Result<Panel, String>,
    last_input: Option<(Value, f32, f32)>,
    frame: Option<Frame>,
}
#[derive(serde::Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum CatalogPart {
    Preview {
        label: String,
        cancel: String,
        deferred: Option<String>,
        defer: Option<String>,
    },
    Import {
        label: String,
        hint: String,
        disabled: bool,
    },
    Heading {
        label: String,
    },
    Failure,
    Skeleton,
    Empty {
        label: String,
    },
    Installed,
}
impl CatalogPart {
    pub fn slot(&self) -> &'static str {
        match self {
            Self::Preview { .. } => "packages.preview",
            Self::Import { .. } => "packages.import",
            Self::Heading { .. } => "packages.heading",
            Self::Failure => "packages.failure",
            Self::Skeleton => "packages.skeleton",
            Self::Empty { .. } => "packages.empty",
            Self::Installed => "packages.installed",
        }
    }
}

#[derive(serde::Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) enum StatusSource {
    Status,
    Window,
    Model,
    Video,
    Text,
}
#[derive(serde::Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum PackagePart {
    Loading,
    Missing {
        label: String,
    },
    Heading,
    Error,
    Signature {
        label: String,
        stamp: bool,
    },
    Versions {
        remove: bool,
        rollback: Option<String>,
    },
    Progress {
        label: String,
    },
    LockedModel {
        label: String,
    },
    Models {
        heading: String,
        downloaded: String,
        download: String,
        active: String,
        choose: String,
        remove: String,
        import: String,
    },
    Disabled {
        label: String,
    },
    Status {
        source: StatusSource,
        label: String,
    },
    FrameInfo,
    Retry {
        label: String,
    },
    Job {
        fallback: String,
        progress: bool,
        cancel: bool,
        button: Option<String>,
    },
    Commands,
    Controls {
        ready: bool,
    },
    Panel {
        ready: bool,
        reload: String,
    },
    Routing {
        ready: bool,
    },
    Order {
        label: String,
        up: Option<String>,
        down: Option<String>,
    },
    Cancel {
        label: String,
    },
    Space,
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
        let panel = load(&key).and_then(|script| {
            if script.is_empty() || script.len() > 256 * 1024 {
                return Err("面板文件大小不正确".into());
            }
            Panel::new(&script).map_err(|e| format!("面板加载失败 · {e:#}"))
        });
        self.serial = self.serial.wrapping_add(1);
        self.session = Some(Session {
            mount: self.serial.to_string(),
            key,
            panel,
            last_input: None,
            frame: None,
        });
        true
    }
    pub fn catalog_facts(&self, attached: bool) -> Value {
        json!({"mbx":self.state["mbx"]==true,"busy":self.state["loading"]==true,
               "scanning":self.state.is_null()||self.state["loading"]==true||!self.state["items"].is_array(),
               "empty":self.items().is_empty(),"failed":!s(&self.state["error"]).is_empty(),
               "preview":self.state["preview"].is_object(),"replacing":self.view["preview"]["replace"]==true,
               "deferred":self.deferred,"attached":attached})
    }
    pub fn package_widget(
        &self,
        ui: &mut Ui<'_>,
        view: &CatalogPart,
        x: f32,
        y: f32,
        w: f32,
        drawer: bool,
    ) -> f32 {
        let mut cy = y;
        match view {
            CatalogPart::Preview {
                label,
                cancel,
                deferred,
                defer,
            } => {
                let preview = &self.state["preview"];
                let plan = &self.view["preview"];
                let bytes = preview["sizeBytes"].as_u64().unwrap_or(0);
                let size = if bytes < 1024 {
                    format!("{bytes} B")
                } else if bytes < 1024 * 1024 {
                    format!("{:.1} KiB", bytes as f64 / 1024.)
                } else {
                    format!("{:.1} MiB", bytes as f64 / 1048576.)
                };
                let text = format!(
                    "{}  ·  {}  ·  {size}",
                    s(&preview["name"]),
                    s(&preview["version"])
                );
                cy += ui.text(&text, x + 3., cy, w - 6., 16., true, ui.p.ink, 2) + 8.;
                let author = s(&preview["author"]);
                let signer = s(&preview["signer"]);
                let badge = if preview["signed"] == true {
                    format!("签名 {}…", signer.chars().take(12).collect::<String>())
                } else {
                    "未签名".to_owned()
                };
                cy += ui.text(
                    &format!("{author}  ·  {badge}  ·  {}", s(&preview["id"])),
                    x + 3.,
                    cy,
                    w - 6.,
                    12.,
                    false,
                    ui.p.secondary,
                    3,
                ) + 10.;
                cy += ui.text(
                    s(&plan["warning"]),
                    x + 3.,
                    cy,
                    w - 6.,
                    13.,
                    false,
                    ui.p.muted,
                    4,
                ) + 10.;
                let confirm = |key| {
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
                let next = confirm("extension.install");
                pill(ui, x, cy, 110., label, next, true);
                pill(
                    ui,
                    x + 120.,
                    cy,
                    88.,
                    cancel,
                    Action::Run("extension.discard", target(preview)),
                    false,
                );
                cy += 55.;
                if let Some(text) = deferred {
                    cy += ui.text(text, x + 3., cy, w - 6., 13., false, ui.p.muted, 3) + 12.;
                } else if let Some(link) = defer {
                    pill(ui, x, cy, w, link, confirm("extension.defer"), false);
                    cy += 52.;
                }
            }
            CatalogPart::Import {
                label,
                hint,
                disabled,
            } => {
                pill(
                    ui,
                    x,
                    cy,
                    112.,
                    label,
                    if *disabled {
                        Action::None
                    } else {
                        Action::Run("extension.import", Value::Null)
                    },
                    true,
                );
                cy += 51.;
                cy += ui.text(hint, x + 3., cy, w - 6., 12., false, ui.p.muted, 3) + 12.;
            }
            CatalogPart::Heading { label } => {
                let [header_label, header_refresh] = crate::components::row(
                    skia_safe::Rect::from_xywh(x, cy, w, 44.),
                    [None, Some(44.)],
                );
                ui.text(
                    label,
                    header_label.left + 3.,
                    cy + 12.,
                    (header_label.width() - 6.).max(1.),
                    13.,
                    true,
                    ui.p.muted,
                    1,
                );
                crate::components::icon_button(
                    ui,
                    header_refresh,
                    "refresh",
                    18.,
                    ui.p.muted,
                    Action::Run("extension.refresh", Value::Null),
                );
                cy += 44.;
            }
            CatalogPart::Failure => {
                cy += ui.text(
                    s(&self.state["error"]),
                    x + 4.,
                    cy,
                    w - 8.,
                    13.,
                    false,
                    ui.p.danger,
                    3,
                ) + 12.;
            }
            CatalogPart::Skeleton => {
                for _ in 0..2 {
                    tile_skeleton(ui, x, cy, w);
                    cy += 76.;
                }
            }
            CatalogPart::Empty { label } => {
                ui.rect(x, cy, w, 68., 20., ui.p.surface);
                ui.border(x, cy, w, 68., 20., ui.p.line);
                ui.text(label, x + 16., cy + 16., w - 32., 13., false, ui.p.muted, 2);
                cy += 76.;
            }
            CatalogPart::Installed => {
                for item in self.items() {
                    let view = &self.view["items"][s(&item["id"])];
                    let note = format!(
                        "{}  ·  {}  ·  {}",
                        s(&view["kind"]),
                        s(&view["origin"]),
                        s(&item["version"])
                    );
                    let open = match (drawer, s(&view["drawer"]), s(&view["page"])) {
                        (true, "extension", _) => Action::Run("extension.open", target(item)),
                        (false, _, "plugin") => Action::Go(Route::new(
                            "plugin",
                            json!({"id":item["id"],"extension":true}),
                        )),
                        _ => Action::None,
                    };
                    tile(
                        ui,
                        x,
                        cy,
                        w,
                        s(&item["name"]),
                        &note,
                        s(&view["status"]),
                        open,
                    );
                    cy += 76.;
                }
            }
        }
        cy - y
    }

    pub fn package_facts(&self, id: &str, playing: bool) -> Value {
        let Some(item) = find(&self.state, id) else {
            return json!({"present":false,"loading":self.state.is_null()||self.state["loading"]==true||!self.state["items"].is_array()});
        };
        let stats = &item["stats"];
        let view = &self.view["items"][id];
        let controller=(self.controller.0==id).then(||{
            let task=&self.controller.4;
            let job=task.as_object().filter(|t|!t.is_empty()).map(|_|json!({
                "running":task["running"]==true,"cancelled":task["cancelled"]==true,
                "message":!s(&task["message"]).is_empty(),"failed":task["failed"]==true,"artifact":task["artifact"].is_object()
            }));
            json!({"commands":!self.controller.1.is_empty(),"error":self.controller.3.is_some(),"job":job})
        });
        json!({
            "present":true,"error":!s(&item["error"]).is_empty(),"mbx":self.state["mbx"]==true,
            "enabled":item["enabled"]==true,"signed":item["signed"]==true,"bundled":item["bundled"]==true,
            "remove":!s(&view["remove"]).is_empty(),"rollback":!s(&view["rollback"]).is_empty(),
            "model":list(&item["models"]).iter().any(|m|m["id"]==item["selectedModel"]),
            "progress":item["modelProgress"].is_u64(),"importing":item["modelImport"]==true,
            "connected":item["connected"]==true,"ready":stats["ready"]==true,"running":item["running"]==true,
            "phase":!s(&stats["windowState"]).is_empty(),"modelState":stats["modelState"].is_string(),
            "video":item["video"]==true,"service":item["kind"]=="service","effect":item["effect"].is_object(),
            "script":item["native"]==false,"task":item["kind"]=="task","frames":stats["frames"].as_u64().unwrap_or(0)>0,
            "interpolate":item["frameMode"]=="interpolate","playing":playing,"panel":item["panel"]!=false,
            "window":item["window"]==true,"pcm":item["pcm"]==true,"order":item["order"].as_u64().unwrap_or(0),
            "count":self.items().iter().filter(|i|i["pcm"]==true).count(),"controller":controller
        })
    }
    pub fn package_part(
        &mut self,
        ui: &mut Ui<'_>,
        id: &str,
        part: &PackagePart,
        [x, y, w]: [f32; 3],
        dpr: f32,
        playing: bool,
    ) -> f32 {
        use PackagePart::*;
        if matches!(part, Loading) {
            let [_, refresh_r, _, _] = crate::components::row(
                skia_safe::Rect::from_xywh(x, y, w, 48.),
                [None, Some(44.), Some(6.), Some(76.)],
            );
            crate::components::icon_button(
                ui,
                refresh_r,
                "refresh",
                18.,
                ui.p.muted,
                Action::Run("extension.refresh", Value::Null),
            );
            return detail_skeleton(ui, x, y, w);
        }
        if let Missing { label } = part {
            let [msg_r, refresh_r] =
                crate::components::row(skia_safe::Rect::from_xywh(x, y, w, 44.), [None, Some(44.)]);
            crate::components::icon_button(
                ui,
                refresh_r,
                "refresh",
                18.,
                ui.p.muted,
                Action::Run("extension.refresh", Value::Null),
            );
            ui.text(
                label,
                msg_r.left + 5.,
                y + 11.,
                (msg_r.width() - 10.).max(1.),
                14.,
                false,
                ui.p.muted,
                2,
            );
            return 64.;
        }
        let Some(item) = find(&self.state, id) else {
            return 0.;
        };
        let enabled = item["enabled"] == true;
        let p = ui.p;
        let mut cy = y;
        let view = &self.view["items"][id];

        match part {
            Loading | Missing { .. } => return 0.,
            Heading => {
                let name = s(&item["name"]);
                let button = s(&view["button"]);
                let [head_r, refresh_r, _, toggle_r] = crate::components::row(
                    skia_safe::Rect::from_xywh(x, cy, w, 48.),
                    [None, Some(44.), Some(6.), Some(76.)],
                );
                ui.text(
                    name,
                    head_r.left + 3.,
                    cy + 2.,
                    (head_r.width() - 6.).max(1.),
                    17.,
                    true,
                    p.ink,
                    1,
                );
                ui.text(
                    &format!("{}  ·  {}", s(&item["author"]), s(&item["version"])),
                    head_r.left + 3.,
                    cy + 29.,
                    (head_r.width() - 6.).max(1.),
                    12.,
                    false,
                    p.muted,
                    1,
                );
                crate::components::icon_button(
                    ui,
                    refresh_r,
                    "refresh",
                    18.,
                    p.muted,
                    Action::Run("extension.refresh", Value::Null),
                );
                let toggle = match s(&view["toggle"]) {
                    "modelCancel" => Action::Run("extension.modelCancel", target(item)),
                    "disable" => Action::Run("extension.disable", target(item)),
                    "enable" => {
                        let mut arg = target(item);
                        arg["model"] = item["selectedModel"].clone();
                        consent(s(&view["enable"]), "extension.enable", arg)
                    }
                    _ => Action::None,
                };
                pill(
                    ui,
                    toggle_r.left,
                    cy + 4.,
                    toggle_r.width(),
                    button,
                    toggle,
                    !enabled,
                );
                cy += 54.;
                cy += ui.text(id, x + 3., cy, w - 6., 11., false, p.tertiary, 2) + 9.;
            }
            Error => {
                let err = s(&item["error"]);
                cy += ui.text(err, x + 3., cy, w - 6., 13., false, p.danger, 3) + 9.;
            }
            Signature { label, stamp } => {
                let sign = if *stamp {
                    format!(
                        "{label}{}…",
                        s(&item["signer"]).chars().take(16).collect::<String>()
                    )
                } else {
                    label.clone()
                };
                cy += ui.text(&sign, x + 3., cy, w - 6., 12., false, p.muted, 2) + 10.;
            }
            Versions { remove, rollback } => {
                let mut bx = x;
                if *remove {
                    pill(
                        ui,
                        bx,
                        cy,
                        112.,
                        s(&view["label"]),
                        consent(s(&view["remove"]), "extension.remove", target(item)),
                        false,
                    );
                    bx += 120.;
                }
                if let Some(text) = rollback {
                    pill(
                        ui,
                        bx,
                        cy,
                        112.,
                        text,
                        consent(s(&view["rollback"]), "extension.rollback", target(item)),
                        false,
                    );
                }
                cy += 54.;
            }
            Progress { label } | LockedModel { label } => {
                let Some(current) = list(&item["models"])
                    .iter()
                    .find(|m| m["id"] == item["selectedModel"])
                else {
                    return 0.;
                };
                if matches!(part, Progress { .. }) {
                    let verb = label;
                    let Some(percent) = item["modelProgress"].as_u64() else {
                        return 0.;
                    };
                    let note = format!("正在{verb} {}  ·  {percent}%", s(&current["name"]));
                    ui.text(&note, x + 3., cy, w - 6., 14., true, p.ink, 1);
                    ui.rect(x + 3., cy + 30., w - 6., 4., 2., p.line);
                    if percent > 0 {
                        ui.rect(
                            x + 3.,
                            cy + 30.,
                            (w - 6.) * percent as f32 / 100.,
                            4.,
                            2.,
                            p.cta,
                        );
                    }
                    cy += 52.;
                } else {
                    let note = format!("{}  ·  {label}", s(&current["name"]));
                    cy += ui.text(&note, x + 3., cy, w - 6., 13., false, p.secondary, 2) + 12.;
                }
            }
            Models {
                heading,
                downloaded,
                download,
                active: active_label,
                choose,
                remove,
                import,
            } => {
                let models = list(&item["models"]);
                let active = models.iter().find(|m| m["id"] == item["selectedModel"]);
                let Some(current) = active else { return 0. };
                ui.text(heading, x + 3., cy, w - 6., 15., true, p.ink, 1);
                cy += 32.;
                for model in models {
                    let selected = current["id"] == model["id"];
                    let size = model["size_bytes"].as_f64().unwrap_or(0.) / 1e6;
                    let state = if model["local"] == true {
                        downloaded
                    } else {
                        download
                    };
                    let [info_r, _, pick_r] = crate::components::row(
                        skia_safe::Rect::from_xywh(x, cy, w, 46.),
                        [None, Some(8.), Some(76.)],
                    );
                    ui.text(
                        s(&model["name"]),
                        info_r.left + 3.,
                        cy,
                        (info_r.width() - 6.).max(1.),
                        14.,
                        selected,
                        p.ink,
                        1,
                    );
                    ui.text(
                        &format!("{size:.1} MB  ·  {state}"),
                        info_r.left + 3.,
                        cy + 23.,
                        (info_r.width() - 6.).max(1.),
                        12.,
                        false,
                        p.muted,
                        1,
                    );
                    let mut arg = target(item);
                    arg["model"] = model["id"].clone();
                    let pill_rect =
                        skia_safe::Rect::from_xywh(pick_r.left, cy + 1., pick_r.width(), 40.);
                    let hit_rect =
                        skia_safe::Rect::from_xywh(pick_r.left, cy - 1., pick_r.width(), 44.);
                    let tab = crate::tabs::TabItem::new(hit_rect, selected);
                    crate::components::pill(
                        ui,
                        pill_rect,
                        if selected { p.cta } else { p.soft },
                        (!selected).then_some(p.line),
                    );
                    ui.center(
                        if selected { active_label } else { choose },
                        pill_rect.left,
                        pill_rect.top,
                        pill_rect.width(),
                        pill_rect.height(),
                        14.,
                        true,
                        if selected { p.on_cta } else { p.ink },
                    );
                    tab.hit(ui, || Action::Run("extension.modelSelect", arg));
                    cy += 55.;
                }
                let mut arg = target(item);
                arg["model"] = current["id"].clone();
                let (label, action) = if !s(&view["modelRemove"]).is_empty() {
                    (
                        remove,
                        consent(s(&view["modelRemove"]), "extension.modelRemove", arg),
                    )
                } else {
                    cy += ui.text(
                        s(&current["filename"]),
                        x + 3.,
                        cy,
                        w - 6.,
                        12.,
                        false,
                        p.muted,
                        2,
                    ) + 8.;
                    (import, Action::Run("extension.modelImport", arg))
                };
                pill(ui, x, cy, 132., label, action, false);
                cy += 56.;
            }
            Disabled { label } => {
                cy += ui.text(
                    s(&item["description"]),
                    x + 3.,
                    cy,
                    w - 6.,
                    14.,
                    false,
                    p.secondary,
                    5,
                ) + 18.;

                cy += ui.text(label, x + 3., cy, w - 6., 13., false, p.muted, 4) + 16.;
            }
            Status { source, label } => {
                let text = match source {
                    StatusSource::Status => s(&view["status"]),
                    StatusSource::Window => s(&item["stats"]["windowState"]),
                    StatusSource::Model => s(&item["stats"]["modelState"]),
                    StatusSource::Video => s(&item["videoStatus"]),
                    StatusSource::Text => label,
                };
                ui.text(text, x + 3., cy, w - 6., 13., false, p.muted, 1);
                cy += 30.;
            }
            FrameInfo => {
                let video = &item["stats"];
                let detail = format!(
                    "{} · 目标 {:.0} fps · 已插入 {} 帧 · 迟到 {} 帧",
                    s(&video["detail"]),
                    video["effectiveFps"].as_f64().unwrap_or(0.),
                    video["inserted"].as_u64().unwrap_or(0),
                    video["late"].as_u64().unwrap_or(0)
                );
                cy += ui.text(&detail, x + 3., cy, w - 6., 13., false, p.muted, 3) + 8.;
            }
            Retry { label } => {
                if let Some(e) = &self.controller.3 {
                    cy += ui.text(e, x + 3., cy, w - 6., 13., false, p.danger, 3) + 8.;
                    pill(
                        ui,
                        x,
                        cy,
                        112.,
                        label,
                        Action::Run("extension.reload", target(item)),
                        false,
                    );
                    cy += 52.;
                }
            }
            Job {
                fallback,
                progress,
                cancel,
                button,
            } => {
                let task = &self.controller.4;
                let msg = if *progress {
                    format!(
                        "{} · {:.0}%",
                        s(&task["message"]),
                        task["progress"].as_f64().unwrap_or(0.) * 100.
                    )
                } else if fallback.is_empty() {
                    s(&task["message"]).to_owned()
                } else {
                    fallback.clone()
                };
                cy += ui.text(
                    &msg,
                    x + 3.,
                    cy,
                    w - 6.,
                    13.,
                    false,
                    if task["failed"] == true {
                        p.danger
                    } else {
                        p.muted
                    },
                    3,
                ) + 8.;

                if let Some(button) = button {
                    let mut arg = target(item);
                    arg[if *cancel {
                        "cancelTask"
                    } else {
                        "saveArtifact"
                    }] = true.into();
                    pill(
                        ui,
                        x,
                        cy,
                        w,
                        button,
                        Action::Run("extension.controller", arg),
                        false,
                    );
                    cy += 50.;
                }
            }
            Commands => {
                for (key, label) in &self.controller.1 {
                    let mut arg = target(item);
                    arg["action"] = key.clone().into();
                    pill(
                        ui,
                        x,
                        cy,
                        w,
                        label,
                        Action::Run("extension.controller", arg),
                        true,
                    );
                    cy += 50.;
                }
            }
            Controls { ready } => cy += default_controls(ui, item, x, cy, w, *ready),
            Panel { ready, reload } => {
                if let Some(session) = &mut self.session
                    && same(item, &session.key)
                {
                    let model = json!({"controller":self.controller.2,"dark":p.dark, "playing":playing, "values":item["values"],
                    "running":item["running"]==true, "task":item["task"].as_object().cloned().unwrap_or_default(),
                    "stats":item["stats"].as_object().cloned().unwrap_or_default()});
                    let input = (model, w, dpr);
                    if session.last_input.as_ref() != Some(&input)
                        && let Ok(panel) = &mut session.panel
                    {
                        match panel.render(&input.0, w, dpr) {
                            Ok(frame) => {
                                session.frame = Some(frame);
                                session.last_input = Some(input);
                            }
                            Err(e) => {
                                session.panel = Err(format!("面板显示失败 · {e}"));
                                session.frame = None;
                            }
                        }
                    }
                    if let Some(frame) = &session.frame {
                        draw_panel(ui, item, frame, x, cy, w, *ready, &session.mount);
                        cy += frame.height + 14.;
                    } else if let Err(msg) = &session.panel {
                        cy += ui.text(msg, x + 3., cy, w - 6., 13., false, p.danger, 4) + 8.;
                        pill(
                            ui,
                            x,
                            cy,
                            96.,
                            reload,
                            Action::Run("extension.reload", target(item)),
                            false,
                        );
                        cy += 52.;
                    } else {
                        cy += panel_skeleton(ui, x, cy, w);
                    }
                } else {
                    // Reserve space while the async JS panel bundle is fetched and initialized.
                    cy += panel_skeleton(ui, x, cy, w);
                }
            }
            Routing { ready } => {
                cy += if *ready {
                    routing(ui, item, x, cy, w)
                } else {
                    routing_skeleton(ui, x, cy, w)
                }
            }
            Order { label, up, down } => {
                cy += ui.text(label, x + 3., cy, w - 6., 13., true, p.ink, 1) + 8.;

                for (dx, delta, name) in [(0., -1, up), (100., 1, down)] {
                    if let Some(name) = name {
                        let mut arg = target(item);
                        arg["delta"] = delta.into();
                        pill(
                            ui,
                            x + dx,
                            cy,
                            94.,
                            name,
                            Action::Run("extension.move", arg),
                            false,
                        );
                    }
                }
                cy += 50.;
            }
            Cancel { label } => {
                pill(
                    ui,
                    x,
                    cy,
                    96.,
                    label,
                    Action::Run("extension.cancel", target(item)),
                    false,
                );
                cy += 52.;
            }
            Space => cy += 8.,
        }
        cy - y
    }
}

fn default_controls(ui: &mut Ui<'_>, item: &Value, x: f32, y: f32, w: f32, ready: bool) -> f32 {
    let mut cy = y;
    let alpha = if ready { 1. } else { 0.45 };
    let fade = |c: skia_safe::Color| c.with_a((c.a() as f32 * alpha).round() as u8);
    let presets = list(&item["presets"]);
    if !presets.is_empty() {
        let entries: Vec<_> = presets
            .iter()
            .map(|preset| {
                let mut arg = target(item);
                arg["values"] = preset["values"].clone();
                let selected = preset["values"].as_object().is_some_and(|map| {
                    map.iter().all(|(key, value)| {
                        list(&item["parameters"])
                            .iter()
                            .position(|p| p["id"] == *key)
                            .is_some_and(|n| {
                                (item["values"][n].as_f64().unwrap_or(-1.)
                                    - value.as_f64().unwrap_or(-2.))
                                .abs()
                                    < 0.00001
                            })
                    })
                });
                crate::tabs::Entry::new(
                    s(&preset["label"]),
                    selected,
                    if ready {
                        Action::Run("extension.setMany", arg)
                    } else {
                        Action::None
                    },
                )
            })
            .collect();
        if ready {
            cy += crate::tabs::pill_strip(
                ui,
                "ext.presets",
                "ext.presets.rail",
                x,
                cy,
                w,
                40.,
                &entries,
                13.,
            ) + 12.;
        } else {
            let mut px = x;
            for entry in &entries {
                let pw = (ui.measure(entry.label, 13., entry.active) + 28.).max(44.);
                if px + pw > x + w {
                    break;
                }
                let bg = if entry.active {
                    fade(if ui.p.dark {
                        ui.p.surface_elevated
                    } else {
                        ui.p.surface
                    })
                } else {
                    fade(ui.p.soft)
                };
                crate::components::pill(
                    ui,
                    skia_safe::Rect::from_xywh(px, cy, pw, 40.),
                    bg,
                    Some(fade(ui.p.line)),
                );
                ui.center(
                    entry.label,
                    px,
                    cy,
                    pw,
                    40.,
                    13.,
                    entry.active,
                    fade(if entry.active { ui.p.ink } else { ui.p.muted }),
                );
                px += pw + 6.;
            }
            cy += 52.;
        }
    }
    let ext_id = s(&item["id"]);
    for (index, param) in list(&item["parameters"]).iter().enumerate() {
        let f = item["values"][index]
            .as_f64()
            .unwrap_or_default()
            .clamp(0., 1.) as f32;
        let lo = param["min"].as_f64().unwrap_or(0.);
        let hi = param["max"].as_f64().unwrap_or(1.);
        let step = param["step"].as_f64().unwrap_or(0.);
        if step == 1. && lo == 0. && hi == 1. {
            let on = f >= 0.5;
            let [label_r, switch_r] = crate::components::row(
                skia_safe::Rect::from_xywh(x, cy, w, 48.),
                [None, Some(48.)],
            );
            ui.text(
                s(&param["label"]),
                label_r.left + 3.,
                cy + 14.,
                (label_r.width() - 6.).max(1.),
                14.,
                true,
                fade(ui.p.ink),
                1,
            );
            let param_id = s(&param["id"]);
            let key = if param_id.is_empty() {
                format!("ext.{ext_id}.{index}")
            } else {
                format!("ext.{ext_id}.{param_id}")
            };
            crate::components::switch_keyed(
                ui,
                &key,
                switch_r.right - 40.,
                switch_r.center_y(),
                on,
                alpha,
                true,
            );
            if ready {
                ui.hit(
                    x,
                    cy,
                    w,
                    48.,
                    parameter(item, index, if on { 0. } else { 1. }),
                );
            }
            cy += 52.;
            continue;
        }
        let display = if param["min"].is_number() {
            let val = crate::plugin_support::physical(param, f as f64);
            let text = format!("{val:.2}");
            format!(
                "{}{}",
                text.trim_end_matches('0').trim_end_matches('.'),
                s(&param["unit"])
            )
        } else {
            format!("{:.0}%", f * 100.)
        };
        ui.text(
            &format!("{}    {display}", s(&param["label"])),
            x + 3.,
            cy,
            w - 6.,
            14.,
            true,
            fade(ui.p.ink),
            1,
        );
        let rail = (w - 20.).max(0.);
        let mut arg = target(item);
        arg["index"] = index.into();
        crate::components::slider(ui, x + 10., cy + 26., rail, 24., f, ready, move |next| {
            let mut payload = arg.clone();
            let value = next.clamp(0., 1.) as f64;
            payload["value"] = if hi > lo && step > 0. {
                ((value * (hi - lo) / step).round() * step / (hi - lo)).clamp(0., 1.)
            } else {
                value
            }
            .into();
            Action::Run("extension.set", payload)
        });
        cy += 64.;
    }
    for t in list(&item["tasks"]) {
        let a = if ready {
            task(item, s(&t["id"]))
        } else {
            Action::None
        };
        pill(ui, x, cy, w, s(&t["label"]), a, false);
        cy += 50.;
    }
    if item["task"].as_object().is_some_and(|v| !v.is_empty()) {
        let result = item["task"]["message"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| item["task"].to_string());
        cy += ui.text(&result, x + 3., cy, w - 6., 13., false, ui.p.secondary, 6) + 12.;
    }
    cy - y
}

fn routing(ui: &mut Ui<'_>, item: &Value, x: f32, y: f32, w: f32) -> f32 {
    let mut cy = y + 6.;
    let active = s(&item["graph"]["active"]);
    let act = |op: &str, value: &str| {
        let mut arg = target(item);
        arg["op"] = op.into();
        arg["preset"] = value.into();
        Action::Run("extension.graph", arg)
    };
    cy += ui.text(
        &format!(
            "分轨效果  ·  {}",
            if active.is_empty() {
                "原始分轨"
            } else {
                active
            }
        ),
        x + 3.,
        cy,
        w - 6.,
        14.,
        true,
        ui.p.ink,
        2,
    ) + 10.;
    let entries: Vec<_> = std::iter::once(("原始分轨", "dry"))
        .chain(
            list(&item["graphPresets"])
                .iter()
                .map(|p| (s(&p["label"]), s(&p["id"]))),
        )
        .enumerate()
        .map(|(i, (l, v))| {
            crate::tabs::Entry::new(
                l,
                l == active || (active.is_empty() && i == 0),
                act("preset", v),
            )
        })
        .collect();
    cy += crate::tabs::pill_strip(
        ui,
        "ext.routing",
        "ext.routing.rail",
        x,
        cy,
        w,
        40.,
        &entries,
        13.,
    ) + 12.;
    let mut choices = vec![Button::new(
        "粘贴场景 JSON",
        Action::Input {
            label: "输入或粘贴分轨场景 JSON".into(),
            initial: String::new(),
            submit: Box::new(act("import", "$input")),
        },
    )];
    if !active.is_empty() {
        choices.push(Button::new(
            "保存当前场景",
            Action::Input {
                label: "场景名称（同名覆盖）".into(),
                initial: active.to_owned(),
                submit: Box::new(act("save", "$input")),
            },
        ));
    }
    for scene in list(&item["graph"]["saved"])
        .iter()
        .filter_map(Value::as_str)
    {
        choices.push(Button::new(
            format!("应用 · {scene}"),
            act("restore", scene),
        ));
        choices.push(Button::new(
            format!("删除 · {scene}"),
            Action::Confirm(
                format!("删除场景「{scene}」？"),
                Box::new(act("remove", scene)),
            ),
        ));
    }
    pill(ui, x, cy, w, "管理分轨场景", Action::Menu(choices), false);
    cy + 52. - y
}

fn tile_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) {
    let p = ui.p;
    ui.rect(x, y, w, 68., 20., p.surface);
    ui.border(x, y, w, 68., 20., p.line);
    let inner = (w - 130.).max(40.);
    ui.rect(x + 16., y + 14., (inner * 0.56).min(180.), 15., 6., p.soft);
    ui.rect(x + 16., y + 40., (inner * 0.82).min(240.), 12., 6., p.soft);
    ui.rect(x + w - 92., y + 26., 52., 16., 8., p.soft);
}

fn panel_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    ui.rect(x, y, w, 132., 20., p.surface);
    ui.border(x, y, w, 132., 20., p.line);
    let inner = (w - 32.).max(40.);
    for i in 0..2 {
        let ry = y + 18. + i as f32 * 56.;
        ui.rect(x + 16., ry, (inner * 0.42).min(140.), 14., 6., p.soft);
        ui.rect(x + 16., ry + 26., inner, 6., 3., p.soft);
    }
    146.
}

fn routing_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    let cy = y + 6.;
    ui.rect(x + 3., cy, (w * 0.42).min(160.), 16., 6., p.soft);
    for i in 0..3 {
        let px = x + i as f32 * 96.;
        if px + 88. <= x + w {
            ui.rect(px, cy + 28., 88., 40., 20., p.soft);
        }
    }
    ui.rect(x, cy + 80., w, 40., 20., p.soft);
    132.
}

fn detail_skeleton(ui: &mut Ui<'_>, x: f32, y: f32, w: f32) -> f32 {
    let p = ui.p;
    ui.rect(x + 3., y + 4., (w * 0.46).min(180.), 18., 6., p.soft);
    ui.rect(x + 3., y + 30., (w * 0.34).min(130.), 12., 6., p.soft);
    ui.rect(x + w - 76., y + 4., 76., 40., 20., p.soft);
    ui.rect(x + 3., y + 58., (w * 0.52).min(210.), 12., 6., p.soft);
    let cy = y + 84.;
    let h = panel_skeleton(ui, x, cy, w);
    cy + h - y + 8.
}

fn pill(ui: &mut Ui<'_>, x: f32, y: f32, w: f32, text: &str, action: Action, primary: bool) {
    let p = ui.p;
    let enabled = action != Action::None;
    let alpha = if enabled { 1. } else { 0.45 };
    let fade = |c: skia_safe::Color| c.with_a((c.a() as f32 * alpha).round() as u8);
    let rect = skia_safe::Rect::from_xywh(x, y, w, 40.);
    crate::components::pill(
        ui,
        rect,
        fade(if primary { p.cta } else { p.soft }),
        (!primary).then(|| fade(p.line)),
    );
    ui.center(
        text,
        x,
        y,
        w,
        40.,
        14.,
        true,
        fade(if primary { p.on_cta } else { p.ink }),
    );
    if enabled {
        ui.hit(x, y - 2., w, 44., action);
    }
}
fn tile(
    ui: &mut Ui<'_>,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    note: &str,
    status: &str,
    action: Action,
) {
    let p = ui.p;
    ui.rect(x, y, w, 68., 20., p.surface);
    ui.border(x, y, w, 68., 20., p.line);
    let [info_r, status_r, arrow_r] = crate::components::row(
        skia_safe::Rect::from_xywh(x + 16., y, (w - 32.).max(1.), 68.),
        [
            None,
            Some(if status.is_empty() { 0. } else { 76. }),
            Some(20.),
        ],
    );
    ui.text(
        title,
        info_r.left,
        y + 11.,
        (info_r.width() - 8.).max(1.),
        15.,
        true,
        p.ink,
        1,
    );
    ui.text(
        note,
        info_r.left,
        y + 37.,
        (info_r.width() - 8.).max(1.),
        12.,
        false,
        p.muted,
        1,
    );
    if !status.is_empty() {
        ui.center(
            status,
            status_r.left,
            y,
            status_r.width(),
            68.,
            12.,
            false,
            p.secondary,
        );
    }
    ui.icon(
        "chevron",
        arrow_r.center_x() - 9.,
        arrow_r.center_y() - 9.,
        18.,
        p.muted,
    );
    ui.hit(x, y, w, 68., action);
}
fn draw_panel(
    ui: &mut Ui<'_>,
    item: &Value,
    frame: &Frame,
    x: f32,
    y: f32,
    w: f32,
    ready: bool,
    mount: &str,
) {
    let h = frame.height;
    ui.paint(x, y, w, h, |canvas| {
        canvas.save();
        canvas.clip_rect(
            skia_safe::Rect::from_wh(w, h),
            skia_safe::ClipOp::Intersect,
            false,
        );
        canvas.draw_picture(&frame.picture, None, None);
        canvas.restore();
    });
    if !ready {
        return;
    }
    for hit in &frame.hits {
        let [left, top, width, height] = hit.rect;
        if !hit.rect.iter().all(|n| n.is_finite())
            || width <= 0.
            || height <= 0.
            || left < 0.
            || top < 0.
            || left + width > w + 0.01
            || top + height > h + 0.01
        {
            continue;
        }
        let (x, y) = (x + left, y + top);
        let mut action = match &hit.action {
            Interaction::Slider(index) => {
                let index = *index;
                if index < list(&item["parameters"]).len() {
                    let mut arg = target(item);
                    arg["mount"] = mount.into();
                    arg["index"] = index.into();
                    ui.slider(x, y, width, height, move |v| {
                        let mut data = arg.clone();
                        data["value"] = v.clamp(0., 1.).into();
                        Action::Run("extension.set", data)
                    });
                }
                continue;
            }
            Interaction::Set(index, value) => parameter(item, *index, *value),
            Interaction::Task(id) => task(item, id),
            Interaction::Message(data) => {
                let mut arg = target(item);
                arg["message"] = data.clone();
                Action::Run("extension.controller", arg)
            }
            Interaction::Cancel if item["running"] == true => {
                Action::Run("extension.cancel", target(item))
            }
            Interaction::Cancel => Action::None,
        };
        if let Action::Run(_, arg) = &mut action {
            arg["mount"] = mount.into();
        }
        if action != Action::None {
            ui.hit(x, y, width, height, action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({"id":"test.external","revision":"signed-1","enabled":true,"connected":true,"pcm":true,
            "values":[0.5],"parameters":[{"id":"gain"}],"tasks":[{"id":"test"}]})
    }

    #[test]
    fn only_enabled_audio_paths_count_toward_the_playback_badge() {
        let mut host = Extensions::default();
        let mut item = sample();
        item["pcm"] = false.into();
        item["controller"] = true.into();
        host.update(json!({"items":[item],"unavailable":["example.broken"]}));
        assert_eq!(host.active_audio_count(), 0);
        assert_eq!(host.items().len(), 1);
        let inventory = host.inventory();
        assert_eq!(inventory.len(), 2);
        assert_eq!(inventory[1], json!({"id":"example.broken","enabled":false}));
        item["window"] = true.into();
        host.update(json!({"items":[item,sample()]}));
        assert_eq!(host.active_audio_count(), 2);
        item["connected"] = false.into();
        host.update(json!({"items":[item]}));
        assert!(!host.connected());
    }

    #[test]
    fn update_consent_is_one_shot_and_cannot_follow_a_changed_preview() {
        let owner = crate::script::Script::new().unwrap().program();
        let mut host = Extensions::default();
        let new = json!({"id":"test.external","revision":"signed-2"});
        host.update(json!({"items":[sample()],"preview":new}));
        assert!(!host.defer(&owner, &target(&sample())));
        assert!(host.defer(&owner, &new));
        assert_eq!(host.take_deferred(&owner), Some(new.clone()));
        assert!(host.take_deferred(&owner).is_none());
        assert!(host.defer(&owner, &new));
        host.update(
            json!({"items":[sample()],"preview":{"id":"test.external","revision":"signed-3"}}),
        );
        assert!(host.take_deferred(&owner).is_none());
        host.update(json!({"items":[sample()],"preview":new}));
        assert!(host.defer(&owner, &new));
        let mut changed = sample();
        changed["revision"] = json!("other");
        host.update(json!({"items":[changed],"preview":new}));
        assert!(host.take_deferred(&owner).is_none());
        host.update(json!({"items":[],"preview":new}));
        assert!(!host.defer(&owner, &new));
    }

    #[test]
    fn consent_and_panel_cache_are_bound_to_the_exact_install() {
        let mut host = Extensions::default();
        let item = sample();
        let key = target(&item);
        assert!(!host.accepts(&key));
        host.update(json!({"items":[item]}));
        assert!(host.accepts(&key) && host.connected());
        assert!(host.sync_panel("test.external", |_| Err("invalid".into())));
        assert!(!host.sync_panel("test.external", |_| panic!("failed panel mounted twice")));
        let mut replacement = item.clone();
        replacement["revision"] = "signed-2".into();
        host.update(json!({"items":[replacement]}));
        assert!(host.session.is_none() && !host.accepts(&key));
        replacement["enabled"] = false.into();
        host.update(json!({"items":[replacement]}));
        assert!(!host.sync_panel("test.external", |_| panic!("loaded without consent")));
        assert!(!host.connected());
    }

    #[test]
    fn panel_mount_changes_even_for_same_revision() {
        let mut host = Extensions::default();
        host.update(json!({"items":[sample()]}));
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
                    .render(&json!({"values":[0.5]}), 320., 1.)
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
        assert!(
            matches!(parameter(&item,0,1.5), Action::Run("extension.set",a)
            if a["value"]==1.0 && a["revision"]=="signed-1" && a["id"]=="test.external")
        );
        assert_eq!(task(&item, "settings.update"), Action::None);
        assert!(matches!(
            task(&item, "test"),
            Action::Run("extension.run", _)
        ));
        item["running"] = true.into();
        assert_eq!(task(&item, "test"), Action::None);
    }

    #[test]
    fn extension_page_omits_duplicate_topbar_guards_not_ready_and_uses_switch_for_booleans() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let images = crate::images::Images::new(runtime.handle().clone()).unwrap();
        let settings = json!({});
        let auth = json!({"status":"authenticated"});

        let mount = |ext: &mut Extensions, route: &Route| {
            let mut engine = lim_ui_core::UiEngine::new();
            let mut scene =
                crate::scene::Scene::new(&mut engine, lim_ui_core::ViewportId(0)).unwrap();
            scene.reduced = true;
            let parent = scene.layer(&mut engine, scene.root, 600., 800.);
            let mut offsets = crate::scene::Offsets::new();
            let fonts = scene.fonts.clone();
            let mut ui = Ui {
                window: None,
                images: &images,
                mouse: None,
                engine: &mut engine,
                scene: &mut scene,
                parent,
                offsets: &mut offsets,
                fonts,
                p: crate::ui::Palette::new(false),
                w: 600.,
                h: 800.,
                route,
                settings: &settings,
                following: None,
                discussion: None,
                auth: &auth,
                loading: false,
                pending: false,
                appending: false,
                draft: "",
                position_ms: 0,
                editing: false,
                preedit: "",
                select_all: false,
                cursor: 0,
            };
            use crate::bindings::view::{Composition, Row};
            let plan: Composition = ui
                .scene
                .script
                .program()
                .composition(&json!({"route":route.name,"params":route.params,
                "w":600,"snapshot":{"extension":ext.package_facts(s(&route.params["id"]),false),"catalog":ext.catalog_facts(false),"pluginId":!s(&route.params["id"]).is_empty()}}))
                .unwrap();
            let mut h = 0.;
            for row in plan.rows {
                h += match row {
                    Row::Gap { height } => height,
                    Row::Extensions { width } => {
                        let mut y = h;
                        for part in &plan.catalog {
                            y += ext.package_widget(&mut ui, part, 16., y, width.min(568.), false);
                        }
                        y - h + 4.
                    }
                    Row::PackageSection { width, part } => ext.package_part(
                        &mut ui,
                        s(&route.params["id"]),
                        &part,
                        [16., h, width.min(568.)],
                        1.,
                        false,
                    ),
                    _ => panic!("unexpected plugin component"),
                }
            }
            (h, scene)
        };

        // Catalog has no duplicate Action::Back TopBar and retains extension.refresh.
        let mut ext = Extensions::default();
        let (_, cat_scene) = mount(&mut ext, &Route::root("plugins"));
        assert!(
            !cat_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Back))
        );
        assert!(
            cat_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("extension.refresh", _)))
        );

        // Detail before catalog reply renders skeleton (> 150 dp) instead of 64 dp missing message.
        let detail_route = Route::new("plugin", json!({"id":"test.external","extension":true}));
        let (loading_h, _) = mount(&mut ext, &detail_route);
        assert!(
            loading_h > 150.,
            "expected detail skeleton height, got {loading_h}"
        );

        // Boolean param renders switch (hit action) while slider is disabled when !ready.
        let not_ready = json!({
            "items": [{
                "id":"test.external","revision":"signed-1","name":"测试音效","author":"A","version":"1.0",
                "enabled":true,"connected":true,"panel":false,"stats":{"ready":false},
                "values":[1.0, 0.5],
                "parameters":[
                    {"id":"bypass","label":"开关","min":0,"max":1,"step":1},
                    {"id":"gain","label":"增益","min":0,"max":10,"step":0.5}
                ]
            }]
        });
        ext.update(not_ready);
        let (_, nr_scene) = mount(&mut ext, &detail_route);
        assert!(nr_scene.sliders.is_empty(), "!ready must disable sliders");
        assert!(
            !nr_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("extension.set", _))),
            "!ready must disable boolean switch hits"
        );

        let ready = json!({
            "items": [{
                "id":"test.external","revision":"signed-1","name":"测试音效","author":"A","version":"1.0",
                "enabled":true,"connected":true,"panel":false,"stats":{"ready":true},
                "values":[1.0, 0.5],
                "parameters":[
                    {"id":"bypass","label":"开关","min":0,"max":1,"step":1},
                    {"id":"gain","label":"增益","min":0,"max":10,"step":0.5}
                ]
            }]
        });
        ext.update(ready);
        let (_, ready_scene) = mount(&mut ext, &detail_route);
        assert_eq!(
            ready_scene.sliders.len(),
            1,
            "only non-boolean param uses slider"
        );
        assert!(
            ready_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("extension.set", v) if v["index"] == 0 && v["value"] == 0.0)),
            "boolean param toggle flips 1.0 -> 0.0 via switch hit"
        );
        assert!(
            ready_scene
                .actions
                .values()
                .any(|a| matches!(a, Action::Run("extension.refresh", _))),
            "detail page must expose extension.refresh"
        );
    }

    #[test]
    #[ignore = "Set PRISM_PANEL to the example's independently bundled panel.js"]
    fn independent_author_panel() -> anyhow::Result<()> {
        let mut panel = Panel::new(&std::fs::read_to_string(std::env::var("PRISM_PANEL")?)?)?;
        let mut state = json!({"values":[0.65,0.85],"playing":true,"stats":{"ready":true}});
        for (w, dpr) in [(320., 2.25), (640., 1.), (285., 3.), (320., 2.25)] {
            state["running"] = false.into();
            let first = panel.render(&state, w, dpr)?;
            assert_eq!(first.hits.len(), 6);
            assert!(
                first
                    .hits
                    .iter()
                    .any(|h| matches!(&h.action,Interaction::Task(id) if id=="profile"))
            );
            let slider = first
                .hits
                .iter()
                .find(|h| h.action == Interaction::Slider(0))
                .unwrap();
            assert!((slider.rect[2] - (w - 40.)).abs() < 1.);
            let mut surface =
                skia_safe::surfaces::raster_n32_premul((w as i32, first.height as i32)).unwrap();
            surface.canvas().draw_picture(&first.picture, None, None);
            let bg = surface.peek_pixels().unwrap().get_color((10, 40));
            assert_eq!(bg, skia_safe::Color::from_rgb(0x18, 0x1f, 0x2d));
            state["running"] = true.into();
            state["values"][0] = 0.2.into();
            let second = panel.render(&state, w, dpr)?;
            assert!(second.hits.iter().any(|h| h.action == Interaction::Cancel));
            state["task"] = json!({"rmsDb":-12.3,"peakDb":-7.5});
        }
        Ok(())
    }
}
