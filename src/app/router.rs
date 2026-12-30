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
