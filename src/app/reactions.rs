//! Project only matching, mounted reaction fields. The owner journals values
//! per entity and native projection. No entire row, page or rich text crosses.
use super::*;
use crate::model::ProjectionId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy)]
pub(super) enum Phase {
    Begin(u64),
    Rollback(u64),
    Confirmed,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    key: String,
    liked: Option<bool>,
    count: Option<String>,
    has_liked: bool,
    has_count: bool,
    counter: bool,
    button: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

enum Row<'a> {
    Item(&'a mut Value, bool),
    Button(&'a mut Button),
}
impl Row<'_> {
    fn snapshot(&self, key: String) -> State {
        match self {
            Self::Item(v, counter) => State {
                key,
                liked: v["liked"].as_bool(),
                count: v["likeCount"].as_u64().map(|v| v.to_string()),
                has_liked: v.get("liked").is_some(),
                has_count: v.get("likeCount").is_some(),
                counter: *counter,
                button: false,
                label: None,
            },
            Self::Button(b) => {
                let count = b
                    .label
                    .split_once(' ')
                    .and_then(|(_, n)| n.parse::<u64>().ok())
                    .map(|n| n.to_string());
                State {
                    key,
                    liked: Some(b.active),
                    has_liked: true,
                    has_count: count.is_some(),
                    counter: count.is_some(),
                    count,
                    button: true,
                    label: None,
                }
            }
        }
    }
    fn apply(self, state: State) {
        match self {
            Self::Item(v, counter) => {
                let Some(obj) = v.as_object_mut() else {
                    return;
                };
                if state.has_liked {
                    obj.insert("liked".into(), json!(state.liked));
                } else {
                    obj.remove("liked");
                }
                if counter {
                    if state.has_count {
                        obj.insert(
                            "likeCount".into(),
                            json!(state.count.and_then(|n| n.parse::<u64>().ok())),
                        );
                    } else {
                        obj.remove("likeCount");
                    }
                }
            }
            Self::Button(b) => {
                if let Some(label) = state.label {
                    b.label = label;
                }
                b.active = state.liked.unwrap_or_default();
                match &mut b.action {
                    Action::Run("comments.like", p) => p["liked"] = json!(!b.active),
                    Action::Run("dynamic.like", p) => p["like"] = json!(!b.active),
                    _ => {}
                }
            }
        }
    }
}

struct Visit<'a, F> {
    dynamic: bool,
    entity: &'a str,
    f: F,
}
impl<F: FnMut(String, Row<'_>)> Visit<'_, F> {
    fn matching(&self, id: &Value) -> bool {
        id.as_str().is_some_and(|v| v == self.entity)
            || id
                .as_u64()
                .is_some_and(|n| Some(n) == self.entity.parse::<u64>().ok())
    }
    fn item(&mut self, v: &mut Value, key: &str, counter: bool) {
        if self.matching(&v[if self.dynamic { "id" } else { "rpid" }]) {
            (self.f)(key.to_owned(), Row::Item(v, counter));
        }
    }
    fn comment(&mut self, v: &mut Value, key: &str) {
        self.item(v, key, true);
        if let Some(preview) = v.get_mut("repliesPreview").and_then(Value::as_array_mut) {
            for reply in preview {
                self.item(reply, &format!("{key}/preview"), true);
            }
        }
    }
    fn comments(&mut self, list: &mut Value, projection: ProjectionId) {
        for part in ["root", "pinned"] {
            if let Some(v) = list.get_mut(part) {
                self.comment(v, &format!("{}/{part}", projection.0));
            }
        }
        if let Some(items) = list.get_mut("items").and_then(Value::as_array_mut) {
            let key = format!("{}/items", projection.0);
            for item in items {
                self.comment(item, &key);
            }
        }
    }
    fn page(&mut self, page: &mut Page) {
        let id = page.projection.0;
        if self.dynamic {
            for part in ["dynamics", "items"] {
                if let Some(items) = page.extra.get_mut(part).and_then(Value::as_array_mut) {
                    let key = format!("{id}/{part}");
                    for item in items {
                        self.item(item, &key, true);
                    }
                }
            }
            if let Some(article) = page.extra.get_mut("article") {
                self.item(article, &format!("{id}/article"), true);
            }
        } else {
            if let Some(comments) = page.extra.get_mut("comments") {
                self.comments(comments, page.projection);
            }
            if let Some(items) = page.extra.get_mut("items").and_then(Value::as_array_mut) {
                let key = format!("{id}/message");
                for item in items {
                    if let Some(target) = item.get_mut("target") {
                        self.item(target, &key, false);
                    }
                }
            }
        }
        for block in &mut page.blocks {
            let (Block::Buttons(buttons) | Block::Row { buttons, .. }) = block else {
                continue;
            };
            for b in buttons {
                let hit = match &b.action {
                    Action::Run("comments.like", p) if !self.dynamic => self.matching(&p["rpid"]),
                    Action::Run("dynamic.like", p) if self.dynamic => {
                        self.matching(&p["dynamicId"])
                    }
                    _ => false,
                };
                if hit {
                    (self.f)(format!("{id}/button"), Row::Button(b));
                }
            }
        }
    }
    fn all(&mut self, app: &mut App) {
        if !self.dynamic {
            if let Some(thread) = &mut app.discussion.thread {
                self.comment(
                    &mut thread.original,
                    &format!("{}/original", thread.projection.0),
                );
                self.comments(&mut thread.page, thread.projection);
            }
            if let Some(focus) = &mut app.discussion.focused {
                if let Some(root) = focus.root.as_mut() {
                    self.comment(root, &format!("{}/focus", focus.projection.0));
                }
                for r in &mut focus.replies {
                    self.comment(r, &format!("{}/reply", focus.projection.0));
                }
            }
        }
        self.page(app.screen.edit());
        if self.dynamic {
            for (p, _) in app.following.tabs.values_mut() {
                self.page(std::rc::Rc::make_mut(p));
            }
        }
        for screen in app.retained_pages.values_mut() {
            self.page(screen.edit());
        }
        app.tab_cache.for_each_page_mut(|page| self.page(page));
    }
}

impl App {
    pub(super) fn project_reactions(
        &mut self,
        phase: Phase,
        dynamic: bool,
        entity: &str,
        value: bool,
    ) -> bool {
        let (id, phase) = match phase {
            Phase::Begin(id) => (id, "begin"),
            Phase::Rollback(id) => (id, "rollback"),
            Phase::Confirmed => (0, "confirmed"),
        };
        let mut batch = Vec::new();
        let mut occurrences = std::collections::HashMap::new();
        Visit {
            dynamic,
            entity,
            f: |key: String, row: Row<'_>| {
                let n = occurrences.entry(key.clone()).or_insert(0usize);
                batch.push(row.snapshot(format!("{key}/{n}")));
                *n += 1;
            },
        }
        .all(self);
        if batch.is_empty() {
            return false;
        }
        let program = self.scene.script.program();
        let mut result = Vec::with_capacity(batch.len());
        for rows in batch.chunks(64) {
            let request = json!({"op":"reaction","phase":phase,"id":id,"entity":entity,
                "field": if dynamic {"dynamic"} else {"comment"},"value":value,"rows":rows});
            match program.writes::<Vec<Option<State>>>(&request) {
                Ok(v)
                    if v.len() == rows.len()
                        && rows
                            .iter()
                            .zip(&v)
                            .all(|(a, b)| b.as_ref().is_none_or(|b| a.key == b.key)) =>
                {
                    result.extend(v)
                }
                _ => return false,
            }
        }
        // Both passes execute synchronously on the view owner. The VM has no
        // reference to the native store and cannot replace a row between them.
        let mut states = result.into_iter();
        Visit {
            dynamic,
            entity,
            f: |_, row: Row<'_>| {
                if let Some(Some(state)) = states.next() {
                    row.apply(state);
                }
            },
        }
        .all(self);
        true
    }
}
