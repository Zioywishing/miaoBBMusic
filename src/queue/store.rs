//! Local NativeHost operations run in issue order. In particular a late
//! queue.save must never overtake a newer save or disabling restore.
use super::{Host, Mode, Result, Value, call, json};
use miaobb_native_core::infrastructure::storage::sqlite::SavedQueueState;
use std::collections::HashMap;
use tokio::{
    runtime::Handle,
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Settings {
    pub enabled: bool,
    pub mode: Mode,
    pub auto: bool,
    pub restore: bool,
    pub resume: bool,
}

impl Settings {
    pub fn patch(mut self, value: &Value) -> Self {
        if let Some(enabled) = value["enablePlayQueue"].as_bool() {
            self.enabled = enabled;
        }
        if let Some(mode) = value["playMode"].as_str().and_then(Mode::parse) {
            self.mode = mode;
        }
        if let Some(auto) = value["autoPlayNext"]
            .as_bool()
            .or_else(|| value["autoNext"].as_bool())
        {
            self.auto = auto;
        }
        if let Some(restore) = value["restoreQueueOnLaunch"].as_bool() {
            self.restore = restore;
        }
        if !self.enabled {
            self.restore = false;
        }
        self
    }

    fn read(value: &Value) -> Self {
        let mut prefs = Self::default().patch(value);
        prefs.resume = value["resumePlayback"]
            .as_bool()
            .or_else(|| value["resume_playback"].as_bool())
            .unwrap_or(true);
        prefs
    }
}

pub(super) struct Progress {
    pub part: String,
    pub position: u64,
    pub duration: u64,
}

pub(super) enum Request {
    Load,
    Refresh,
    Update(Value),
    Save(SavedQueueState),
    History(u64, Value),
    Bookmarks(u64, &'static str, Value),
}

pub(super) enum Event {
    Settings(Result<Settings>, bool),
    Restored(Result<SavedQueueState>),
    Progress(HashMap<String, Progress>),
    Saved(Result<()>),
    HistoryError(String, u64, Value),
    Bookmarks(u64, &'static str, Value, Result<Vec<Value>>),
}

pub(super) struct Store {
    tx: UnboundedSender<Request>,
    pub events: UnboundedReceiver<Event>,
}

impl Store {
    pub fn new(host: Host, runtime: &Handle, wake: crate::wakeup::WakeupHub) -> Self {
        let (tx, mut requests) = mpsc::unbounded_channel();
        let (send, events) = mpsc::unbounded_channel();
        runtime.spawn(async move {
            let emit = |event: Event| {
                let _ = send.send(event);
                wake.wake();
            };
            while let Some(request) = requests.recv().await {
                let event = match request {
                    Request::Load | Request::Refresh => {
                        // Fetch just this setting group. A full snapshot rebuilds
                        // proxy URLs for the entire favorites library.
                        let settings = call(&host, "app.getStoredState", json!({"key":"settings"}))
                            .await
                            .map(|value| Settings::read(&value["value"]));
                        let load = matches!(request, Request::Load);
                        let restore = load && settings.as_ref().is_ok_and(|s| s.enabled && s.restore);
                        let resume = load && settings.as_ref().is_ok_and(|s| s.resume);
                        emit(Event::Settings(settings, false));
                        if restore {
                            let saved = call(&host, "queue.getSaved", json!({}))
                                .await
                                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
                            emit(Event::Restored(saved));
                        }
                        if resume && let Ok(data) = call(&host, "history.list", json!({})).await {
                            let progress = data["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|entry| {
                                    Some((
                                        entry["videoId"].as_str()?.to_owned(),
                                        Progress {
                                            part: entry["partId"].as_str()?.to_owned(),
                                            position: entry["positionMs"].as_u64()?,
                                            duration: entry["durationMs"].as_u64().unwrap_or(0),
                                        },
                                    ))
                                })
                                .collect();
                            emit(Event::Progress(progress));
                        }
                        continue;
                    }
                    Request::Update(patch) => {
                        let result = call(&host, "settings.update", patch)
                            .await
                            .map(|v| Settings::read(&v));
                        Event::Settings(result, true)
                    }
                    Request::Save(state) => {
                        let result = if state.items.is_empty() {
                            call(&host, "queue.clearSaved", json!({})).await
                        } else {
                            call(&host, "queue.save", json!(state)).await
                        };
                        Event::Saved(result.map(|_| ()))
                    }
                    Request::History(started, payload) => {
                        match checkpoint(&host, started, &payload).await {
                            Ok(()) => continue,
                            Err(error) => Event::HistoryError(error, started, payload),
                        }
                    }
                    Request::Bookmarks(epoch, method, payload) => {
                        let result = call(&host, method, payload.clone()).await.map(|mut data| {
                            data["items"]
                                .as_array_mut()
                                .map(std::mem::take)
                                .unwrap_or_default()
                        });
                        Event::Bookmarks(epoch, method, payload, result)
                    }
                };
                emit(event);
            }
        });
        let store = Self { tx, events };
        store.submit(Request::Load);
        store
    }

    pub fn submit(&self, request: Request) {
        let _ = self.tx.send(request);
    }
}

async fn checkpoint(host: &Host, started: u64, payload: &Value) -> Result<()> {
    // Read the stored timestamps without allocating a fresh image proxy for
    // each history row. The decoder has a more accurate clock than the UI.
    let stored = call(host, "app.getStoredState", json!({"key":"watch_history"})).await?;
    if stored["value"].as_array().is_some_and(|items| {
        items.iter().any(|entry| {
            entry["video_id"] == payload["videoId"]
                && entry["watched_at"]
                    .as_u64()
                    .is_some_and(|time| time >= started)
        })
    }) {
        return Ok(());
    }
    call(host, "history.upsert", payload.clone())
        .await
        .map(|_| ())
}
