//! Read-only drawing projection. All indices, selection and mutations come
//! from the same VM event that produced the media and persistence commands.
use super::{Action, Item, Result, context::Covers};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub(super) enum Delta {
    Replace { items: Vec<Item> },
    Put { index: usize, item: Item },
    Move { from: usize, to: usize },
    Remove { index: usize },
}

#[derive(Default)]
pub(super) struct Rows {
    pub items: Vec<Item>,
    pub current: Option<usize>,
}
impl Rows {
    pub fn apply(
        &mut self,
        changes: Vec<Delta>,
        current: Option<usize>,
        covers: &Covers,
    ) -> Result<()> {
        for change in changes {
            match change {
                Delta::Replace { mut items } => {
                    for item in &mut items {
                        covers.expand(item);
                    }
                    self.items = items;
                }
                Delta::Put { index, mut item } if index <= self.items.len() => {
                    covers.expand(&mut item);
                    if index == self.items.len() {
                        self.items.push(item);
                    } else {
                        self.items[index] = item;
                    }
                }
                Delta::Move { from, to } if from < self.items.len() && to < self.items.len() => {
                    let entry = self.items.remove(from);
                    self.items.insert(to, entry);
                }
                Delta::Remove { index } if index < self.items.len() => {
                    self.items.remove(index);
                }
                _ => return Err("队列位置无效".into()),
            }
        }
        if current.is_some_and(|i| i >= self.items.len()) {
            return Err("队列游标无效".into());
        }
        self.current = current;
        Ok(())
    }
}

pub(super) fn play(item: &Item, start_ms: u64) -> Action {
    Action::Play {
        video_id: item.video_id.clone(),
        part_id: item.part_id.clone(),
        title: item.title.clone(),
        cover: item.cover_id.clone().unwrap_or_default(),
        start_ms,
    }
}
pub(super) fn same(a: &Item, b: &Item) -> bool {
    a.video_id == b.video_id && a.part_id == b.part_id
}
