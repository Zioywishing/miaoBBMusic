//! LIM player queue. Only the application activates Action::Play and owns
//! the decoder. Restoring a list or editing it never opens a media stream.
mod context;
mod drawer;
mod list;
mod practice;
mod store;
#[cfg(test)]
mod tests;

use crate::model::{Action, Block, Button, Host, Page, Result, call};
use context::Context;
use list::{List, Mode, item, play, same};
use miaobb_native_core::infrastructure::storage::sqlite::SavedQueueItem as Item;
use practice::Practice;
use serde_json::{Value, json};
use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use store::{Event, Progress, Request, Settings, Store};
use tokio::{runtime::Handle, sync::oneshot, task::AbortHandle};

const SAVE_DELAY: Duration = Duration::from_millis(500);
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

// Only a selected entry needs a detail lookup. A large playlist of tiles
// must not fan out into hundreds of network requests.
struct Lookup {
    target: Item,
    queued: bool,
    result: oneshot::Receiver<Result<Value>>,
    task: AbortHandle,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Countdown {
    target: Item,
    started: Instant,
    seconds: u64,
}

pub struct Queue {
    host: Host,
    runtime: Handle,
    wake: crate::wakeup::WakeupHub,
    store: Store,
    list: List,
    context: Context,
    settings: Settings,
    stored_mode: Mode,
    updates: VecDeque<Value>,
    ready: bool,
    refresh_at: Instant,
    save_at: Option<Instant>,
    edited: bool,
    dirty: bool,
    error: Option<(String, Action)>,
    lookup: Option<Lookup>,
    action: Option<Action>,
    countdown: Option<Countdown>,
    // The playing item can outlive its row (clear, replace, or remove).
    playing: Option<Item>,
    live: bool,
    finished_at: Option<u64>,
    session: u64,
    practice: Practice,
    history: HashMap<String, Progress>,
    position: Cell<u64>,
    started_at: u64,
}

impl Queue {
    #[cfg(test)]
    pub fn new(host: Host, runtime: Handle) -> Self {
        Self::with_wakeup(host, runtime, crate::wakeup::WakeupHub::new())
    }

    pub(crate) fn with_wakeup(
        host: Host,
        runtime: Handle,
        wake: crate::wakeup::WakeupHub,
    ) -> Self {
        Self {
            store: Store::new(host.clone(), &runtime, wake.clone()),
            host,
            runtime,
            wake,
            list: List::default(),
            context: Context::default(),
            settings: Settings::default(),
            stored_mode: Mode::default(),
            updates: VecDeque::new(),
            ready: false,
            refresh_at: Instant::now() + REFRESH_INTERVAL,
            save_at: None,
            edited: false,
            dirty: false,
            error: None,
            lookup: None,
            action: None,
            countdown: None,
            playing: None,
            live: false,
            finished_at: None,
            session: 0,
            practice: Practice::default(),
            history: HashMap::new(),
            position: Cell::new(0),
            started_at: 0,
        }
    }

    fn prefs(&self) -> Settings {
        self.updates.iter().fold(self.settings, Settings::patch)
    }

    pub(super) fn queue_enabled(&self) -> bool {
        self.prefs().enabled
    }

    fn current_or_first(&self) -> Option<usize> {
        let len = self.list.items.len();
        (len > 0).then(|| self.list.current.filter(|&i| i < len).unwrap_or(0))
    }

    fn dormant_entry(&self) -> Option<&Item> {
        let prefs = self.prefs();
        if self.live || self.playing.is_some() || !prefs.enabled || !prefs.restore {
            return None;
        }
        self.list.items.get(self.current_or_first()?)
    }

    /// A restored mini-player preview never changes the cursor or starts playback.
    pub fn dormant_item(&self) -> Option<Value> {
        let entry = self.dormant_entry()?;
        Some(json!({
            "videoId": entry.video_id, "partId": entry.part_id,
            "authorName": entry.author_name, "title": entry.title,
            "coverId": entry.cover_id, "durationMs": entry.duration_ms,
        }))
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.edited = true;
        self.save_at = Some(Instant::now() + SAVE_DELAY);
    }

    fn persist(&mut self) {
        let prefs = self.prefs();
        if self.save_at.take().is_some() && prefs.enabled && prefs.restore {
            self.store
                .submit(Request::Save(self.list.snapshot(prefs.mode)));
        }
    }

    fn cancel_selection(&mut self) {
        self.lookup = None;
        self.action = None;
        self.countdown = None;
        self.error = None;
    }

    fn detach(&mut self) {
        self.save_history();
        self.cancel_selection();
        self.playing = None;
        self.live = false;
        self.finished_at = None;
        self.session += 1;
        self.position.set(0);
        self.practice = Practice::default();
        self.dirty = true;
    }

    pub fn begin(&mut self, action: &Action) {
        if !matches!(action, Action::Play { .. } | Action::Live { .. }) {
            return;
        }
        self.detach();
        self.live = matches!(action, Action::Live { .. });
        let Action::Play {
            video_id,
            part_id,
            title,
            cover,
            ..
        } = action
        else {
            self.context = Context::default();
            return;
        };
        if self.context.video_id != *video_id {
            self.context = Context::default();
        }
        let Some(entry) =
            item(&json!({"videoId":video_id, "partId":part_id, "title":title, "coverId":cover}))
        else {
            return;
        };
        if self.queue_enabled() {
            let index = self.list.upsert(entry);
            self.list.current = Some(index);
            self.changed();
            if self.list.items[index].part_id.is_empty() {
                self.select(index);
                return;
            }
            self.playing = Some(self.list.items[index].clone());
        } else {
            if entry.part_id.is_empty() {
                self.select_item(entry);
                return;
            }
            self.playing = Some(entry);
            self.dirty = true;
        }
        self.started_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.store.submit(Request::Refresh);
        self.load_bookmarks();
    }

    /// Play-all replaces the list. Add-to-queue appends, retaining the cursor.
    pub fn enqueue(&mut self, items: Vec<Value>, play: bool) {
        let mut valid = items.iter().filter_map(item).peekable();
        if valid.peek().is_none() {
            return;
        }
        if !self.queue_enabled() {
            if play && let Some(first) = valid.next() {
                self.select_item(first);
            }
            return;
        }
        if play {
            self.cancel_selection();
            self.list = List::default();
        }
        for entry in valid {
            self.list.upsert(entry);
        }
        if play {
            self.select(0);
        } else {
            self.list.current.get_or_insert(0);
            // An incoming row with a real CID supersedes the tile lookup.
            if let Some(i) = self.list.current
                && self.lookup.is_some()
                && !self.list.items[i].part_id.is_empty()
            {
                self.select(i);
            }
            self.changed();
        }
    }

    fn fallback(&self, forward: bool) -> Option<Item> {
        self.context.adjacent(self.playing.as_ref()?, forward)
    }

    pub fn can_next(&self) -> bool {
        !self.live
            && ((self.queue_enabled() && self.list.can_step(self.prefs().mode, true))
                || self.fallback(true).is_some())
    }

    pub fn can_prev(&self) -> bool {
        !self.live
            && ((self.queue_enabled() && self.list.can_step(self.prefs().mode, false))
                || self.fallback(false).is_some())
    }

    pub fn next(&mut self) {
        if !self.live {
            self.step(true, false);
        }
    }

    pub fn prev(&mut self) {
        if !self.live {
            self.step(false, false);
        }
    }

    pub fn ended(&mut self) {
        if self.live
            || self.playing.is_none()
            || self.finished_at.is_some()
            || self.lookup.is_some()
            || self.action.is_some()
        {
            return;
        }
        if self.practice.range().is_some() {
            self.practice.ended();
            return;
        }
        let current = self.playing.as_ref().unwrap();
        if self.position.get() == 0 {
            self.position.set(current.duration_ms);
        }
        self.finished_at = Some(self.position.get());
        self.history.remove(&current.video_id);
        let prefs = self.prefs();
        if prefs.mode == Mode::Single {
            // Automatic repeat is independent of auto-next. A manual skip
            // still advances in single mode.
            self.action = self.playing.as_ref().map(|v| play(v, 0));
            self.dirty = true;
        } else if prefs.auto {
            self.step(true, true);
        }
    }

    fn step(&mut self, forward: bool, automatic: bool) {
        let index = self
            .queue_enabled()
            .then(|| self.list.step(self.prefs().mode, forward))
            .flatten();
        let target = if let Some(i) = index {
            if !automatic {
                self.select(i);
                return;
            }
            self.list.items[i].clone()
        } else if let Some(item) = self.fallback(forward) {
            item
        } else {
            return;
        };
        if automatic
            && self
                .playing
                .as_ref()
                .is_some_and(|v| v.video_id != target.video_id)
        {
            self.countdown = Some(Countdown {
                target,
                started: Instant::now(),
                seconds: 3,
            });
            self.dirty = true;
        } else if !self.queue_enabled() {
            self.select_item(target);
        } else {
            let i = index.unwrap_or_else(|| self.list.upsert(target));
            if !forward {
                // At the start of the queue an earlier part belongs *before*
                // the playing row, so Next can return to it.
                self.list.move_item(i, 0);
                self.select(0);
            } else {
                self.select(i);
            }
        }
    }

    fn confirm_next(&mut self) {
        if let Some(next) = self.countdown.take() {
            if self.queue_enabled() {
                let i = self
                    .list
                    .items
                    .iter()
                    .position(|v| same(v, &next.target))
                    .unwrap_or_else(|| self.list.upsert(next.target));
                self.select(i);
            } else {
                self.select_item(next.target);
            }
        }
        self.dirty = true;
    }

    fn start_lookup(&mut self, target: Item, queued: bool) {
        let host = self.host.clone();
        let payload = json!({"videoId": target.video_id});
        let wake = self.wake.clone();
        let (send, result) = oneshot::channel();
        let task = self.runtime.spawn(async move {
            let request = call(&host, "video.getDetail", payload);
            let detail = tokio::time::timeout(Duration::from_secs(15), request)
                .await
                .unwrap_or_else(|_| Err("获取视频详情超时".into()));
            let _ = send.send(detail);
            wake.wake();
        });
        self.lookup = Some(Lookup {
            target,
            queued,
            result,
            task: task.abort_handle(),
        });
    }

    fn select_item(&mut self, target: Item) {
        self.cancel_selection();
        self.dirty = true;
        if !target.part_id.is_empty() {
            self.action = Some(self.play_action(&target));
            return;
        }
        self.start_lookup(target, false);
    }

    fn select(&mut self, index: usize) {
        self.cancel_selection();
        self.list.current = Some(index);
        self.changed();
        let target = self.list.items[index].clone();
        if !target.part_id.is_empty() {
            self.action = Some(self.play_action(&target));
            return;
        }
        self.start_lookup(target, true);
    }

    fn progress(&self, id: &str) -> Option<&Progress> {
        self.history
            .get(id)
            .filter(|p| self.prefs().resume && p.position > 0 && p.position < p.duration)
    }

    fn play_action(&self, target: &Item) -> Action {
        let start = self
            .progress(&target.video_id)
            .filter(|p| {
                p.part == target.part_id
                    && (target.duration_ms == 0 || p.position < target.duration_ms)
            })
            .filter(|_| !self.playing.as_ref().is_some_and(|v| same(v, target)))
            .map_or(0, |p| p.position);
        play(target, start)
    }

    fn poll_lookup(&mut self) {
        let Some(lookup) = &mut self.lookup else {
            return;
        };
        let result = match lookup.result.try_recv() {
            Ok(result) => result,
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(_) => Err("未能获取视频详情".into()),
        };
        self.dirty = true;
        let lookup = self.lookup.take().unwrap();
        if lookup.queued && self.queue_enabled() {
            let Some(index) = self
                .list
                .current
                .filter(|&i| self.list.items[i].video_id == lookup.target.video_id)
            else {
                return;
            };
            let target = self.list.items[index].clone();
            let resolved = result.and_then(|detail| {
                let resume_part = self.progress(&target.video_id).map(|p| p.part.as_str());
                let entry = list::resolve(target, &detail, resume_part)?;
                self.context = Context::new(&entry, &detail, &Value::Null);
                Ok(entry)
            });
            match resolved {
                Ok(entry) => {
                    self.list.items[index] = entry;
                    self.list.current = Some(index);
                    self.action = Some(self.play_action(&self.list.items[index]));
                    self.changed();
                }
                Err(error) => {
                    self.error = Some((error, self.row_action("queue.play", index)));
                    self.list.current = self
                        .playing
                        .as_ref()
                        .and_then(|active| self.list.items.iter().position(|v| same(v, active)));
                    self.changed();
                }
            }
            return;
        }
        let target = lookup.target.clone();
        let resolved = result.and_then(|detail| {
            let resume_part = self.progress(&target.video_id).map(|p| p.part.as_str());
            let entry = list::resolve(target.clone(), &detail, resume_part)?;
            self.context = Context::new(&entry, &detail, &Value::Null);
            Ok(entry)
        });
        match resolved {
            Ok(entry) => {
                self.action = Some(self.play_action(&entry));
            }
            Err(error) => {
                self.error = Some((error, play(&target, 0)));
            }
        }
    }

    pub fn take_action(&mut self) -> Option<Action> {
        self.action.take()
    }

    // The parent supplies the decoder clock here on every playback tick.
    // Sampling it keeps the UI thread free of all SQLite and network work.
    pub fn loop_seek(&self, position_ms: u64) -> Option<u64> {
        self.playing.as_ref()?;
        self.position.set(position_ms);
        self.practice.seek(position_ms)
    }

    // Both native decoders checkpoint progress and report completion. Record
    // an observed handoff locally for immediate back navigation, and have
    // NativeHost fill in only sessions without a decoder checkpoint.
    fn save_history(&mut self) {
        let Some(current) = &self.playing else {
            return;
        };
        let position = self.position.get();
        if position == 0 || self.finished_at.is_some() {
            return;
        }
        let duration = if current.duration_ms > 0 {
            current.duration_ms
        } else {
            self.history
                .get(&current.video_id)
                .filter(|p| p.part == current.part_id)
                .map_or(0, |p| p.duration)
        };
        self.history.insert(
            current.video_id.clone(),
            Progress {
                part: current.part_id.clone(),
                position,
                duration,
            },
        );
        self.store.submit(Request::History(self.started_at, json!({
            "videoId":current.video_id, "partId":current.part_id, "title":current.title,
            "coverResourceId":current.cover_id, "authorName":current.author_name, "authorId":current.author_id,
            "durationMs":duration, "positionMs":position
        })));
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        let mut next = None;
        if self.ready && self.updates.is_empty() {
            next = self.save_at;
        }
        if let Some(countdown) = &self.countdown {
            let step = 3u64.saturating_sub(countdown.seconds) + 1;
            let tick = countdown.started + Duration::from_secs(step.min(3));
            next = Some(next.map_or(tick, |cur| cur.min(tick)));
        }
        next
    }

    pub fn poll(&mut self) -> bool {
        while let Ok(event) = self.store.events.try_recv() {
            self.receive(event);
        }
        self.poll_lookup();
        self.dirty |= self.practice.changed.replace(false);
        // Replaying or seeking away from the end can reuse the same decoder
        // session, with no new Play action.
        if self
            .finished_at
            .is_some_and(|end| self.position.get() < end)
        {
            self.finished_at = None;
            self.countdown = None;
            self.dirty = true;
        }
        if let Some(countdown) = &mut self.countdown {
            let seconds = 3u64.saturating_sub(countdown.started.elapsed().as_secs());
            if seconds != countdown.seconds {
                countdown.seconds = seconds;
                self.dirty = true;
            }
            if seconds == 0 {
                self.confirm_next();
            }
        }
        let now = Instant::now();
        if self.ready && self.updates.is_empty() && self.save_at.is_some_and(|at| at <= now) {
            self.persist();
        }
        if now >= self.refresh_at {
            self.refresh_at = now + REFRESH_INTERVAL;
            self.store.submit(Request::Refresh);
        }
        std::mem::take(&mut self.dirty)
    }

    fn receive(&mut self, event: Event) {
        match event {
            Event::Settings(result, writing) => {
                let patch = if writing {
                    self.updates.pop_front()
                } else {
                    None
                };
                match result {
                    Ok(mut value) => {
                        if !self.ready
                            || writing
                            || value.enabled != self.settings.enabled
                            || value.auto != self.settings.auto
                            || value.restore != self.settings.restore
                        {
                            self.dirty = true;
                        }
                        if !value.enabled {
                            if !self.list.items.is_empty() || self.list.current.is_some() {
                                self.list = List::default();
                                self.dirty = true;
                            }
                            self.save_at = None;
                            if value.mode != Mode::Single {
                                value.mode = Mode::Order;
                            }
                        }
                        let previous_mode = std::mem::replace(&mut self.stored_mode, value.mode);
                        if self.ready
                            && value.enabled
                            && value.mode == previous_mode
                            && !patch.as_ref().is_some_and(|v| v["playMode"].is_string())
                        {
                            // Preserve the mode from a saved queue across unrelated preference updates.
                            value.mode = self.settings.mode;
                        }
                        if self.ready && self.settings.mode != value.mode {
                            self.dirty = true;
                            self.countdown = None;
                            if value.enabled {
                                self.save_at = Some(Instant::now() + SAVE_DELAY);
                            }
                        }
                        if self.ready
                            && value.enabled
                            && (!self.settings.restore || !self.settings.enabled)
                            && value.restore
                            && !self.list.items.is_empty()
                        {
                            self.changed();
                        }
                        self.ready = true;
                        self.settings = value;
                        if !self.prefs().auto {
                            self.countdown = None;
                        }
                    }
                    Err(message) => {
                        let retry = patch.map_or(Action::Run("queue.reload", Value::Null), |p| {
                            Action::Run("queue.settings", p)
                        });
                        self.error = Some((message, retry));
                        self.dirty = true;
                    }
                }
            }
            Event::Restored(Ok(saved))
                if !self.edited
                    && self.prefs().enabled
                    && self.prefs().restore
                    && !saved.items.is_empty() =>
            {
                self.settings.mode = Mode::parse(&saved.play_mode).unwrap_or_default();
                self.list = List::restored(saved);
                self.dirty = true;
            }
            Event::Restored(Err(error)) => {
                self.error = Some((error, Action::Run("queue.reload", Value::Null)));
                self.dirty = true;
            }
            Event::Progress(mut history) => {
                history.extend(self.history.drain());
                self.history = history;
                self.dirty = true;
            }
            Event::Saved(Err(error)) => {
                self.error = Some((error, Action::Run("queue.save", Value::Null)));
                self.dirty = true;
            }
            Event::HistoryError(error, started, payload) => {
                self.error = Some((
                    error,
                    Action::Run("queue.history", json!({"started":started,"item":payload})),
                ));
                self.dirty = true;
            }
            Event::Bookmarks(session, method, payload, result) if session == self.session => {
                self.practice.loaded(method, payload, result);
                self.dirty = true;
            }
            _ => {}
        }
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.save_history();
        self.persist();
    }
}
