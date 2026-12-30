//! Native queue adapter. The owner VM selects tracks and owns queue state.
//! The decoder clock, resource addresses, I/O and drawing caches stay here.
mod context;
mod drawer;
pub(crate) use drawer::QueuePanel;
mod list;
mod practice;
mod protocol;
mod store;
#[cfg(test)]
mod tests;

use crate::bindings::Program;
use crate::model::{Action, Host, Result, call};
use context::Covers;
use list::{Rows, play};
pub(crate) use miaobb_native_core::infrastructure::storage::sqlite::SavedQueueItem as Item;
use practice::Practice;
use protocol::{Effects, LookupPlan, Projection, Reply, Timer, View};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use store::{Command, Event, Request, Store};
use tokio::{runtime::Handle, sync::oneshot, task::AbortHandle};

/// A borrowed render projection. Item addresses and captions never cross the
/// VM boundary. Dropping the borrow is required before accepting a queue edit.
#[derive(Default, Clone, Copy)]
pub(crate) struct ReadingQueue<'a> {
    pub items: &'a [Item],
    pub selected: Option<usize>,
    pub mode: &'a str,
    pub auto: Option<bool>,
    pub a: Option<u64>,
    pub b: Option<u64>,
}

impl Queue {
    pub(crate) fn reading(&self) -> ReadingQueue<'_> {
        let enabled = self.view.enabled;
        ReadingQueue {
            items: if enabled { &self.list.items } else { &[] },
            selected: self.list.current.filter(|_| enabled),
            mode: &self.view.mode,
            auto: Some(self.view.auto),
            a: self.practice.a,
            b: self.practice.b,
        }
    }
}

const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

struct Lookup {
    id: u64,
    result: oneshot::Receiver<(Option<Value>, bool)>,
    task: AbortHandle,
}
impl Drop for Lookup {
    fn drop(&mut self) {
        self.task.abort();
    }
}
struct Countdown {
    id: u64,
    target: Item,
    started: Instant,
    total: u64,
    seconds: u64,
}

pub struct Queue {
    program: Program,
    settings_io: std::rc::Rc<crate::app::session::Writer>,
    #[cfg(test)]
    standalone: bool,
    host: Host,
    runtime: Handle,
    wake: crate::wakeup::WakeupHub,
    store: Store,
    covers: Covers,
    view: View,
    list: Rows,
    controller: Value,
    practice: Practice,
    refresh_at: Instant,
    save_at: Option<Instant>,
    save_id: Option<u64>,
    lookup: Option<Lookup>,
    countdown: Option<Countdown>,
    action: Option<Action>,
    dirty: bool,
    error: Option<(String, Action)>,
    notice: Option<String>,
    position: Cell<u64>,
    started_at: u64,
}

impl Queue {
    #[cfg(test)]
    pub fn new(host: Host, runtime: Handle) -> Self {
        let program = crate::script::Script::new().unwrap().program();
        let wake = crate::wakeup::WakeupHub::new();
        let writer = crate::app::session::Writer::new(
            program.clone(),
            runtime.clone(),
            host.clone(),
            wake.clone(),
        );
        let mut queue = Self::with_wakeup(host, runtime, wake, program, writer);
        queue.standalone = true;
        queue
    }
    pub(crate) fn with_wakeup(
        host: Host,
        runtime: Handle,
        wake: crate::wakeup::WakeupHub,
        program: Program,
        settings_io: std::rc::Rc<crate::app::session::Writer>,
    ) -> Self {
        let mut queue = Self {
            settings_io,
            #[cfg(test)]
            standalone: false,
            store: Store::new(host.clone(), &runtime, wake.clone()),
            host,
            runtime,
            wake,
            program,
            covers: Covers::default(),
            view: View::default(),
            list: Rows::default(),
            controller: Value::Null,
            practice: Practice::default(),
            refresh_at: Instant::now() + REFRESH_INTERVAL,
            save_at: None,
            save_id: None,
            lookup: None,
            countdown: None,
            action: None,
            dirty: false,
            error: None,
            notice: None,
            position: Cell::new(0),
            started_at: 0,
        };
        queue.send(json!({"type":"init"}));
        queue
    }

    pub fn enabled(&self) -> bool {
        self.view.enabled
    }
    pub fn can_next(&self) -> bool {
        self.view.can_next
    }
    pub fn can_prev(&self) -> bool {
        self.view.can_prev
    }
    pub(crate) fn controller(&self) -> &Value {
        &self.controller
    }
    fn dormant_entry(&self) -> Option<&Item> {
        self.list.items.get(self.view.dormant?)
    }
    pub fn dormant_item(&self) -> Option<Value> {
        let entry = self.dormant_entry()?;
        Some(
            json!({"videoId":entry.video_id,"partId":entry.part_id,"authorName":entry.author_name,
           "title":entry.title,"coverId":entry.cover_id,"durationMs":entry.duration_ms}),
        )
    }
    pub fn take_action(&mut self) -> Option<Action> {
        self.action.take()
    }

    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    fn fail(&mut self, message: &str, retry: Action) {
        self.notice = Some(message.to_owned());
        self.error = Some((message.into(), retry));
        self.dirty = true;
    }
    fn send(&mut self, input: Value) {
        if let Err(message) = self.event(input) {
            self.fail(&message, Action::Run("queue.reload", Value::Null));
        }
    }
    fn event(&mut self, input: Value) -> Result<Effects> {
        if input["position"]
            .as_u64()
            .is_some_and(|ms| ms > context::MAX_SAFE_INTEGER)
        {
            return Err("播放位置超出范围".into());
        }
        let reply = self.program.queue::<Reply>(&input).map_err(|_| {
            self.fail("播放队列处理失败", Action::Run("queue.reload", Value::Null));
            "播放队列处理失败".to_owned()
        })?;
        match reply {
            Reply::Invalid { invalid } => Err(invalid),
            Reply::Applied(response) => self.apply(*response),
        }
    }
    fn apply(&mut self, mut projection: Projection) -> Result<Effects> {
        let mut effects = projection.effects;
        let mut view = projection.view;
        if let Some(item) = &mut view.playing {
            self.covers.expand(item);
        }
        let session_changed = view.session != self.view.session;
        self.dirty |= session_changed
            || !projection.changes.is_empty()
            || self.view.current != view.current
            || self.view.ready != view.ready
            || self.view.enabled != view.enabled
            || self.view.mode != view.mode
            || self.view.auto != view.auto
            || self.view.restore != view.restore
            || self.view.updating != view.updating
            || self.view.playing != view.playing
            || self.view.can_next != view.can_next
            || self.view.can_prev != view.can_prev
            || self.view.finished != view.finished
            || effects.range.is_some()
            || effects.bookmarks.is_some()
            || self.lookup.as_ref().map(|v| v.id) != projection.lookup.as_ref().map(|v| v.id);
        self.list
            .apply(projection.changes, view.current, &self.covers)?;
        let items = projection
            .controller
            .get_mut("items")
            .map(Value::take)
            .unwrap_or_else(|| {
                self.controller["queue"]
                    .get_mut("items")
                    .map(Value::take)
                    .unwrap_or_else(|| json!([]))
            });
        projection.controller["queue"]["items"] = items;
        self.controller = projection.controller;
        self.view = view;
        if effects.reset {
            self.action = None;
            self.error = None;
        }
        if let Some(range) = effects.range.take() {
            self.practice.set(range.a, range.b, range.jump);
        }
        self.practice.saving = self.view.saving;
        self.practice.loading = self.view.loading;
        if let Some(rows) = effects.bookmarks.take() {
            self.practice.bookmarks = rows;
            self.practice.error = None;
        }
        if effects.loop_seek {
            self.practice.ended();
        }
        if let Some(mut selected) = effects.play.take() {
            self.covers.expand(&mut selected.entry);
            self.action = Some(play(&selected.entry, selected.start));
        }
        if let Some(error) = effects.error.take() {
            let action = if let Some(i) = error.index {
                self.row_action("queue.play", i)
            } else if let Some(mut entry) = error.entry {
                self.covers.expand(&mut entry);
                play(&entry, 0)
            } else if let Some(patch) = error.patch {
                Action::Run("queue.settings", patch)
            } else {
                Action::Run("queue.reload", Value::Null)
            };
            self.fail(&error.message, action);
        }
        if self.lookup.as_ref().map(|v| v.id) != projection.lookup.as_ref().map(|v| v.id) {
            self.lookup = None;
            if let Some(plan) = projection.lookup {
                self.start_lookup(plan);
            }
        }
        if self.countdown.as_ref().map(|v| v.id) != projection.countdown.as_ref().map(|v| v.id) {
            self.dirty = true;
            self.countdown = projection.countdown.map(|mut plan| {
                self.covers.expand(&mut plan.target);
                Countdown {
                    id: plan.id,
                    target: plan.target,
                    total: plan.seconds,
                    seconds: plan.seconds,
                    started: Instant::now(),
                }
            });
        }
        if self.save_id != projection.save.as_ref().map(|v| v.id) {
            self.save_id = projection.save.as_ref().map(|v| v.id);
            self.save_at = projection
                .save
                .map(|v| Instant::now() + Duration::from_millis(v.delay_ms));
        }
        for cmd in effects.store.drain(..) {
            let request = match cmd {
                Command::History {
                    mut entry,
                    position,
                } => {
                    self.covers.expand(&mut entry);
                    Request::History(
                        self.started_at,
                        json!({
                            "videoId":entry.video_id,"partId":entry.part_id,"title":entry.title,
                            "coverResourceId":entry.cover_id,"authorName":entry.author_name,"authorId":entry.author_id,
                            "durationMs":entry.duration_ms,"positionMs":position
                        }),
                    )
                }
                Command::Save { mut state } => {
                    for row in &mut state.items {
                        self.covers.expand(row);
                    }
                    Request::Command(Command::Save { state }, projection.settings_revision)
                }
                Command::Update => {
                    self.settings_io.pump()?;
                    continue;
                }
                other => Request::Command(other, projection.settings_revision),
            };
            self.store.submit(request)?;
        }
        if session_changed {
            self.started_at = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            self.position.set(0);
        }
        self.covers.prune(
            self.list.items.len(),
            self.list
                .items
                .iter()
                .chain(&self.view.playing)
                .chain(self.countdown.iter().map(|c| &c.target)),
            &projection.keep,
        );
        Ok(effects)
    }
    pub fn begin(&mut self, action: &Action) {
        let entry = match action {
            Action::Play {
                video_id,
                part_id,
                title,
                cover,
                ..
            } => self.covers.row(&json!({
                "videoId":video_id,"partId":part_id,"title":title,"coverId":cover
            })),
            Action::Live { .. } => Value::Null,
            _ => return,
        };
        self.send(json!({"type":"begin","entry":entry,"position":self.position.get()}));
    }
    pub fn resolved_part(&mut self, video_id: &str, part_id: &str) {
        self.send(json!({"type":"resolvedPart","videoId":video_id,"partId":part_id}));
    }
    pub fn replay(&mut self) {
        self.send(json!({"type":"replay"}));
    }
    pub fn enqueue(&mut self, items: Vec<Value>, play: bool) {
        let items: Vec<_> = items.iter().map(|v| self.covers.row(v)).collect();
        self.send(json!({"type":"enqueue","items":items,"play":play}));
    }
    pub fn context(&mut self, extra: &Value) {
        if extra["detail"].is_object() {
            let event = self.covers.context(extra);
            self.send(event);
        }
    }
    pub fn handle(&mut self, method: &str, payload: Value, position_ms: u64) -> Result<()> {
        if self.store.busy()
            && matches!(
                method,
                "queue.mode"
                    | "queue.autoNext"
                    | "queue.restore"
                    | "queue.settings"
                    | "queue.bookmarkSave"
                    | "queue.bookmarkRemove"
                    | "queue.bookmarks"
                    | "queue.reload"
                    | "queue.refresh"
                    | "queue.history"
            )
        {
            return Err("播放记录存储繁忙，请稍后重试".into());
        }
        if method == "queue.context" {
            self.context(&payload);
            return Ok(());
        }
        if method == "queue.history" {
            let started = payload["started"].as_u64().ok_or("记录时间无效")?;
            self.store
                .submit(Request::History(started, payload["item"].clone()))?;
        } else {
            let payload = self.covers.payload(method, &payload);
            let position = if method == "queue.close" {
                self.position.get()
            } else {
                position_ms
            };
            self.event(
                json!({"type":"action","method":method,"payload":payload,"position":position}),
            )?;
        }
        self.error = None;
        self.dirty = true;
        Ok(())
    }
    pub fn next(&mut self) {
        self.send(json!({"type":"action","method":"queue.next","payload":{},"position":0}));
    }
    pub fn prev(&mut self) {
        self.send(json!({"type":"action","method":"queue.prev","payload":{},"position":0}));
    }
    #[cfg(test)]
    fn ended(&mut self) {
        self.end_edge(false).unwrap();
    }
    pub fn end_edge(&mut self, live: bool) -> Result<bool> {
        let result=self.event(json!({"type":"end","position":self.position.get(),"live":live,"pending":self.action.is_some()}))?;
        if self.position.get() == 0
            && let Some(end) = self.view.finished
        {
            self.position.set(end);
        }
        Ok(result.stopped)
    }
    pub(crate) fn timer(&mut self, minutes: f64, stop_at: Option<&str>) -> Result<Timer> {
        self.event(json!({"type":"timer","minutes":minutes,"stopAt":stop_at}))?
            .timer
            .ok_or_else(|| "定时设置失败".into())
    }
    pub fn expired(
        &mut self,
        playing: bool,
        paused: bool,
        ended: bool,
        failed: bool,
        loading: bool,
    ) -> Result<bool> {
        self.event(
            json!({"type":"expired","playing":playing,"paused":paused,"ended":ended,
            "failed":failed,"loading":loading}),
        )
        .map(|v| v.pause)
    }

    fn start_lookup(&mut self, plan: LookupPlan) {
        let host = self.host.clone();
        let wake = self.wake.clone();
        let (send, result) = oneshot::channel();
        let task = self.runtime.spawn(async move {
            let request = call(&host, "video.getDetail", json!({"videoId":plan.video_id}));
            let outcome =
                tokio::time::timeout(Duration::from_millis(plan.timeout_ms), request).await;
            let timeout = outcome.is_err();
            let _ = send.send((outcome.ok().and_then(|r| r.ok()), timeout));
            wake.wake();
        });
        self.lookup = Some(Lookup {
            id: plan.id,
            result,
            task: task.abort_handle(),
        });
    }
    fn poll_lookup(&mut self) {
        let Some(lookup) = &mut self.lookup else {
            return;
        };
        let (detail, timeout) = match lookup.result.try_recv() {
            Ok(value) => value,
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(_) => (None, false),
        };
        let id = lookup.id;
        self.lookup = None;
        self.dirty = true;
        let detail = detail.map(|v| self.covers.detail(&v));
        self.send(json!({"type":"detail","id":id,"detail":detail,"timeout":timeout}));
    }

    pub fn seek_intent(&mut self, position_ms: u64) {
        if self.view.finished.is_some_and(|end| position_ms < end) {
            self.send(json!({"type":"rewind"}));
        }
    }

    pub fn loop_seek(&self, position_ms: u64) -> Option<u64> {
        self.view.playing.as_ref()?;
        self.position.set(position_ms);
        self.practice.seek(position_ms)
    }
    fn persist(&mut self) {
        if let Some(id) = self.save_id {
            self.save_at = None;
            self.send(json!({"type":"save","id":id}));
        }
    }
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        let mut next = self.save_at.filter(|_| self.view.save_ready);
        if let Some(c) = &self.countdown {
            let step = (c.total - c.seconds + 1).min(c.total);
            let tick = c.started + Duration::from_secs(step);
            next = Some(next.map_or(tick, |cur| cur.min(tick)));
        }
        next
    }
    pub(crate) fn project_settings(&mut self, patch: Option<Value>, failed: bool) {
        self.send(json!({"type":"projectSettings","patch":patch,"failed":failed}));
    }
    pub fn poll(&mut self) -> bool {
        #[cfg(test)]
        if self.standalone {
            while let Some(receipt) = self.settings_io.poll() {
                let (plan, error) = receipt.unwrap();
                self.project_settings(plan.patch, error.is_some());
            }
        }
        // Cancel on the back-seek edge before a ready lookup or due countdown
        // can publish a new Play. No script invocation for a normal time sample.
        self.seek_intent(self.position.get());
        while let Ok(event) = self.store.events.try_recv() {
            self.receive(event);
        }
        self.poll_lookup();
        self.dirty |= self.practice.changed.replace(false);
        if let Some(c) = &mut self.countdown {
            let seconds = c.total.saturating_sub(c.started.elapsed().as_secs());
            if c.seconds != seconds {
                c.seconds = seconds;
                self.dirty = true;
                if seconds == 0 {
                    let id = c.id;
                    self.send(json!({"type":"elapsed","id":id}));
                }
            }
        }
        let now = Instant::now();
        if self.view.save_ready && self.save_at.is_some_and(|at| at <= now) {
            self.persist();
        }
        if now >= self.refresh_at {
            self.refresh_at = now + REFRESH_INTERVAL;
            self.send(json!({"type":"action","method":"queue.refresh","payload":{},"position":0}));
        }
        std::mem::take(&mut self.dirty)
    }
    fn receive(&mut self, event: Event) {
        match event {
            Event::Settings(source, revision, result) => self.send(
                json!({"type":"settings","source":source,"revision":revision,"value":result.ok()}),
            ),
            Event::Restored(Ok(state)) => {
                if state
                    .items
                    .iter()
                    .any(|entry| entry.duration_ms > context::MAX_SAFE_INTEGER)
                {
                    self.fail(
                        "保存的队列时长超出范围",
                        Action::Run("queue.reload", Value::Null),
                    );
                    return;
                }
                let items: Vec<_> = state
                    .items
                    .into_iter()
                    .map(|item| self.covers.restore(item))
                    .collect();
                self.send(json!({"type":"restored","items":items,"currentIndex":state.current_index,"playMode":state.play_mode}));
            }
            Event::Restored(Err(_)) => {
                self.fail("播放队列恢复失败", Action::Run("queue.reload", Value::Null))
            }
            Event::Progress(Ok(items)) => self.send(json!({"type":"progress","items":items})),
            Event::Progress(Err(_)) => {
                self.fail("播放进度读取失败", Action::Run("queue.reload", Value::Null))
            }
            Event::Saved(Ok(())) => {}
            Event::Saved(Err(_)) => {
                self.fail("播放队列保存失败", Action::Run("queue.save", Value::Null))
            }
            Event::HistoryError(started, payload) => self.fail(
                "播放记录保存失败",
                Action::Run("queue.history", json!({"started":started,"item":payload})),
            ),
            Event::Bookmarks(session, method, payload, result) => {
                if session != self.view.session {
                    return;
                }
                let failed = result.is_err();
                self.send(json!({"type":"bookmarks","session":session,"method":method,"items":result.ok()}));
                if failed {
                    let retry = match method {
                        store::BookmarkOp::List => "queue.bookmarks",
                        store::BookmarkOp::Save => "queue.bookmarkSave",
                        store::BookmarkOp::Remove => "queue.bookmarkRemove",
                    };
                    self.practice.error = Some(("请重试".into(), Action::Run(retry, payload)));
                }
            }
        }
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        if (self.view.playing.is_some() || self.save_id.is_some() || self.view.updating)
            && self
                .event(json!({"type":"flush","position":self.position.get()}))
                .is_err()
        {
            eprintln!("播放队列退出保存失败");
        }
    }
}
