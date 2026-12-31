//! Native page resources are indexed by opaque handles issued by the router.
//! Parameters are projected before serialization. Keep gallery addresses,
//! avatars, draft text, embedded collections and credentials outside this API.
use super::*;
use crate::bindings::Program;
use serde::Deserialize;
use std::{collections::HashMap, rc::Rc};

pub(crate) fn sheet_widget(route: &Route) -> Option<&'static str> {
    crate::bindings::routes::ROUTE_SHEETS
        .iter()
        .find_map(|&(name, widget, tabs)| {
            (route.name == name
                && (tabs.is_empty()
                    || route.params["standalone"] != true
                        && tabs.contains(&route.params["tab"].as_str().unwrap_or_default().trim())))
            .then_some(widget)
        })
}

pub(crate) fn is_drawer(route: &Route) -> bool {
    sheet_widget(route).is_some()
}

pub(crate) fn is_gallery(route: &Route) -> bool {
    sheet_widget(route) == Some("lightbox")
}

pub(super) fn identity(route: &Route) -> Value {
    const PARAMS: &[&str] = &[
        "literal",
        "freshIdx",
        "page",
        "category",
        "board",
        "weeklyNumber",
        "roomId",
        "tab",
        "parentAreaId",
        "areaId",
        "offset",
        "mid",
        "tagId",
        "standalone",
        "order",
        "keyword",
        "pick",
        "srcFolderId",
        "timelineType",
        "folderId",
        "readOnly",
        "subscribed",
        "_skipHistory",
        "followType",
        "followStatus",
        "pending",
        "filter",
        "max",
        "business",
        "query",
        "cursorId",
        "cursor",
        "next",
        "sort",
        "oidStr",
        "videoId",
        "replyType",
        "root",
        "id",
        "pluginId",
        "section",
        "dynamicId",
        "partId",
        "feedType",
    ];
    let mut params = serde_json::Map::new();
    for &key in PARAMS {
        if let Some(v) = route.params.get(key) {
            let scalar = match v {
                Value::Number(n) if n.as_u64().is_some_and(|n| n > 9_007_199_254_740_991) => {
                    Value::String(n.to_string())
                }
                Value::Number(n) if n.as_i64().is_some_and(|n| n < -9_007_199_254_740_991) => {
                    Value::String(n.to_string())
                }
                Value::Object(_) | Value::Array(_) => Value::Bool(true),
                _ => v.clone(),
            };
            params.insert(key.into(), scalar);
        }
    }
    if route.name == "search" {
        params.remove("order");
        params.remove("tab");
        if let Value::Object(search) = crate::projections::search::search_projection(&route.params) {
            params.extend(search);
        }
    }
    json!({"name":route.name,"params":params})
}

#[derive(Deserialize)]
pub(super) struct Change {
    pub changed: bool,
    pub gallery: bool,
    pub leave: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum ReplaceMode {
    Cache,
    Retain,
    Navigate,
}
#[derive(Deserialize)]
pub(super) struct Replace {
    pub local: Option<String>,
    pub mode: ReplaceMode,
    pub save: bool,
    pub inbox: bool,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub(super) enum Back {
    Plugins,
    Dismiss,
    Blur,
    Dock,
    Window,
    Lock,
    Thread,
    Pop { id: u64 },
    Host,
}
#[derive(Deserialize)]
pub(super) struct Push {
    pub id: u64,
    pub evict: Option<u64>,
}
#[derive(Deserialize)]
pub(super) struct Invalidation {
    pub expire: Vec<u64>,
    pub stale: Vec<u64>,
}
#[derive(Deserialize)]
pub(super) struct Target {
    pub resume: Option<String>,
    pub patch: Option<Value>,
}

pub(super) struct Resources {
    program: Program,
    contents: HashMap<u64, (Rc<Page>, Offsets)>,
}
impl Resources {
    pub(super) fn new(program: Program) -> Self {
        Self {
            program,
            contents: HashMap::new(),
        }
    }
    pub(super) fn key(&self, route: &Route) -> Option<String> {
        self.program
            .navigation(&json!({"op":"key","to":identity(route)}))
            .unwrap_or_else(|e| {
                eprintln!("{e}");
                None
            })
    }
    pub(super) fn get(&self, key: &str) -> Option<(Rc<Page>, Offsets)> {
        let id = self
            .program
            .navigation::<Option<u64>>(&json!({"op":"get","key":key}))
            .unwrap_or_else(|e| {
                eprintln!("{e}");
                None
            })?;
        self.contents.get(&id).cloned()
    }
    pub(super) fn insert(&mut self, key: String, page: Rc<Page>, offsets: Offsets) {
        match self
            .program
            .navigation::<u64>(&json!({"op":"put","key":key}))
        {
            Ok(id) => {
                self.contents.insert(id, (page, offsets));
            }
            Err(e) => eprintln!("{e}"),
        }
    }
    pub(super) fn release(&mut self) {
        self.contents.clear();
    }
    pub(super) fn clear(&mut self) {
        self.invalidate_prefix("*")
    }
    pub(super) fn discard(&mut self, ids: Vec<u64>) {
        for id in ids {
            self.contents.remove(&id);
        }
    }
    pub(super) fn invalidate_prefix(&mut self, prefix: &str) {
        match self
            .program
            .navigation(&json!({"op":"expire","prefix":prefix}))
        {
            Ok(ids) => self.discard(ids),
            Err(e) => {
                eprintln!("{e}");
                self.contents.clear()
            }
        }
    }
    pub(super) fn for_each_page_mut(&mut self, mut f: impl FnMut(&mut Page)) {
        for (page, _) in self.contents.values_mut() {
            f(Rc::make_mut(page))
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Origin {
    Current,
    Home,
    Media,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Source {
    Catalog,
    Library,
    Extension,
    Detail,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Inbox {
    None,
    Track,
    Restore,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Reference {
    Profile,
    Folder,
    Areas,
    Issues,
    Unread,
}
#[derive(Deserialize)]
pub(super) struct Load {
    pub target: Origin,
    pub source: Source,
    pub patch: Value,
    pub reuse: Vec<Reference>,
    pub portal: bool,
    pub inbox: Inbox,
    pub snapshot: bool,
}
#[derive(Deserialize)]
pub(super) struct Refresh {
    pub portal: bool,
    pub index: Option<String>,
    pub scroll: bool,
    pub retain: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Retry {
    None,
    Replace,
    Retain,
    Append,
    Retry,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Portal {
    None,
    Refresh,
    Ensure,
}
#[derive(Deserialize)]
pub(super) struct Reconnect {
    pub request: Retry,
    pub supplement: bool,
    pub portal: Portal,
}

impl App {
    pub(super) fn load_request(
        &self,
        reuse: bool,
    ) -> Result<(Route, Load, catalog::ReadResources)> {
        let projected = self.screen.projection();
        let from = &projected;
        let media = self.media.route.as_ref();
        let data = &self.screen.page.extra;
        let folders = data["folders"].as_array();
        let folder_id = &from.params["folderId"];
        let collected = folder_id
            .as_u64()
            .is_some()
            .then_some(folder_id)
            .or_else(|| folder_id.as_str().map(|_| folder_id))
            .and_then(|id| folders?.iter().find(|f| &f["id"] == id))
            .map(|folder| folder["ownership"] == "collected");
        let plan:Load=self.scene.script.program().navigation(&json!({
            "op":"load","to":identity(from),"media":media.map(identity),"reuse":reuse,
            "stale":self.screen.stale,"categories":self.settings["showHomeCategories"]==true,
            "snapshot":self.need_snapshot,"counts":self.inbox.counts.is_object(),
            "shared":{"profile":data["profile"].is_object(),"folder":data["folder"].is_object(),"areas":data["areas"].is_array(),
            "issues":data["weeklyIssues"].is_array(),"folders":folders.is_some(),"collected":collected,
            "unread":data["unread"].is_object(),"supplemented":data["supplemented"]==true}
        }))?;
        let mut route = match plan.target {
            Origin::Current => from.clone(),
            Origin::Home => Route::root("home"),
            Origin::Media => media
                .ok_or_else(|| anyhow::anyhow!("播放会话已结束"))?
                .clone(),
        };
        let mut resources = catalog::ReadResources::default();
        for binding in &plan.reuse {
            match binding {
                Reference::Profile => resources.profile = data["profile"].clone(),
                Reference::Folder => resources.folder = data["folder"].clone(),
                Reference::Areas => resources.areas = data["areas"].clone(),
                Reference::Issues => resources.issues = data["weeklyIssues"].clone(),
                Reference::Unread => route.params["unread"] = data["unread"].clone(),
            }
        }
        if plan.patch.as_object().is_some_and(|v| !v.is_empty()) {
            merge(&mut route.params, plan.patch.clone());
        }
        Ok((route, plan, resources))
    }
}

#[derive(Deserialize)]
struct PageState {
    projection: Option<Value>,
    generation: u64,
    loading: bool,
    fetching: bool,
    appending: bool,
    current: bool,
}

impl App {
    pub(super) fn page_event(&mut self, step: &'static str, retain: bool) -> bool {
        let rebind = step == "rebind";
        let step = if rebind { "select" } else { step };
        let mut event = json!({"op":"lifecycle","step":step,"generation":self.generation,"retain":retain,
            "route":if matches!(step,"select"|"start"){identity(&self.screen.route)}else{Value::Null}});
        if rebind {
            event.as_object_mut().unwrap().remove("generation");
        }
        match self.scene.script.program().navigation::<PageState>(&event) {
            Ok(page) => {
                if let Some(mut projection) = page.projection {
                    field_numbers(&mut projection, false);
                    self.screen.fields = if projection.as_object().is_some_and(|m| m.is_empty()) {
                        Value::Null
                    } else {
                        projection
                    };
                    self.scene.composition.invalidate();
                }
                let prev_generation = self.generation;
                self.generation = page.generation;
                self.loading = page.loading;
                self.fetching = page.fetching;
                self.appending = page.appending;
                if self.generation != prev_generation {
                    self.sync_ts_text_input_generation();
                }
                page.current
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.error_phase = Some(crate::bindings::ui_intents::LoadFailurePhase::Initial);
                self.invalidate();
                false
            }
        }
    }
    pub(super) fn select_route(&mut self, route: Route) {
        self.reset_fields();
        self.screen.route = route;
        self.page_event("select", false);
    }
    pub(super) fn patch_route(&mut self, patch: Value) {
        merge(&mut self.screen.route.params, patch);
        self.page_event("select", false);
    }
}

// Some section IDs exceed Number.MAX_SAFE_INTEGER. Screen fields carry only
// UI values. Tokenize integers losslessly and restore their JSON type on read.
fn field_numbers(value: &mut Value, encode: bool) {
    match value {
        Value::Array(values) => {
            for v in values {
                field_numbers(v, encode)
            }
        }
        Value::Object(fields) => {
            if !encode
                && fields.len() == 1
                && let Some(Value::String(n)) = fields.get("$u64")
                && let Ok(n) = n.parse::<u64>()
            {
                *value = json!(n);
                return;
            }
            for v in fields.values_mut() {
                field_numbers(v, encode)
            }
        }
        Value::Number(n) if encode && n.as_u64().is_some_and(|i| i > 9_007_199_254_740_991) => {
            *value = json!({"$u64":n.to_string()})
        }
        _ => {}
    }
}
#[derive(serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum PageIntent<'a> {
    WatchTab { tab: &'a str },
    ClearCursor,
    DismissFocus,
    SettingsSaved,
    KeywordSaved,
    OpenQueue,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum ControlProjection {
    Page(Value),
    Tray(Value),
}
impl App {
    pub(super) fn reset_fields(&mut self) {
        match self
            .scene
            .script
            .program()
            .navigation::<Value>(&json!({"op":"resetView"}))
        {
            Ok(_) => self.screen.fields = Value::Null,
            Err(e) => self.notify(e.to_string()),
        }
    }
    pub(super) fn page_intent(&mut self, intent: PageIntent<'_>) {
        self.receive_projection(json!({"op":"intent","generation":self.generation,"stamp":self.tray_stamp,"intent":intent}),None);
    }

    pub(super) fn activate_control(&mut self, mut intent: Value) -> bool {
        let mut photo = None;
        if intent["kind"] == "pickDownload" {
            let Some(Action::Play {
                video_id, part_id, ..
            }) = &self.media.current
            else {
                return false;
            };
            if !matches!(&self.modal, Some(Modal::Drawer(section)) if section == "download")
                || matches!(
                    self.mutation,
                    Some(("player.downloadBatch" | "downloads.start", _))
                )
            {
                return false;
            }
            let Some(pick) = crate::drawer::download_pick(
                &self.media.downloads["downloadCandidates"],
                &self.tray_view,
                &intent,
                video_id,
                part_id,
            ) else {
                return false;
            };
            intent = pick;
        }
        if intent["kind"] == "photo" {
            let Some(index) = intent["index"].as_u64() else {
                return false;
            };
            if self.screen.route.name != "image" {
                return false;
            }
            intent.as_object_mut().unwrap().remove("kind");
            photo = Some(intent);
            intent = json!({"kind":"photo","index":index});
        }
        field_numbers(&mut intent, true);
        self.receive_projection(json!({"op":"intent","generation":self.generation,"stamp":self.tray_stamp,"intent":intent}),photo)
    }
    fn receive_projection(&mut self, event: Value, photo: Option<Value>) -> bool {
        match self
            .scene
            .script
            .program()
            .navigation::<Option<ControlProjection>>(&event)
        {
            Ok(Some(ControlProjection::Tray(mut values))) if values.is_object() => {
                field_numbers(&mut values, false);
                self.tray_view = values;
                true
            }
            Ok(Some(ControlProjection::Page(mut view))) if view.is_object() => {
                field_numbers(&mut view, false);
                if let Some(photo) = photo
                    && view["index"] == photo["index"]
                {
                    self.patch_route(photo);
                }
                self.scene.composition.invalidate();
                self.screen.fields = view;
                true
            }
            Ok(_) => false,
            Err(e) => {
                self.notify(e.to_string());
                false
            }
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Destination {
    pub repeat: Option<String>,
    pub reuse: Option<String>,
    pub id: Option<u64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Delivery {
    pub initial: bool,
    pub refresh: Option<String>,
    pub copy: Vec<String>,
    pub retry: Option<String>,
    pub carry_relation: bool,
    pub login: bool,
    pub jump: bool,
    pub cache: bool,
    pub inbox: bool,
    pub watch: bool,
    pub play: bool,
    pub seek: bool,
    pub supplement: bool,
    pub chapters: bool,
    pub focus: bool,
    pub live: bool,
}
impl App {
    pub(super) fn delivery(
        &self,
        id: u64,
        result: &crate::model::Result<Page>,
        append: bool,
    ) -> anyhow::Result<Option<Delivery>> {
        let old = &self.screen.page.extra;
        let page = result.as_ref().ok();
        let data = page.map(|p| &p.extra).unwrap_or(&Value::Null);
        let p = &self.screen.route.params;
        self.scene.script.program().navigation(&json!({"op":"result","generation":id,"success":result.is_ok(),"append":append,
    "delay":page.and_then(|v|v.refresh_ms).map(|v|v.to_string()),
    "sameVideo":!old["videoId"].is_null()&&old["videoId"]==data["videoId"],"samePart":old["partId"]==data["partId"],
    "supplemented":old["supplemented"]==true,"oldRelation":old["detail"]["relation"].is_object(),"newRelation":data["detail"]["relation"].is_object(),
    "missingFolders":data["folders"].is_null()&&old["folders"].is_array(),"waiting":old["auth"]["status"]=="waiting",
    "completed":data["qrCompleted"]==true,"jump":self.screen.route.name=="search"&&crate::projections::search::is_jump(s(&p["query"])),
    "seek":p["startMs"].as_u64().is_some(),"room":p["roomId"].as_u64().is_some()}))
    }
}
