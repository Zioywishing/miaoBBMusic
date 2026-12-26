use super::{Action, Item, Result, Value};
use miaobb_native_core::infrastructure::storage::sqlite::{MAX_SAVED_QUEUE_ITEMS, SavedQueueState};
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Order,
    Loop,
    Single,
    Shuffle,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "order" => Some(Self::Order),
            "loop" => Some(Self::Loop),
            "single" => Some(Self::Single),
            "shuffle" => Some(Self::Shuffle),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Order => "order",
            Self::Loop => "loop",
            Self::Single => "single",
            Self::Shuffle => "shuffle",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Order => "顺序播放",
            Self::Loop => "列表循环",
            Self::Single => "单曲循环",
            Self::Shuffle => "随机播放",
        }
    }

    pub fn cycle(self) -> Self {
        match self {
            Self::Order => Self::Loop,
            Self::Loop => Self::Single,
            Self::Single => Self::Shuffle,
            Self::Shuffle => Self::Order,
        }
    }
}

pub(super) fn id(value: &Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        let s = s.trim();
        return (!s.is_empty() && s != "0").then(|| s.to_owned());
    }
    value.as_u64().filter(|v| *v != 0).map(|v| v.to_string())
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub(super) fn item(value: &Value) -> Option<Item> {
    let video_id = text(&value["videoId"])?;
    Some(Item {
        part_id: id(&value["partId"]).unwrap_or_default(),
        title: text(&value["title"]).unwrap_or_else(|| video_id.clone()),
        author_name: text(&value["authorName"])
            .or_else(|| text(&value["creator"]))
            .unwrap_or_default(),
        author_id: id(&value["authorId"]),
        cover_id: text(&value["coverId"]).or_else(|| text(&value["coverResourceId"])),
        duration_ms: value["durationMs"].as_u64().unwrap_or_default(),
        video_id,
    })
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

pub(super) fn resolve(mut target: Item, detail: &Value, resume_part: Option<&str>) -> Result<Item> {
    let parts = detail["parts"].as_array().ok_or("没有可播放的分 P")?;
    let part = resume_part
        .and_then(|cid| parts.iter().find(|p| p["id"] == cid))
        .or_else(|| parts.first())
        .ok_or("没有可播放的分 P")?;
    target.part_id = id(&part["id"]).ok_or("分 P 编号无效")?;
    if target.title == target.video_id || target.title.is_empty() {
        target.title = text(&detail["title"]).unwrap_or(target.title);
    }
    if let Some(ep) = id(&detail["pgc"]["epId"]) {
        target.video_id = format!("ep{ep}");
    } else if target.video_id.starts_with("av") {
        target.video_id = text(&detail["bvid"]).unwrap_or(target.video_id);
    }
    if target.author_name.is_empty() {
        target.author_name = text(&detail["creator"]).unwrap_or_default();
    }
    target.author_id = target.author_id.or_else(|| id(&detail["authorId"]));
    target.cover_id = target.cover_id.or_else(|| text(&detail["coverResourceId"]));
    target.duration_ms = part["durationMs"]
        .as_u64()
        .filter(|&d| d > 0)
        .unwrap_or(target.duration_ms);
    Ok(target)
}

pub(super) fn same(a: &Item, b: &Item) -> bool {
    a.video_id == b.video_id && a.part_id == b.part_id
}

#[derive(Default)]
pub(super) struct List {
    pub items: Vec<Item>,
    pub current: Option<usize>,
}

impl List {
    pub fn restored(saved: SavedQueueState) -> Self {
        let mut items = saved.items;
        items.truncate(MAX_SAVED_QUEUE_ITEMS);
        let current = usize::try_from(saved.current_index)
            .ok()
            .zip(items.len().checked_sub(1))
            .map(|(i, last)| i.min(last));
        Self { items, current }
    }

    pub fn snapshot(&self, mode: Mode) -> SavedQueueState {
        let len = self.items.len().min(MAX_SAVED_QUEUE_ITEMS);
        SavedQueueState {
            items: self.items[..len].to_vec(),
            current_index: self.current.map_or(-1, |i| i as i32).min(len as i32 - 1),
            play_mode: mode.name().into(),
        }
    }

    // A tile may not have a CID until it is selected. Never collapse two
    // different known parts of the same BV into one entry.
    pub fn upsert(&mut self, incoming: Item) -> usize {
        let existing = self
            .items
            .iter()
            .position(|v| same(v, &incoming))
            .or_else(|| {
                self.items.iter().position(|v| {
                    v.video_id == incoming.video_id
                        && (v.part_id.is_empty() || incoming.part_id.is_empty())
                })
            });
        if let Some(index) = existing {
            let old = &mut self.items[index];
            if !incoming.part_id.is_empty() {
                old.part_id = incoming.part_id;
            }
            if !incoming.title.is_empty() && incoming.title != incoming.video_id {
                old.title = incoming.title;
            }
            if !incoming.author_name.is_empty() {
                old.author_name = incoming.author_name;
            }
            if incoming.author_id.is_some() {
                old.author_id = incoming.author_id;
            }
            if incoming.cover_id.is_some() {
                old.cover_id = incoming.cover_id;
            }
            if incoming.duration_ms > 0 {
                old.duration_ms = incoming.duration_ms;
            }
            index
        } else {
            self.items.push(incoming);
            self.items.len() - 1
        }
    }

    pub fn insert_next(&mut self, incoming: Item) {
        let index = self.upsert(incoming);
        if self.current != Some(index) {
            let next = self
                .current
                .map_or(0, |i| if index < i { i } else { i + 1 });
            self.move_item(index, next);
        }
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from == to {
            return;
        }
        let value = self.items.remove(from);
        self.items.insert(to, value);
        self.current = self.current.map(|i| match i {
            _ if i == from => to,
            _ if from < i && i <= to => i - 1,
            _ if to <= i && i < from => i + 1,
            _ => i,
        });
    }

    pub fn remove(&mut self, index: usize) {
        self.items.remove(index);
        self.current = self
            .current
            .zip(self.items.len().checked_sub(1))
            .map(|(i, last)| if index < i { i - 1 } else { i.min(last) });
    }

    pub fn can_step(&self, mode: Mode, forward: bool) -> bool {
        !self.items.is_empty()
            && (mode != Mode::Order
                || if forward {
                    self.current.is_none_or(|i| i + 1 < self.items.len())
                } else {
                    self.current.is_some_and(|i| i > 0)
                })
    }

    pub fn step(&self, mode: Mode, forward: bool) -> Option<usize> {
        if !self.can_step(mode, forward) {
            return None;
        }
        let len = self.items.len();
        let Some(i) = self.current else {
            return Some(if forward { 0 } else { len - 1 });
        };
        if mode == Mode::Shuffle && len > 1 {
            // Map a random choice from n-1 slots around the current item.
            let pick = RandomState::new().hash_one(i) as usize % (len - 1);
            Some(if pick >= i { pick + 1 } else { pick })
        } else if forward {
            Some((i + 1) % len)
        } else {
            Some(i.checked_sub(1).unwrap_or(len - 1))
        }
    }
}
