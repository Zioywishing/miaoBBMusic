use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Service {
    Post,
    Batch,
    Download,
    Danmaku,
    Chat,
    Library,
    Catalog,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum Begin {
    Busy,
    Duplicate,
    Submit {
        id: u64,
        service: Service,
        patch: Option<Patch>,
    },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Receipt {
    pub accepted: bool,
    pub message: Option<String>,
    pub update: Option<Update>,
    pub failure: Option<Failure>,
    pub follow: Option<bool>,
    #[serde(default)]
    pub expire: bool,
    #[serde(default)]
    pub clear_following: bool,
    #[serde(default)]
    pub clear_images: bool,
    #[serde(default)]
    pub undo_block: bool,
    #[serde(default)]
    pub dynamic: bool,
    pub rollback: Option<Patch>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Field {
    Comment,
    Dynamic,
    Following,
    Video,
    Season,
    Status,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Patch {
    pub field: Field,
    pub id: String,
    pub value: Value,
    pub previous_status: Option<u64>,
    pub previous_follow: Option<bool>,
}
pub(super) fn decimal(v: &Value) -> String {
    v.as_u64()
        .map(|n| n.to_string())
        .unwrap_or_else(|| s(v).to_owned())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Failure {
    Rollback,
    Draft,
    Notify,
    Retry,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Update {
    Retain,
    Reload,
    Comments,
    CommentLike,
    Detail,
    Pgc,
    LaterAdd,
    LaterDelete,
    LaterRemove,
    History,
    Local,
    Cloud,
    Search,
    Block,
    Close,
    Chat,
    Logout,
    Back,
    Settings,
    Keyword,
    Import,
}
