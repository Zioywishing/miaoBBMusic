//! Native page resources are indexed by opaque handles issued by the router.
//! Parameters are projected before serialization. Keep gallery addresses,
//! avatars, draft text, embedded collections and credentials outside this API.
use super::*;
use crate::bindings::Program;
use serde::Deserialize;
use std::{collections::HashMap, rc::Rc};

pub(super) fn identity(route: &Route) -> Value {
    const PARAMS: &[&str] = &[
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
        "duration",
        "pubtimeRange",
        "tid",
        "userType",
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
                Value::Object(_) | Value::Array(_) => Value::Bool(true),
                _ => v.clone(),
            };
            params.insert(key.into(), scalar);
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
    #[serde(default)]
    pub part: bool,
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
    pub(super) fn load_request(&self, reuse: bool) -> Result<(Route, Load)> {
        let from = &self.screen.route;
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
            "shared":{"profile":data["profile"].is_object(),"areas":data["areas"].is_array(),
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
        for binding in &plan.reuse {
            let (target, key) = match binding {
                Reference::Profile => ("_profile", "profile"),
                Reference::Areas => ("_areas", "areas"),
                Reference::Issues => ("_weeklyIssues", "weeklyIssues"),
                Reference::Unread => ("unread", "unread"),
            };
            route.params[target] = data[key].clone();
        }
        if plan.patch.as_object().is_some_and(|v| !v.is_empty()) {
            merge(&mut route.params, plan.patch.clone());
        }
        Ok((route, plan))
    }
}
