//! Execute only the operations issued by the queue controller, in order.
//! The worker never holds a VM handle or calls into the script.
use super::{
    Host, Item, Result, Value, call,
    context::{id, millis, rows},
    json,
};
use miaobb_native_core::infrastructure::storage::sqlite::SavedQueueState;
use serde::Deserialize;
use tokio::{
    runtime::Handle,
    sync::mpsc::{self, Receiver, Sender},
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub(super) enum Command {
    Load,
    Refresh,
    Restore,
    Progress,
    Clear,
    Update {
        patch: Value,
    },
    Save {
        state: SavedQueueState,
    },
    History {
        entry: Item,
        position: u64,
    },
    Bookmarks {
        session: u64,
        method: BookmarkOp,
        payload: Value,
    },
}
#[derive(Clone, Copy, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum BookmarkOp {
    List,
    Save,
    Remove,
}

pub(super) enum Request {
    Command(Command),
    History(u64, Value),
}
pub(super) enum Event {
    Settings(&'static str, Result<Value>),
    Restored(Result<SavedQueueState>),
    Progress(Result<Value>),
    Saved(Result<()>),
    HistoryError(u64, Value),
    Bookmarks(u64, BookmarkOp, Value, Result<Value>),
}

pub(super) struct Store {
    tx: Sender<Request>,
    pub events: Receiver<Event>,
}
fn preferences(v: &Value) -> Value {
    let mut out = json!({});
    for key in [
        "enablePlayQueue",
        "autoPlayNext",
        "autoNext",
        "restoreQueueOnLaunch",
        "resumePlayback",
        "resume_playback",
    ] {
        out[key] = json!(v[key].as_bool());
    }
    out["playMode"] = json!(v["playMode"].as_str());
    out
}

fn progress(data: Value) -> Value {
    Value::Array(
        rows(&data["items"])
            .filter_map(|entry| {
                let video = entry["videoId"].as_str()?;
                let part = id(&entry["partId"])?;
                let position = millis(&entry["positionMs"])?;
                Some(json!({"videoId":video,"partId":part,"positionMs":position,
                    "durationMs":millis(&entry["durationMs"]).unwrap_or_default()}))
            })
            .collect(),
    )
}

fn bookmarks(data: Value) -> Value {
    Value::Array(rows(&data["items"]).filter_map(|entry| {
        let video=entry["videoId"].as_str()?;
        let key=entry["id"].as_str()?;
        let start=millis(&entry["startMs"])?;
        let end=millis(&entry["endMs"])?;
        Some(json!({"videoId":video,"partId":id(&entry["partId"]),
            "id":key,"label":entry["label"].as_str().unwrap_or_default(),
            "startMs":start,"endMs":end,"createdAt":millis(&entry["createdAt"]).unwrap_or_default()}))
    }).collect())
}

async fn execute(host: &Host, request: Request) -> Option<Event> {
    let cmd = match request {
        Request::Command(cmd) => cmd,
        Request::History(started, payload) => {
            return checkpoint(host, started, &payload)
                .await
                .err()
                .map(|_| Event::HistoryError(started, payload));
        }
    };
    Some(match cmd {
        Command::Load | Command::Refresh => {
            let source = if matches!(cmd, Command::Load) {
                "load"
            } else {
                "refresh"
            };
            let result = call(host, "app.getStoredState", json!({"key":"settings"}))
                .await
                .map(|v| preferences(&v["value"]));
            Event::Settings(source, result)
        }
        Command::Restore => {
            let saved = call(host, "queue.getSaved", json!({}))
                .await
                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
            Event::Restored(saved)
        }
        Command::Progress => {
            Event::Progress(call(host, "history.list", json!({})).await.map(progress))
        }
        Command::Update { patch } => Event::Settings(
            "update",
            call(host, "settings.update", patch)
                .await
                .map(|v| preferences(&v)),
        ),
        Command::Save { state } => {
            Event::Saved(call(host, "queue.save", json!(state)).await.map(|_| ()))
        }
        Command::Clear => Event::Saved(call(host, "queue.clearSaved", json!({})).await.map(|_| ())),
        Command::Bookmarks {
            session,
            method,
            payload,
        } => {
            let rpc = match method {
                BookmarkOp::List => "bookmarks.list",
                BookmarkOp::Save => "bookmarks.save",
                BookmarkOp::Remove => "bookmarks.remove",
            };
            let result = call(host, rpc, payload.clone()).await.map(bookmarks);
            Event::Bookmarks(session, method, payload, result)
        }
        Command::History { .. } => unreachable!("history requires the native clock sample"),
    })
}

impl Store {
    pub fn new(host: Host, runtime: &Handle, wake: crate::wakeup::WakeupHub) -> Self {
        let (tx, mut requests) = mpsc::channel(256);
        let (send, events) = mpsc::channel(256);
        runtime.spawn(async move {
            while let Some(request) = requests.recv().await {
                if let Some(event) = execute(&host, request).await {
                    let _ = send.send(event).await;
                    wake.wake();
                }
            }
        });
        Self { tx, events }
    }

    // A full worker must reject an edit before the optimistic settings/AB
    // transition. Leave room for a media handoff and the final checkpoint.
    pub fn busy(&self) -> bool {
        self.tx.is_closed() || self.tx.capacity() < 6
    }

    pub fn submit(&self, request: Request) -> Result<()> {
        self.tx
            .try_send(request)
            .map_err(|_| "播放记录存储暂不可用".into())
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
