//! Scalar bindings for the write journal. The VM owns changes and rollback.
//! Native code can only edit known columns on a matching projection.
use super::reactions::Phase;
use super::*;
use crate::bindings::Program;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
enum Column {
    Following,
    IsFollowing,
    Fans,
    Liked,
    Likes,
    Coined,
    Coins,
    Favorited,
    Favorites,
    Favorite,
    Later,
    WatchLater,
    Dirty,
    Status,
}
use Column::*;
impl Column {
    fn name(self) -> &'static str {
        match self {
            Following => "following",
            IsFollowing => "isFollowing",
            Fans => "fans",
            Liked => "liked",
            Likes => "like",
            Coined => "coined",
            Coins => "coin",
            Favorited => "favorited",
            Favorites => "favorite",
            Favorite => "favorite",
            Later | WatchLater => "watchLater",
            Dirty => "_relationDirty",
            Status => "followStatus",
        }
    }
    fn count(self) -> bool {
        matches!(self, Fans | Likes | Coined | Coins | Favorites | Status)
    }
    fn native(self, v: Value) -> Option<Value> {
        if v.is_null() {
            return Some(v);
        }
        if self.count() {
            return v.as_str()?.parse::<u64>().ok().map(Value::from);
        }
        v.as_bool().map(Value::from)
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Scope {
    Detail,
    Profile,
    Room,
    Article,
    Series,
    Item,
    Subscription,
}
impl Scope {
    fn columns(self) -> &'static [Column] {
        match self {
            Self::Detail => &[
                Following, Liked, Likes, Coined, Coins, Favorited, Favorites, Favorite, Later,
                WatchLater, Dirty,
            ],
            Self::Profile => &[Following, Fans],
            Self::Room | Self::Article => &[Following],
            Self::Series => &[Following, Status],
            Self::Item => &[Following, IsFollowing],
            Self::Subscription => &[Status],
        }
    }
    fn path(self, c: Column) -> &'static str {
        match self {
            Self::Detail => match c {
                Likes | Coins | Favorites => "/detail/stats",
                Dirty | Favorite | Later => "",
                _ => "/detail/relation",
            },
            Self::Series => "/detail/pgc",
            Self::Profile => "/profile",
            Self::Room => "/room",
            Self::Article => "/article",
            Self::Item | Self::Subscription => "",
        }
    }
}

type Columns = BTreeMap<Column, Value>;
#[derive(Serialize)]
struct Row {
    key: String,
    scope: Scope,
    cells: Columns,
}
#[derive(Deserialize)]
struct Edits {
    key: String,
    set: Columns,
    unset: Vec<Column>,
}
struct Target<'a> {
    key: String,
    scope: Scope,
    node: &'a mut Value,
}
impl Target<'_> {
    fn read(&self) -> Row {
        let mut cells = BTreeMap::new();
        for &c in self.scope.columns() {
            let Some(v) = self
                .node
                .pointer(self.scope.path(c))
                .and_then(|v| v.get(c.name()))
            else {
                continue;
            };
            if v.is_null() || v.is_boolean() {
                cells.insert(c, v.clone());
            } else if c.count()
                && let Ok(n) = writes::decimal(v).parse::<u64>()
            {
                cells.insert(c, json!(n.to_string()));
            }
        }
        Row {
            key: self.key.clone(),
            scope: self.scope,
            cells,
        }
    }
    fn apply(&mut self, change: Edits) {
        for column in change.unset {
            if let Some(data) = self
                .node
                .pointer_mut(self.scope.path(column))
                .and_then(Value::as_object_mut)
            {
                data.remove(column.name());
            }
        }
        for (column, value) in change.set {
            let mut dest = &mut *self.node;
            for field in self.scope.path(column).split('/').skip(1) {
                if !dest.is_null() && !dest.is_object() {
                    break;
                }
                dest = &mut dest[field];
            }
            if dest.is_null() || dest.is_object() {
                dest[column.name()] = value;
            }
        }
    }
}

pub(super) struct Projection<'a> {
    pub phase: Phase,
    pub field: &'a str,
    pub entity: &'a str,
    pub value: Value,
    pub select_like: bool,
}
impl Projection<'_> {
    fn flush(&self, vm: &Program, targets: &mut [Target<'_>]) -> Result<bool> {
        let (id, phase) = match self.phase {
            Phase::Confirmed => (0, "confirmed"),
            Phase::Begin(id) => (id, "begin"),
            Phase::Rollback(id) => (id, "rollback"),
        };
        let mut changed = false;
        for group in targets.chunks_mut(64) {
            let input = group.iter().map(Target::read).collect::<Vec<_>>();
            let output:Vec<Option<Edits>>=vm.writes(&json!({"op":"relation","id":id,"phase":phase,
                "field":self.field,"entity":self.entity,"value":self.value,"selectLike":self.select_like,"rows":input}))?;
            anyhow::ensure!(group.len() == output.len());
            for (target, result) in group.iter_mut().zip(output) {
                let Some(mut edit) = result else { continue };
                let allowed = target.scope.columns();
                anyhow::ensure!(
                    edit.key == target.key
                        && edit
                            .unset
                            .iter()
                            .chain(edit.set.keys())
                            .all(|c| allowed.contains(c))
                );
                for (col, v) in &mut edit.set {
                    *v = col
                        .native(v.take())
                        .ok_or_else(|| anyhow::anyhow!("invalid relation projection"))?;
                }
                target.apply(edit);
                changed = true;
            }
        }
        Ok(changed)
    }
    pub fn page(&self, vm: &Program, page: &mut Page) -> Result<bool> {
        let id = page.projection.0;
        let extra = &mut page.extra;
        let matches = |v: &Value| !self.entity.is_empty() && writes::decimal(v) == self.entity;
        let mut changed = false;
        let detail = extra["detail"].is_object();
        let scopes: &[_] = match self.field {
            "following" => &[
                (Scope::Detail, "/detail/authorId"),
                (Scope::Profile, "/profile/mid"),
                (Scope::Room, "/room/uid"),
                (Scope::Article, "/article/authorMid"),
            ],
            "season" | "status" => &[(Scope::Series, "/detail/pgc/seasonId")],
            _ => &[(Scope::Detail, "/detail/bvid")],
        };
        for &(scope, path) in scopes {
            let eligible = if self.field == "following" || matches!(scope, Scope::Series) {
                extra.pointer(path).is_some_and(matches)
            } else {
                detail
                    && (self.entity.is_empty()
                        || extra.pointer(path).is_some_and(matches)
                        || matches(&extra["videoId"]))
            };
            if eligible {
                changed |= self.flush(
                    vm,
                    &mut [Target {
                        key: id.to_string(),
                        scope,
                        node: extra,
                    }],
                )?;
            }
        }
        let (scope, identity) = match self.field {
            "following" => (Scope::Item, "mid"),
            "status" if !detail => (Scope::Subscription, "seasonId"),
            _ => return Ok(changed),
        };
        if let Some(items) = extra.get_mut("items").and_then(Value::as_array_mut) {
            let mut hits = items
                .iter_mut()
                .filter(|item| matches(&item[identity]))
                .enumerate()
                .map(|(n, node)| Target {
                    key: format!("{id}/{n}"),
                    node,
                    scope,
                })
                .collect::<Vec<_>>();
            changed |= self.flush(vm, &mut hits)?;
        }
        Ok(changed)
    }
}

pub(super) fn confirm(vm: &Program, page: &mut Page, method: &str, args: &Value) -> Result<bool> {
    #[derive(Deserialize)]
    struct Change {
        field: String,
        value: Value,
        #[serde(default, rename = "selectLike")]
        select_like: bool,
    }
    let patch: Option<Change> = vm.writes(&json!({
        "op":"detailReceipt","method":method,"action":s(&args["action"]),
        "selectLike":args["selectLike"]==true,"multiply":writes::decimal(&args["multiply"]),
        "follow":args["follow"]==true,"status":args["status"].as_u64().map(|v|v.to_string()),
    }))?;
    let Some(change) = patch else {
        return Ok(false);
    };
    let identity = match change.field.as_str() {
        "season" | "status" => writes::decimal(&args["seasonId"]),
        "video" | "coin" | "triple" | "later" => s(&args["videoId"]).to_owned(),
        _ => anyhow::bail!("invalid relation target"),
    };
    Projection {
        phase: Phase::Confirmed,
        field: &change.field,
        entity: &identity,
        value: change.value,
        select_like: change.select_like,
    }
    .page(vm, page)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follow_journal_rolls_back_only_touched_instances_and_live_fields() {
        let vm = crate::script::Script::new().unwrap().program();
        let mid = "9007199254740993";
        let begin:Value=vm.writes(&json!({"op":"begin","method":"video.interact","route":"space","mid":mid,"action":"follow","tab":""})).unwrap();
        let id = begin["id"].as_u64().unwrap();
        let mut page = Page {
            extra: json!({"profile":{"mid":mid,"following":false,"fans":9007199254740993u64},
           "items":(0..132).map(|i|json!({"mid":if i==131{"9007199254740992"}else{mid},"following":i==4})).collect::<Vec<_>>() }),
            ..Page::default()
        };
        let mut cache = Page {
            extra: json!({"profile":{"mid":mid,"following":true,"fans":4}}),
            ..Page::default()
        };
        let stage = Projection {
            phase: Phase::Begin(id),
            field: "following",
            entity: mid,
            value: json!(true),
            select_like: false,
        };
        assert!(stage.page(&vm, &mut page).unwrap());
        assert!(!stage.page(&vm, &mut cache).unwrap());
        assert_eq!(page.extra["profile"]["fans"], 9007199254740994u64);
        assert_eq!(page.extra["items"][130]["following"], true);
        assert_eq!(page.extra["items"][131]["following"], false);
        vm.writes::<Value>(
            &json!({"op":"finish","id":id,"success":false,"view":{"current":false}}),
        )
        .unwrap();
        page.extra["profile"]["fans"] = json!(56);
        let undo = Projection {
            phase: Phase::Rollback(id),
            value: json!(false),
            ..stage
        };
        assert!(undo.page(&vm, &mut page).unwrap());
        assert!(!undo.page(&vm, &mut cache).unwrap());
        assert_eq!(page.extra["profile"]["fans"], 56);
        assert_eq!(page.extra["profile"]["following"], false);
        assert_eq!(page.extra["items"][130]["following"], false);
        assert_eq!(page.extra["items"][4]["following"], true);
        assert_eq!(cache.extra["profile"]["following"], true);
    }

    #[test]
    fn detail_receipts_preserve_unrelated_media_and_do_not_count_existing_likes() {
        let vm = crate::script::Script::new().unwrap().program();
        let mut page = Page {
            extra: json!({"detail":{"bvid":"BVkey","stats":{"like":42,"coin":7,"favorite":1},"relation":{"coined":1,"liked":true}}}),
            ..Page::default()
        };
        let triple = |page: &mut Page, id: &str| {
            confirm(
                &vm,
                page,
                "video.interact",
                &json!({"action":"triple","videoId":id}),
            )
            .unwrap()
        };
        triple(&mut page, "BVother");
        assert_eq!(page.extra["detail"]["stats"]["coin"], 7);
        triple(&mut page, "BVkey");
        triple(&mut page, "BVkey");
        assert_eq!(
            page.extra["detail"]["stats"],
            json!({"like":42,"coin":8,"favorite":2})
        );
        assert_eq!(page.extra["detail"]["relation"]["coined"], 2);
        assert_eq!(page.extra["favorite"], true);
        assert_eq!(page.extra["_relationDirty"], true);
    }
}
