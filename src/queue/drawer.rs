use super::{Action, Queue, Value, json};

/// Immutable host facts. Identity-bearing row actions are made only for a
/// mounted row, using the exact projection consulted to draw it.
pub(crate) struct QueuePanel {
    pub extra: Value,
    pub session: u64,
    pub playing: bool,
    pub live: bool,
    pub updating: bool,
    pub resolving: bool,
    pub error: Option<(String, Action)>,
    pub saving: bool,
    pub loading: bool,
    pub bookmark_error: Option<(String, Action)>,
}
impl QueuePanel {
    pub fn action(&self, op: &'static str) -> Action {
        Action::Run(op, json!({"session":self.session}))
    }
    pub fn row(&self, method: &'static str, index: usize) -> Action {
        let Some(row) = self.extra["items"].get(index) else {
            return Action::None;
        };
        Action::Run(
            method,
            json!({"index":index,"videoId":row["videoId"],"partId":row["partId"]}),
        )
    }
}

impl Queue {
    pub(super) fn row_action(&self, method: &'static str, index: usize) -> Action {
        let row = &self.list.items[index];
        Action::Run(
            method,
            json!({"index":index,"videoId":row.video_id,"partId":row.part_id}),
        )
    }

    /// Light-weight overlay fields for route.params.playerUi. Rendering a
    /// playback frame never needs to materialize the entire drawer.
    pub fn player_ui(&self) -> Value {
        let dormant = self.dormant_entry();
        let current = self.view.playing.as_ref().or(dormant);
        json!({
            "canPrev": self.can_prev(), "canNext": self.can_next(),
            "authorName": current.map(|v| &v.author_name),
            "dormant": dormant.is_some(),
            "loopA": self.practice.a, "loopB": self.practice.b,
            "loopCount": self.practice.count.get(),
            "autoNextTarget": self.countdown.as_ref().map(|v| &v.target),
            "autoNextSeconds": self.countdown.as_ref().map(|v| v.seconds)
        })
    }

    /// Drawer and diagnostic snapshot. Inline reading uses the borrowed projection.
    pub fn extra(&self) -> Value {
        let prefs = &self.view;
        let enabled = prefs.enabled;
        let mut data = self.player_ui();
        data["enabled"] = json!(enabled);
        data["ready"] = json!(self.view.ready);
        data["items"] = if enabled {
            json!(self.list.items)
        } else {
            json!([])
        };
        data["currentItem"] = if enabled {
            json!(self.list.current.map(|i| &self.list.items[i]))
        } else {
            json!(self.view.playing)
        };
        data["currentIndex"] = if enabled {
            json!(self.list.current.map_or(-1, |i| i as i64))
        } else {
            json!(-1)
        };
        data["playMode"] = json!(prefs.mode);
        data["autoNext"] = json!(prefs.auto);
        data["restoreQueueOnLaunch"] = json!(enabled && prefs.restore);
        data["bookmarks"] = json!(self.practice.bookmarks);
        data
    }

    pub(crate) fn panel(&self) -> QueuePanel {
        QueuePanel {
            extra: self.extra(),
            session: self.view.session,
            playing: self.view.playing.is_some(),
            live: self.view.live,
            updating: self.view.updating,
            resolving: self.lookup.is_some(),
            error: self.error.clone(),
            saving: self.practice.saving,
            loading: self.practice.loading,
            bookmark_error: self.practice.error.clone(),
        }
    }
}
