use super::{Item, Value, list::Delta, store::Command};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct View {
    pub ready: bool,
    pub save_ready: bool,
    pub updating: bool,
    pub enabled: bool,
    pub mode: String,
    pub mode_label: String,
    pub auto: bool,
    pub restore: bool,
    pub current: Option<usize>,
    pub dormant: Option<usize>,
    pub can_next: bool,
    pub can_prev: bool,
    pub playing: Option<Item>,
    pub live: bool,
    pub session: u64,
    pub finished: Option<u64>,
    pub loading: bool,
    pub saving: bool,
    #[cfg(test)]
    pub history_size: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct LookupPlan {
    pub id: u64,
    pub video_id: String,
    pub timeout_ms: u64,
}

#[derive(Deserialize)]
pub(super) struct CountdownPlan {
    pub id: u64,
    pub target: Item,
    pub seconds: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SavePlan {
    pub id: u64,
    pub delay_ms: u64,
}

#[derive(Deserialize)]
pub(super) struct Selection {
    pub entry: Item,
    pub start: u64,
}

#[derive(Deserialize)]
pub(super) struct Range {
    pub a: Option<u64>,
    pub b: Option<u64>,
    pub jump: bool,
}

#[derive(Deserialize)]
pub(super) struct Failure {
    pub message: String,
    pub index: Option<usize>,
    pub patch: Option<Value>,
    pub entry: Option<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Timer {
    pub seconds: Option<u64>,
    pub stop_at: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Effects {
    pub store: Vec<Command>,
    pub reset: bool,
    pub play: Option<Selection>,
    pub error: Option<Failure>,
    pub range: Option<Range>,
    pub bookmarks: Option<Vec<Value>>,
    #[serde(rename = "loop")]
    pub loop_seek: bool,
    pub timer: Option<Timer>,
    pub stopped: bool,
    pub pause: bool,
}

#[derive(Deserialize)]
pub(super) struct Projection {
    #[serde(rename = "settingsRevision")]
    pub settings_revision: u64,
    pub view: View,
    pub changes: Vec<Delta>,
    pub controller: Value,
    pub keep: Vec<String>,
    pub lookup: Option<LookupPlan>,
    pub countdown: Option<CountdownPlan>,
    pub save: Option<SavePlan>,
    pub effects: Effects,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Reply {
    Invalid { invalid: String },
    Applied(Box<Projection>),
}
