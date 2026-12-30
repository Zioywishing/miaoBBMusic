//! The VM only sees opaque cover references and the subset of catalog fields
//! needed to resolve a row. The host retains and rehydrates image resources.
use super::{Item, Value, json};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Covers {
    serial: u64,
    resources: HashMap<String, String>,
    tokens: HashMap<String, String>,
}

pub(super) fn id(v: &Value) -> Option<String> {
    tile_id(v)
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}

fn text(v: &Value) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn tile_id(v: &Value) -> Option<&str> {
    text(v).filter(|s| !s.contains(['/', '\\', ':', '?', '#', '&', '=']))
}

pub(super) const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

pub(super) fn millis(v: &Value) -> Option<u64> {
    v.as_u64().filter(|&n| n <= MAX_SAFE_INTEGER)
}

impl Covers {
    fn token(&mut self, resource: &str) -> String {
        if let Some(token) = self.tokens.get(resource) {
            return token.clone();
        }
        self.serial += 1;
        let token = format!("q{}", self.serial);
        self.tokens.insert(resource.into(), token.clone());
        self.resources.insert(token.clone(), resource.into());
        token
    }

    pub fn expand(&self, item: &mut Item) {
        item.cover_id = item
            .cover_id
            .as_ref()
            .and_then(|token| self.resources.get(token).cloned());
    }

    pub fn prune<'a>(
        &mut self,
        count: usize,
        visible: impl Iterator<Item = &'a Item>,
        retained: &[String],
    ) {
        if self.tokens.len() <= count + 64 {
            return;
        }
        let mut keep: HashSet<_> = retained.iter().cloned().collect();
        for entry in visible {
            if let Some(key) = entry.cover_id.as_ref().and_then(|v| self.tokens.get(v)) {
                keep.insert(key.clone());
            }
        }
        self.tokens.retain(|_, v| keep.contains(v));
        self.resources.retain(|key, _| keep.contains(key));
    }

    pub fn row(&mut self, v: &Value) -> Value {
        let cover = text(&v["coverId"]).or_else(|| text(&v["coverResourceId"]));
        json!({
            "videoId":tile_id(&v["videoId"]), "partId":id(&v["partId"]),
            "authorName":text(&v["authorName"]), "creator":text(&v["creator"]),
            "title":text(&v["title"]), "authorId":id(&v["authorId"]),
            "coverId":cover.map(|s|self.token(s)), "durationMs":millis(&v["durationMs"])
        })
    }
    pub fn restore(&mut self, mut row: Item) -> Item {
        row.cover_id = row.cover_id.as_deref().map(|s| self.token(s));
        row
    }
    pub fn detail(&mut self, v: &Value) -> Value {
        let mut data = self.row(v);
        data["bvid"] = json!(tile_id(&v["bvid"]));
        data["epId"] = json!(id(&v["pgc"]["epId"]));
        data["parts"] = Value::Array(
            rows(&v["parts"])
                .map(|part| {
                    json!({
                        "id":id(&part["id"]).unwrap_or_default(),
                        "durationMs":millis(&part["durationMs"]).unwrap_or_default()
                    })
                })
                .collect(),
        );
        data["episodes"] = Value::Array(
            rows(&v["season"]["sections"])
                .flat_map(|s| rows(&s["episodes"]))
                .map(|episode| {
                    let mut row = self.row(episode);
                    row["epId"] = json!(id(&episode["epId"]));
                    row["isPgc"] = json!(episode["isPgc"] == true);
                    row
                })
                .collect(),
        );
        data
    }
    pub fn context(&mut self, extra: &Value) -> Value {
        let related: Vec<_> = rows(&extra["related"])
            .map(|v| {
                let mut row = self.row(v);
                row["bvid"] = json!(tile_id(&v["bvid"]));
                row
            })
            .collect();
        let chapters: Vec<_> = rows(&extra["chapters"])
            .take(64)
            .map(|v| {
                json!({
                    "title":v["title"].as_str().unwrap_or_default(),
                    "fromMs":millis(&v["fromMs"]).unwrap_or_default(),
                    "toMs":millis(&v["toMs"]).unwrap_or_default()
                })
            })
            .collect();
        json!({"type":"context","detail":self.detail(&extra["detail"]),"related":related,
            "videoId":tile_id(&extra["videoId"]), "partId":id(&extra["partId"]),
            "showRelated":extra["settings"]["showRelated"]!=false,"chapters":chapters})
    }
    pub fn payload(&mut self, method: &str, v: &Value) -> Value {
        if method == "queue.insertNext" {
            return if v["items"].is_array() {
                json!({"items":rows(&v["items"]).map(|row|self.row(row)).collect::<Vec<_>>()})
            } else {
                self.row(v)
            };
        }
        let mut out = json!({});
        if method == "queue.play" && v.get("revision").is_some() {
            // Preserve an invalid type as null so it cannot become an
            // unversioned local click. Never parse this decimal as a number.
            out["revision"] = json!(v["revision"].as_str());
        }
        for key in [
            "index",
            "to",
            "session",
            "positionMs",
            "startMs",
            "endMs",
            "deltaMs",
            "mode",
            "playMode",
            "enabled",
            "autoPlayNext",
            "restoreQueueOnLaunch",
            "label",
            "id",
        ] {
            if let Some(field) = v.get(key) {
                out[key] = match field {
                    Value::Number(n)
                        if n.as_i64()
                            .is_some_and(|v| v.unsigned_abs() <= MAX_SAFE_INTEGER) =>
                    {
                        field.clone()
                    }
                    Value::String(_) | Value::Bool(_) => field.clone(),
                    _ => Value::Null,
                };
            }
        }
        if v["videoId"].is_string() {
            out["videoId"] = json!(tile_id(&v["videoId"]).unwrap_or_default());
            // A newly enqueued video has an explicit empty part until its
            // first resolution. Keep this identity distinct from absent or
            // malformed input, which must still fail the row guard.
            out["partId"] = if v["partId"] == "" {
                json!("")
            } else {
                json!(id(&v["partId"]))
            };
        }
        out
    }
}
pub(super) fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
