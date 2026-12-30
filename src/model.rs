//! UI data shared by the LIM pages. Each screen owns its navigation parameters.
use miaobb_native_host::NativeHost;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Route {
    pub name: &'static str,
    pub params: Value,
}
impl Route {
    pub fn new(name: &'static str, params: Value) -> Self {
        Self { name, params }
    }
    pub fn root(name: &'static str) -> Self {
        Self::new(name, Value::Null)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Go(Route),      // push new screen
    Replace(Route), // change tab/page in place
    Back,
    Refresh,
    Play {
        video_id: String,
        part_id: String,
        title: String,
        cover: String,
        start_ms: u64,
    },
    Live {
        room_id: u64,
        title: String,
        cover: String,
    },
    Run(&'static str, Value), // current module's run() method, then reload
    Menu(Vec<Button>),
    Confirm(String, Box<Action>),
    Input {
        label: String,
        initial: String,
        submit: Box<Action>,
    }, // replaces every literal "$input" in params/payload with entered text
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Button {
    pub label: String,
    pub action: Action,
    pub active: bool,
}
impl Button {
    pub fn new(label: impl Into<String>, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
            active: false,
        }
    }
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
}
// Stable over a cache move or COW clone. A replacement receives a new
// identity even when every visible field has the same value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ProjectionId(pub u64);
impl Default for ProjectionId {
    fn default() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}
// Native login resources stay off the VM boundary. They are bound to the
// generation that supplied them, including after a cached screen is restored.
#[derive(Clone, Default)]
pub(crate) struct AccountResources {
    pub generation: Option<u64>,
    pub qr: Option<String>,
}
impl std::fmt::Debug for AccountResources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountResources")
            .field("generation", &self.generation)
            .field("has_image", &self.qr.is_some())
            .finish()
    }
}
#[derive(Clone, Debug)]
pub(crate) struct LoadIssue {
    pub label: String,
    pub detail: String,
}
#[derive(Clone, Debug)]
pub(crate) struct SearchLink {
    pub target: Option<(String, Action)>,
    pub keyword: Value,
}
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub(crate) account: AccountResources,
    pub(crate) folders: Box<crate::library::Folders>,
    pub(crate) calendar: Vec<crate::library::ScheduleSlot>,
    pub(crate) activity: Vec<crate::library::ActivityBinding>,
    // Ordered with the owner's visible post projection. No mutable post state.
    pub(crate) messages: Vec<crate::library::MessageBinding>,
    pub(crate) posts: Vec<crate::bindings::view::PostBinding>,
    pub(crate) projection: ProjectionId,
    pub title: String,
    // A native cover lease and playback target, never a second page widget.
    pub(crate) poster: Option<Card>,
    // None while the first result is outstanding. An empty batch is a real response.
    pub(crate) clips: Option<Vec<Card>>,
    pub(crate) issues: Vec<LoadIssue>,
    pub(crate) link: Option<Box<SearchLink>>,
    pub(crate) failure: Option<String>,
    pub next: Option<Route>, // Next page for infinite scrolling, including the server cursor.
    pub extra: Value,        // Screen-specific metadata, e.g. detail, related, comments.
    pub refresh_ms: Option<u64>, // auto-refresh while visible
}
impl Page {
    pub(crate) fn cards(&self) -> &[Card] {
        self.clips.as_deref().unwrap_or_default()
    }
    pub(crate) fn has_projection(&self) -> bool {
        self.poster.is_some()
            || self.clips.is_some()
            || self.link.is_some()
            || !self.issues.is_empty()
            || !self.folders.nodes.is_empty()
            || !self.folders.videos.is_empty()
            || !self.calendar.is_empty()
            || !self.activity.is_empty()
            || !self.messages.is_empty()
            || !self.posts.is_empty()
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Section(String),
    Text(String),
    Buttons(Vec<Button>), // horizontal chips, wraps
    Row {
        title: String,
        meta: String,
        image: String,
        action: Action,
        buttons: Vec<Button>,
    },
    Empty(String),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub title: String,
    pub meta: String,
    pub cover: String, // URL
    pub badge: String,
    pub action: Action,
}

pub type Host = std::sync::Arc<NativeHost>;
pub type Result<T> = std::result::Result<T, String>;
pub async fn call(host: &Host, method: &str, payload: Value) -> Result<Value> {
    host.dispatch(method, payload)
        .await
        .map_err(|e| e.to_string())
}
