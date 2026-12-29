//! The catalog already owns the fetched parts, season and filtered related
//! cards. Use that data at a queue boundary without another network request.
use super::{Item, Queue, Value, item, list, same};

#[derive(Default)]
pub(super) struct Context {
    pub video_id: String,
    parts: Vec<Value>,
    previous: Option<Item>,
    next: Option<Item>,
}

impl Context {
    pub fn new(target: &Item, detail: &Value, related: &Value) -> Self {
        let mut previous = None;
        let mut next = None;
        let mut found = false;
        let sections = detail["season"]["sections"]
            .as_array()
            .into_iter()
            .flatten();
        for ep in sections.flat_map(|s| s["episodes"].as_array().into_iter().flatten()) {
            let mut episode = ep.clone();
            if ep["isPgc"] == true
                && let Some(id) = list::id(&ep["epId"])
            {
                episode["videoId"] = Value::String(format!("ep{id}"));
            }
            let Some(entry) = item(&episode) else {
                continue;
            };
            if entry.video_id == target.video_id {
                found = true;
            } else if found {
                next = Some(entry);
                break;
            } else {
                previous = Some(entry);
            }
        }
        if !found {
            previous = None;
        }
        if next.is_none() {
            next = related.as_array().into_iter().flatten().find_map(|row| {
                if !row.is_object() {
                    return None;
                }
                let mut tile = row.clone();
                if !tile["videoId"].is_string() {
                    tile["videoId"] = row["bvid"].clone();
                }
                item(&tile).filter(|v| v.video_id != target.video_id)
            });
        }
        Self {
            video_id: target.video_id.clone(),
            parts: detail["parts"].as_array().cloned().unwrap_or_default(),
            previous,
            next,
        }
    }

    pub fn adjacent(&self, current: &Item, forward: bool) -> Option<Item> {
        if self.video_id != current.video_id {
            return None;
        }
        let part = self
            .parts
            .iter()
            .position(|v| v["id"] == current.part_id)
            .and_then(|i| {
                if forward {
                    i.checked_add(1)
                } else {
                    i.checked_sub(1)
                }
            })
            .and_then(|i| self.parts.get(i));
        if let Some(part) = part
            && let Some(part_id) = list::id(&part["id"])
        {
            return Some(Item {
                part_id,
                duration_ms: part["durationMs"].as_u64().unwrap_or_default(),
                ..current.clone()
            });
        }
        if forward {
            self.next.clone()
        } else {
            self.previous.clone()
        }
    }
}

impl Queue {
    /// Supply the catalog detail Page.extra when it is available. Ignore
    /// late supplements for a different video.
    pub fn context(&mut self, extra: &Value) {
        let Some(target) = &mut self.playing else {
            return;
        };
        let detail = &extra["detail"];
        if !detail.is_object()
            || extra["videoId"] != target.video_id
            || extra["partId"].is_string() && extra["partId"] != target.part_id
        {
            return;
        }
        let related = if extra["settings"]["showRelated"] == false {
            &Value::Null
        } else {
            &extra["related"]
        };
        self.context = Context::new(target, detail, related);
        if self
            .context
            .parts
            .iter()
            .any(|part| part["id"] == target.part_id)
            && let Ok(updated) = list::resolve(target.clone(), detail, Some(&target.part_id))
            && same(&updated, target)
            && updated != *target
        {
            *target = updated;
            let updated_item = target.clone();
            if self.queue_enabled()
                && let Some(entry) = self.list.items.iter_mut().find(|v| same(v, &updated_item))
            {
                *entry = updated_item;
                self.changed();
            }
        }
        self.dirty = true;
    }
}
