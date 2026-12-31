//! Room-scoped counterpart of LiveDanmakuClient.ts. NativeHost supplies the
//! authenticated room ticket, endpoints, blocklist and user-initiated post RPC.
//! Chat notifications arrive on /sub, not the host's invalidation stream.
use crate::{
    bindings::Program,
    model::{Host, Page, Route, call},
};
use anyhow::{Result, ensure};
use flate2::read::ZlibDecoder;
use futures_util::{SinkExt, StreamExt};
use miaobb_native_core::domain::catalog::{LiveDanmuHost, LiveDanmuInfo};
use regex::{RegexSet, RegexSetBuilder};
use serde::Deserialize;
use serde_json::{Value, json};
use skia_safe::{
    self as sk,
    textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextStyle},
};
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    io::Read,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    runtime::Handle,
    task::JoinHandle,
    time::{self, Instant, MissedTickBehavior, timeout},
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{
        Message, client::IntoClientRequest, http::HeaderValue, protocol::WebSocketConfig,
    },
};

const HISTORY: usize = 200;
const HEADER: usize = 16;
const MAX_WIRE: usize = 2 * 1024 * 1024;
const MAX_INFLATED: usize = 4 * 1024 * 1024;
const MAX_JSON: usize = 64 * 1024;
const MAX_DANMAKU_TEXT: usize = 512;
const MAX_SUPERCHAT_TEXT: usize = 4096;
const MAX_PACKETS: usize = 1024;
const MAX_DEPTH: usize = 4;
const AUTH: u32 = 7;
const AUTH_REPLY: u32 = 8;
const HEARTBEAT: u32 = 2;
const HEARTBEAT_REPLY: u32 = 3;
const NOTIFICATION: u32 = 5;
const HANDSHAKE: Duration = Duration::from_secs(12);
const WRITE: Duration = Duration::from_secs(5);
const BEAT: Duration = Duration::from_secs(30);
const IDLE: Duration = Duration::from_secs(75);
const RENEW: Duration = Duration::from_secs(3600);
const POLL_LEASE: Duration = Duration::from_secs(90);

fn number(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str()?.trim().parse().ok())
        .unwrap_or(0)
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn timestamp(value: &Value) -> u64 {
    match number(value) {
        0 => now_ms(),
        t if t < 1_000_000_000_000 => t * 1000,
        t => t,
    }
}
fn id(value: &Value) -> String {
    match value {
        Value::String(s) if s.len() <= 64 => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn name(value: &Value) -> &str {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .unwrap_or("观众")
}
fn color(value: &Value) -> String {
    if let Some(num) = value.as_f64().filter(|n| (0.0..=16_777_215.0).contains(n)) {
        return format!("#{:06x}", num as u32);
    }
    if let Some(text) = value.as_str().map(str::trim)
        && text.len() == 7
        && text.starts_with('#')
        && text[1..].bytes().all(|c| c.is_ascii_hexdigit())
    {
        return text.to_ascii_lowercase();
    }
    "#ffffff".into()
}

struct Filters {
    authors: HashSet<String>,
    words: RegexSet,
}
impl Filters {
    fn read(data: &Value) -> Result<Self> {
        let authors = data["ups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| id(&v["mid"]))
            .filter(|s| !s.is_empty())
            .collect();
        let patterns = data["keywords"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|rule| {
                let raw = rule["pattern"].as_str()?.trim();
                if raw.is_empty() {
                    return None;
                }
                let pattern = if rule["isRegex"] == true {
                    raw.to_owned()
                } else {
                    regex::escape(raw)
                };
                // Ignore an invalid legacy pattern without disabling the other rules.
                regex::RegexBuilder::new(&pattern)
                    .case_insensitive(true)
                    .size_limit(1 << 20)
                    .build()
                    .ok()?;
                Some(pattern)
            });
        let words = RegexSetBuilder::new(patterns)
            .case_insensitive(true)
            .size_limit(4 << 20)
            .build()?;
        Ok(Self { authors, words })
    }
}

#[derive(Default)]
struct Feed {
    status: &'static str,
    online: Option<u64>,
    last_poll: Option<Instant>,
    messages: VecDeque<Value>,
    unpublished: usize,
    dirty: bool,
    wake: crate::wakeup::WakeupHub,
}
type Shared = Arc<Mutex<Feed>>;

impl Feed {
    fn status(&mut self, status: &'static str) {
        if self.status != status {
            self.status = status;
            self.dirty = true;
        }
    }
    fn push(&mut self, msg: Value) {
        if self.messages.len() == HISTORY {
            self.messages.pop_front();
        }
        self.messages.push_back(msg);
        self.unpublished = (self.unpublished + 1).min(HISTORY);
        self.dirty = true;
    }
    fn apply(&mut self, batch: Batch) {
        if let Some(count) = batch.online
            && self.online != Some(count)
        {
            self.online = Some(count);
            self.dirty = true;
        }
        for msg in batch.messages {
            self.push(msg);
        }
    }
    fn publish(&mut self, page: &mut Page, replace: bool) {
        page.extra["danmakuStatus"] = json!(self.status);
        if !replace && let Some(rows) = page.extra["messages"].as_array_mut() {
            rows.extend(
                self.messages
                    .iter()
                    .skip(self.messages.len() - self.unpublished)
                    .cloned(),
            );
            rows.drain(..rows.len().saturating_sub(HISTORY));
        } else {
            page.extra["messages"] = Value::Array(self.messages.iter().cloned().collect());
        }
        self.unpublished = 0;
        if let Some(count) = self.online {
            page.extra["room"]["online"] = json!(count);
        }
        self.dirty = false;
    }
}
fn update(shared: &Shared, change: impl FnOnce(&mut Feed)) {
    let wake = {
        let Ok(mut feed) = shared.lock() else {
            return;
        };
        change(&mut feed);
        feed.dirty.then(|| feed.wake.clone())
    };
    if let Some(wake) = wake {
        wake.wake();
    }
}

struct Session {
    room: u64,
    task: JoinHandle<()>,
    feed: Shared,
    publish_at: Instant,
    enabled: bool,
    overlay: RefCell<Overlay>,
}
impl Drop for Session {
    fn drop(&mut self) {
        // This cancels DNS, handshake, read, heartbeat and retry sleeps together.
        // Each session has a separate feed, so a late frame cannot cross rooms.
        self.task.abort();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Observation {
    requested: bool,
    room: u64,
    live: bool,
    active: u64,
    offline: bool,
    refresh: bool,
    fresh: bool,
    finished: bool,
    status: &'static str,
}
#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Intent {
    Stop,
    Suspend,
    Start {
        retry_seconds: Vec<u64>,
        enabled: bool,
    },
    Reconnect {
        retry_seconds: Vec<u64>,
        enabled: bool,
    },
    Keep,
    Error,
}

fn room_id(n: u64) -> String {
    if n == 0 { String::new() } else { n.to_string() }
}
impl Observation {
    fn intent(&self, program: &Program) -> crate::model::Result<Intent> {
        program.social(&json!({"type":"liveChat","requested":self.requested,"room":room_id(self.room),
            "active":room_id(self.active),"live":self.live,"fresh":self.fresh,"finished":self.finished,
            "status":self.status,"refresh":self.refresh,"offline":self.offline}))
            .map_err(|_|"直播弹幕连接状态异常，请重试".to_owned())
    }
}

#[derive(Default)]
pub struct LiveChat {
    active: Option<Session>,
    wake: crate::wakeup::WakeupHub,
    last: Option<Observation>,
    offline: bool,
    refresh: bool,
}

impl LiveChat {
    pub(crate) fn set_wakeup(&mut self, wake: crate::wakeup::WakeupHub) {
        self.wake = wake.clone();
        if let Some(active) = &self.active
            && let Ok(mut feed) = active.feed.lock()
        {
            feed.wake = wake;
        }
    }

    pub(crate) fn next_deadline(&self) -> Option<std::time::Instant> {
        let active = self.active.as_ref()?;
        let feed = active.feed.lock().ok()?;
        let now = Instant::now();
        let target = if feed.dirty {
            Some(active.publish_at)
        } else if !active.task.is_finished() {
            // Renew the foreground poll lease before POLL_LEASE expires so a
            // quiet paused stream never silently disconnects under zero-polling.
            feed.last_poll.map(|t| t + POLL_LEASE / 2)
        } else {
            None
        }?;
        let remaining = target.saturating_duration_since(now);
        Some(std::time::Instant::now() + remaining)
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.active.as_ref().is_some_and(|s| s.enabled)
    }

    pub fn disconnect(&mut self) {
        self.active = None;
        self.last = None;
        self.refresh = false;
    }

    pub(crate) fn network_changed(&mut self, available: bool) {
        self.offline = !available;
        self.refresh = available && self.active.is_some();
        self.last = None;
    }

    fn start(
        &mut self,
        host: &Host,
        runtime: &Handle,
        room: u64,
        retry: Vec<u64>,
        resume: bool,
        enabled: bool,
    ) {
        let mut next = Feed {
            status: "connecting",
            dirty: true,
            wake: self.wake.clone(),
            ..Feed::default()
        };
        if let Some(old) = self.active.take()
            && resume
            && old.room == room
        {
            old.task.abort();
            if let Ok(mut previous) = old.feed.lock() {
                next.messages = std::mem::take(&mut previous.messages);
                next.online = previous.online;
            }
        }
        // Each attempt owns a distinct queue. Late reads from an aborted
        // socket cannot publish into the replacement session.
        let feed = Arc::new(Mutex::new(next));
        let task = runtime.spawn(subscribe(host.clone(), room, feed.clone(), retry));
        self.active = Some(Session {
            room,
            task,
            feed,
            publish_at: Instant::now(),
            enabled,
            overlay: RefCell::default(),
        });
    }

    /// Sample structural changes only. Heartbeats, incoming messages and
    /// overlay frames never enter the VM or hold a lock while it executes.
    pub(crate) fn poll(
        &mut self,
        program: &Program,
        host: &Host,
        runtime: &Handle,
        route: &Route,
        page: &mut std::rc::Rc<Page>,
    ) -> crate::model::Result<bool> {
        if route.name != "live" && self.active.is_none() {
            return Ok(false);
        }
        let detail = &page.extra["room"];
        let room = number(&detail["roomId"]);
        let fresh = !page.extra["messages"].is_array();
        let active = self.active.as_ref();
        let seen = Observation {
            requested: route.name == "live" && number(&route.params["roomId"]) > 0,
            room,
            live: number(&detail["liveStatus"]) == 1,
            active: active.map_or(0, |s| s.room),
            offline: self.offline,
            refresh: self.refresh,
            fresh,
            finished: active.is_some_and(|s| s.task.is_finished()),
            status: active
                .and_then(|s| s.feed.lock().ok().map(|f| f.status))
                .unwrap_or_default(),
        };
        let mut replace = fresh;
        if self.last != Some(seen) {
            self.last = Some(seen);
            self.refresh = false;
            let intent = match seen.intent(program) {
                Ok(v) => v,
                Err(e) => {
                    self.active = None;
                    return Err(e);
                }
            };
            match intent {
                Intent::Stop => {
                    self.active = None;
                    if route.name == "live" && page.extra.get("messages").is_some() {
                        if let Some(data) = std::rc::Rc::make_mut(page).extra.as_object_mut() {
                            data.remove("messages");
                            data.remove("danmakuStatus");
                        }
                        return Ok(true);
                    }
                    return Ok(false);
                }
                Intent::Suspend => {
                    if let Some(session) = self.active.as_ref() {
                        session.task.abort();
                        update(&session.feed, |f| f.status("disconnected"));
                    }
                }
                Intent::Start {
                    retry_seconds,
                    enabled,
                } => {
                    self.start(host, runtime, room, retry_seconds, false, enabled);
                    replace = true;
                }
                Intent::Reconnect {
                    retry_seconds,
                    enabled,
                } => {
                    self.start(host, runtime, room, retry_seconds, true, enabled);
                    replace = true;
                }
                Intent::Error => {
                    if let Some(session) = self.active.as_ref() {
                        update(&session.feed, |f| f.status("error"));
                    }
                }
                Intent::Keep => {}
            }
        }
        let Some(active) = self.active.as_mut() else {
            return Ok(false);
        };
        let now = Instant::now();
        let Ok(mut feed) = active.feed.lock() else {
            return Err("无法读取直播弹幕".into());
        };
        feed.last_poll = Some(now);
        if !replace && (now < active.publish_at || !feed.dirty) {
            return Ok(false);
        }
        if active.enabled {
            let overlay = active.overlay.get_mut();
            let arrived = crate::motion::now();
            for msg in feed
                .messages
                .iter()
                .skip(feed.messages.len() - feed.unpublished)
            {
                if msg["kind"] == "danmaku" {
                    if overlay.pending.len() >= MAX_SCROLL {
                        overlay.pending.pop_front();
                    }
                    overlay.pending.push_back((arrived, msg.clone()));
                }
            }
        }
        feed.publish(std::rc::Rc::make_mut(page), replace);
        // Coalesce bursts instead of rebuilding all retained nodes per event.
        active.publish_at = now + Duration::from_millis(80);
        Ok(true)
    }

    /// Called by the mutation completion handler only after NativeHost has
    /// acknowledged the user's submission. Never echoes a failed post.
    pub(crate) fn sent(
        &self,
        program: &Program,
        auth: &Value,
        payload: &Value,
    ) -> crate::model::Result<()> {
        let Some(active) = &self.active else {
            return Ok(());
        };
        let echo: bool = program
            .social(
                &json!({"type":"liveEcho","room":room_id(number(&payload["roomId"])),
            "active":room_id(active.room)}),
            )
            .map_err(|_| "弹幕已发送，本地显示失败")?;
        if !echo {
            return Ok(());
        }
        let msg = message(payload);
        let user = &auth["user"];
        let author = ["displayName", "name"]
            .into_iter()
            .filter_map(|key| user[key].as_str())
            .map(str::trim)
            .find(|s| !s.is_empty() && s.len() <= 256)
            .unwrap_or("我");
        let timestamp = now_ms();
        update(&active.feed, |feed| {
            feed.push(
                json!({"id":format!("live-self-{timestamp}"),"kind":"danmaku",
                "uid":id(&user["id"]),"uname":author,"isSelf":true,"text":msg,
                "color":"#ffffff","timestamp":timestamp}),
            );
        });
        Ok(())
    }
}

fn message(payload: &Value) -> &str {
    payload["msg"].as_str().unwrap_or_default().trim()
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PostPlan {
    Invalid { error: String },
    Send(Post),
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Post {
    timeout_ms: u64,
    success: String,
    failure: String,
    timeout: String,
}

pub(crate) fn prepare(program: &Program, payload: &Value) -> crate::model::Result<Post> {
    let input = json!({"type":"livePost","room":room_id(number(&payload["roomId"])),
        "length":message(payload).chars().count()});
    match program.social(&input).map_err(|_| "直播弹幕发送请求无效")? {
        PostPlan::Invalid { error } => Err(error),
        PostPlan::Send(plan) => Ok(plan),
    }
}

/// A single explicit submission. Never replay after a timeout.
pub(crate) async fn send(host: &Host, payload: Value, plan: Post) -> crate::model::Result<String> {
    let room = number(&payload["roomId"]);
    let msg = message(&payload);
    let reply = timeout(
        Duration::from_millis(plan.timeout_ms),
        call(host, "live.sendDanmaku", json!({"roomId":room,"msg":msg})),
    )
    .await
    .map_err(|_| plan.timeout)??;
    if reply["sent"] != true {
        return Err(plan.failure);
    }
    Ok(plan.success)
}

// Only allow the TLS relay names supplied by the Bilibili source. Don't let
// a malformed host string insert a port, userinfo, path or a different origin.
fn endpoint(server: &LiveDanmuHost) -> Option<String> {
    let host = server.host.trim().to_ascii_lowercase();
    if host.len() > 253
        || !host.ends_with(".bilibili.com")
        || !host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return None;
    }
    let port = if server.wss_port == 0 {
        443
    } else {
        server.wss_port
    };
    Some(format!("wss://{host}:{port}/sub"))
}

fn packet(op: u32, body: &[u8]) -> Vec<u8> {
    let len = HEADER + body.len();
    let mut bytes = Vec::with_capacity(len);
    bytes.extend_from_slice(&(len as u32).to_be_bytes());
    bytes.extend_from_slice(&(HEADER as u16).to_be_bytes());
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&op.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}
fn authenticate(info: &LiveDanmuInfo) -> Vec<u8> {
    let mut body = json!({"uid":info.uid,"roomid":info.room_id,"protover":2,"platform":"web","type":2,"key":info.token});
    if !info.buvid.is_empty() {
        body["buvid"] = json!(info.buvid);
    }
    packet(AUTH, body.to_string().as_bytes())
}

#[derive(Default)]
struct Batch {
    authenticated: Option<bool>,
    heartbeat: bool,
    online: Option<u64>,
    messages: VecDeque<Value>,
}
impl Batch {
    fn command(&mut self, body: &Value, filters: &Filters, sequence: &mut u64) {
        let Some(cmd) = body["cmd"].as_str() else {
            return;
        };
        let data = &body["data"];
        if matches!(cmd, "ONLINE_RANK_COUNT" | "WATCHED_CHANGE") {
            let key = if cmd == "ONLINE_RANK_COUNT" {
                "count"
            } else {
                "num"
            };
            if let Some(count) = data[key].as_f64() {
                self.online = Some(count.max(0.).floor() as u64);
            }
            return;
        }
        let special = matches!(cmd, "SUPER_CHAT_MESSAGE" | "SUPER_CHAT_MESSAGE_JPN");
        let info = &body["info"];
        let (text, uid, uname, ts) = if special {
            let user = &data["user_info"];
            let uid = if data["uid"].is_null() {
                &user["uid"]
            } else {
                &data["uid"]
            };
            let time = if data["ts"].is_null() {
                &data["start_time"]
            } else {
                &data["ts"]
            };
            (&data["message"], uid, &user["uname"], time)
        } else if cmd == "DANMU_MSG" || cmd.starts_with("DANMU_MSG:") {
            (&info[1], &info[2][0], &info[2][1], &info[0][4])
        } else {
            return;
        };
        let limit = if special {
            MAX_SUPERCHAT_TEXT
        } else {
            MAX_DANMAKU_TEXT
        };
        let Some(text) = text
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty() && t.len() <= limit)
        else {
            return;
        };
        let uid = if uid.is_null() { "0".into() } else { id(uid) };
        if filters.authors.contains(&uid) || filters.words.is_match(text) {
            return;
        }
        let ts = timestamp(ts);
        *sequence = sequence.wrapping_add(1);
        let mut event = if special {
            let raw = id(&data["id"]);
            let key = if raw.is_empty() {
                format!("live-sc-{ts}-{sequence}")
            } else {
                format!("live-sc-{raw}")
            };
            let price = data["price"]
                .as_f64()
                .or_else(|| data["price"].as_str()?.parse().ok())
                .filter(|p| p.is_finite())
                .unwrap_or(0.)
                .round()
                .max(0.) as u64;
            json!({"id":key,"kind":"superchat","color":"","price":price})
        } else {
            json!({"id":format!("live-dm-{ts}-{sequence}"),"kind":"danmaku","color":color(&info[0][3])})
        };
        event["text"] = json!(text);
        event["uid"] = json!(uid);
        event["uname"] = json!(name(uname));
        event["timestamp"] = json!(ts);
        if self.messages.len() == HISTORY {
            self.messages.pop_front();
        }
        self.messages.push_back(event);
    }
}

// Limit work across frames as well as inside a single message. A relay
// sending an unbroken burst of small compressed frames must not keep a
// worker busy indefinitely. Overload uses the normal reconnect backoff.
struct Traffic {
    since: Instant,
    frames: usize,
    wire: usize,
    inflated: usize,
    packets: usize,
}
impl Traffic {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            wire: 0,
            inflated: 0,
            packets: 0,
        }
    }
    fn admit(&mut self, size: usize) -> bool {
        if self.since.elapsed() >= Duration::from_secs(1) {
            *self = Self::new();
        }
        self.frames += 1;
        self.wire = self.wire.saturating_add(size);
        self.frames <= 512
            && self.wire <= 4 * MAX_WIRE
            && self.inflated < 4 * MAX_INFLATED
            && self.packets < 4 * MAX_PACKETS
    }
}

// All nested zlib containers in one WebSocket message share the same
// expansion and packet budgets. Even malformed streams consume their output.
struct Decoder<'a> {
    filters: &'a Filters,
    sequence: &'a mut u64,
    batch: Batch,
    packets_left: usize,
    bytes_left: usize,
}
impl<'a> Decoder<'a> {
    fn decode(
        bytes: &[u8],
        filters: &'a Filters,
        sequence: &'a mut u64,
        traffic: &mut Traffic,
    ) -> Batch {
        let packets_left = MAX_PACKETS.min((4 * MAX_PACKETS).saturating_sub(traffic.packets));
        let bytes_left = MAX_INFLATED.min((4 * MAX_INFLATED).saturating_sub(traffic.inflated));
        let mut state = Self {
            filters,
            sequence,
            batch: Batch::default(),
            packets_left,
            bytes_left,
        };
        if bytes.len() <= MAX_WIRE {
            state.read(bytes, 0);
        }
        traffic.packets += packets_left - state.packets_left;
        traffic.inflated += bytes_left - state.bytes_left;
        state.batch
    }

    fn read(&mut self, mut input: &[u8], depth: usize) {
        while input.len() >= HEADER && self.packets_left > 0 {
            self.packets_left -= 1;
            let len = u32::from_be_bytes([input[0], input[1], input[2], input[3]]) as usize;
            let head = u16::from_be_bytes([input[4], input[5]]) as usize;
            let protocol = u16::from_be_bytes([input[6], input[7]]);
            let op = u32::from_be_bytes([input[8], input[9], input[10], input[11]]);
            if head < HEADER || len < head || len > input.len() {
                return;
            }
            let body = &input[head..len];
            input = &input[len..];
            match (op, protocol) {
                (AUTH_REPLY, _) if body.len() <= MAX_JSON => {
                    let ok = body.is_empty()
                        || serde_json::from_slice::<Value>(body).is_ok_and(|v| v["code"] == 0);
                    self.batch.authenticated = Some(ok);
                    if !ok {
                        return;
                    }
                }
                (HEARTBEAT_REPLY, _) if body.len() >= 4 => {
                    // This is popularity, not the displayed online count.
                    self.batch.heartbeat = true;
                }
                (NOTIFICATION, 0) if body.len() <= MAX_JSON => {
                    if let Ok(v) = serde_json::from_slice::<Value>(body) {
                        self.batch.command(&v, self.filters, self.sequence);
                    }
                }
                (NOTIFICATION, 2) if depth < MAX_DEPTH && self.bytes_left > 0 => {
                    let mut inflated = Vec::new();
                    let result = ZlibDecoder::new(body)
                        .take(self.bytes_left as u64 + 1)
                        .read_to_end(&mut inflated);
                    let within_limit = inflated.len() <= self.bytes_left;
                    self.bytes_left = self.bytes_left.saturating_sub(inflated.len());
                    if within_limit && result.is_ok() {
                        self.read(&inflated, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }
}

// Some platforms pause UI ticks without dropping the native window. Bound
// such a session too, including any in-progress handshake or reconnect timer.
async fn subscribe(host: Host, room: u64, feed: Shared, retry: Vec<u64>) {
    let running = listen(host, room, feed.clone(), retry);
    tokio::pin!(running);
    loop {
        let last_poll = match feed.lock() {
            Ok(f) => f.last_poll,
            Err(_) => return,
        };
        let expires = last_poll.unwrap_or_else(Instant::now) + POLL_LEASE;
        tokio::select! {
            _ = &mut running => return,
            _ = time::sleep_until(expires) => {
                let wake = {
                    let Ok(mut f) = feed.lock() else { return };
                    if f.last_poll == last_poll {
                        f.status("suspended");
                        Some(f.wake.clone())
                    } else {
                        None
                    }
                };
                if let Some(wake) = wake {
                    wake.wake();
                    return;
                }
            }
        }
    }
}

async fn listen(host: Host, room: u64, feed: Shared, retry: Vec<u64>) {
    let mut failures = 0;
    let mut server = 0;
    let mut sequence = 0;
    loop {
        update(&feed, |f| f.status("connecting"));
        let result = connect(&host, room, server, &feed, &mut sequence, &mut failures).await;
        if matches!(result, Ok(End::Offline)) {
            update(&feed, |f| f.status("disconnected"));
            return;
        }
        if matches!(result, Ok(End::Renew)) {
            failures = 0;
            continue;
        }
        // Rotate servers and obtain a fresh ticket on each attempt.
        let Some(&seconds) = retry.get(failures) else {
            update(&feed, |f| f.status("error"));
            return;
        };
        failures += 1;
        server = server.wrapping_add(1);
        update(&feed, |f| f.status("connecting"));
        time::sleep(Duration::from_secs(seconds)).await;
    }
}
enum End {
    Offline,
    Renew,
}
async fn connect(
    host: &Host,
    room: u64,
    server: usize,
    feed: &Shared,
    sequence: &mut u64,
    failures: &mut usize,
) -> Result<End> {
    let (info, blocklist) = timeout(HANDSHAKE, async {
        tokio::try_join!(
            call(host, "live.danmuInfo", json!({"roomId":room})),
            call(host, "blocklist.get", json!({}))
        )
    })
    .await?
    .map_err(|_| anyhow::anyhow!("live chat metadata unavailable"))?;
    let info: LiveDanmuInfo = serde_json::from_value(info)?;
    ensure!(
        info.room_id == room && !info.hosts.is_empty(),
        "invalid live room"
    );
    // The offline NativeHost fixture supplies a non-working example ticket
    // and a real DNS name. It must never contact that server.
    if info.token == "fixture-live-danmu-token" {
        return Ok(End::Offline);
    }
    ensure!(
        info.token.len() <= 8192 && info.buvid.len() <= 1024,
        "invalid live chat ticket"
    );
    let filters = Filters::read(&blocklist)?;
    let addresses: Vec<_> = info.hosts.iter().filter_map(endpoint).take(32).collect();
    ensure!(!addresses.is_empty(), "no secure relay available");
    let url = &addresses[server % addresses.len()];
    let mut request = url.as_str().into_client_request()?;
    request.headers_mut().insert(
        "Origin",
        HeaderValue::from_static("https://live.bilibili.com"),
    );
    let mut config = WebSocketConfig::default();
    config.max_frame_size = Some(MAX_WIRE);
    config.max_message_size = Some(MAX_WIRE);
    config.write_buffer_size = 16 * 1024;
    config.max_write_buffer_size = 128 * 1024;
    // The rustls connector verifies the server name and WebPKI chain. Never
    // fall back to the plaintext wsPort even when wssPort is missing.
    let (mut socket, _) = timeout(
        HANDSHAKE,
        connect_async_with_config(request, Some(config), true),
    )
    .await??;
    timeout(
        WRITE,
        socket.send(Message::Binary(authenticate(&info).into())),
    )
    .await??;
    let start = Instant::now();
    let mut beat = time::interval_at(start + BEAT, BEAT);
    beat.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut traffic = Traffic::new();
    let mut connected = false;
    let mut deadline = start + HANDSHAKE;
    let renew_at = start + RENEW;
    loop {
        tokio::select! {
            biased;
            _ = time::sleep_until(renew_at) => {
                let _ = timeout(WRITE, socket.close(None)).await;
                return Ok(End::Renew);
            }
            _ = time::sleep_until(deadline) => anyhow::bail!("live chat timeout"),
            _ = beat.tick(), if connected => {
                let ping = packet(HEARTBEAT, b"[object Object]");
                timeout(WRITE, socket.send(Message::Binary(ping.into()))).await??;
            }
            incoming = socket.next() => {
                let Some(Ok(message)) = incoming else { anyhow::bail!("live chat closed") };
                ensure!(traffic.admit(message.len()), "live chat rate limit");
                match message {
                    Message::Binary(bytes) => {
                        let batch = Decoder::decode(&bytes, &filters, sequence, &mut traffic);
                        if let Some(accepted) = batch.authenticated {
                            ensure!(accepted, "live chat authorization refused");
                            if !connected {
                                connected = true;
                                deadline = Instant::now() + IDLE;
                                update(feed, |f| f.status("connected"));
                            }
                        }
                        if connected {
                            if batch.heartbeat {
                                deadline = Instant::now() + IDLE;
                                // A silent server must exhaust the same retry budget
                                // as a failed handshake, even after the idle timeout.
                                if start.elapsed() >= IDLE {
                                    *failures = 0;
                                }
                            }
                            if batch.online.is_some() || !batch.messages.is_empty() {
                                update(feed, |f| f.apply(batch));
                            }
                        }
                    }
                    Message::Ping(_) => {
                        timeout(WRITE, socket.flush()).await??;
                    }
                    Message::Close(_) => anyhow::bail!("live chat closed"),
                    _ => {}
                }
                // A busy room must not monopolize an executor worker or delay
                // cancellation while a backlog of frames is already buffered.
                tokio::task::yield_now().await;
            }
        }
    }
}

// The overlay only lives on the UI thread. It never holds the socket lock
// while measuring text or replaying a picture.
const MAX_SCROLL: usize = 120;
const CLEARANCE: f32 = 24.;
struct Overlay {
    pending: VecDeque<(std::time::Instant, Value)>,
    bullets: Vec<Bullet>,
    last: Option<std::time::Instant>,
    style: Option<OverlayStyle>,
    fade: crate::motion::ScalarMotion,
}
impl Default for Overlay {
    fn default() -> Self {
        Self {
            pending: VecDeque::new(),
            bullets: Vec::new(),
            last: None,
            style: None,
            fade: crate::motion::ScalarMotion::at(1.),
        }
    }
}
struct Bullet {
    lane: usize,
    x: f32,
    width: f32,
    speed: f32,
    own: bool,
    picture: sk::Picture,
}
#[derive(Clone, Copy, PartialEq)]
struct OverlayStyle {
    w: f32,
    h: f32,
    size: f32,
    line: f32,
    lanes: usize,
    speed: f32,
    opacity: f32,
    prevent_overlap: bool,
    block_scroll: bool,
}
impl OverlayStyle {
    fn read(settings: &Value, w: f32, h: f32, reduced: bool) -> Self {
        let dm = &settings["danmaku"];
        let num = |key: &str, fallback: f32| dm[key].as_f64().map_or(fallback, |n| n as f32);
        let base = num("fontSize", 20.).clamp(14., 28.);
        let size = (base * (base / 25.).clamp(0.75, 1.35))
            .round()
            .clamp(12., 36.);
        let line = (base * 1.38).round();
        let area = num("area", 0.5).clamp(0.25, 1.);
        Self {
            w,
            h,
            size,
            line,
            lanes: ((h * area / line).floor() as usize).clamp(1, MAX_SCROLL),
            speed: num("speed", 1.).clamp(0.6, 1.6) * if reduced { 0.65 } else { 1. },
            opacity: num("opacity", 0.85).clamp(0.2, 1.),
            prevent_overlap: dm["preventOverlap"] != false,
            block_scroll: dm["blockScroll"] == true,
        }
    }
}
impl Overlay {
    fn lane(&self, style: OverlayStyle, speed: f32, own: bool) -> Option<usize> {
        let mut best = (0, f32::NEG_INFINITY);
        for row in 0..style.lanes {
            let Some(last) = self
                .bullets
                .iter()
                .filter(|b| b.lane == row)
                .max_by(|a, b| (a.x + a.width).total_cmp(&(b.x + b.width)))
            else {
                return Some(row);
            };
            let right = last.x + last.width;
            let gap = style.w - right;
            if gap >= CLEARANCE
                && speed * (right / last.speed.max(1.)).max(0.) <= style.w - CLEARANCE
            {
                return Some(row);
            }
            if gap > best.1 {
                best = (row, gap);
            }
        }
        (own || !style.prevent_overlap).then_some(best.0)
    }
    fn spawn(&mut self, fonts: &FontCollection, style: OverlayStyle, msg: &Value) {
        let own = msg["isSelf"] == true;
        if (style.block_scroll && !own) || self.bullets.len() >= MAX_SCROLL {
            return;
        }
        let Some(text) = msg["text"].as_str() else {
            return;
        };
        let text = text.replace(['\r', '\n'], " ");
        let rgb = msg["color"]
            .as_str()
            .and_then(|s| s.strip_prefix('#'))
            .and_then(|v| u32::from_str_radix(v, 16).ok())
            .unwrap_or(0xffffff);
        let alpha = |n: f32| (style.opacity * n).round() as u8;
        let mut foreground = sk::Paint::default();
        foreground
            .set_anti_alias(true)
            .set_color(sk::Color::from(rgb | 0xff000000).with_a(alpha(255.)));
        let paragraph = |paint: &sk::Paint| {
            let mut text_style = TextStyle::new();
            text_style
                .set_font_families(crate::bindings::stage_surface::FONT_FAMILIES)
                .set_font_style(sk::FontStyle::new(
                    600.into(),
                    sk::font_style::Width::NORMAL,
                    sk::font_style::Slant::Upright,
                ))
                .set_locale("zh-CN")
                .set_font_size(style.size)
                .set_foreground_paint(paint);
            let mut p = ParagraphStyle::new();
            p.set_text_style(&text_style)
                .set_apply_rounding_hack(false)
                .set_max_lines(1);
            let mut para = ParagraphBuilder::new(&p, fonts.clone())
                .add_text(&text)
                .build();
            para.layout(16384.);
            para
        };
        let fill = paragraph(&foreground);
        let width = fill.longest_line().ceil();
        let speed = (style.w + width) / 7.5 * style.speed;
        let Some(lane) = self.lane(style, speed, own) else {
            return;
        };
        let mut outline = sk::Paint::default();
        outline
            .set_anti_alias(true)
            .set_stroke(true)
            .set_stroke_join(sk::PaintJoin::Round)
            .set_stroke_width((style.size * 0.11).round().max(2.))
            .set_color(sk::Color::BLACK.with_a(alpha(216.75)));
        let mut recorder = sk::PictureRecorder::new();
        let canvas = recorder.begin_recording(
            sk::Rect::from_xywh(-10., -6., width + 20., style.size + 14.),
            false,
        );
        let point = (0., (style.size - fill.height()) * 0.5);
        paragraph(&outline).paint(canvas, point);
        fill.paint(canvas, point);
        if own {
            let r = style.size / 2. + 3.;
            outline
                .set_stroke_width(1.25)
                .set_color(sk::Color::from_argb(alpha(224.4), 242, 243, 245));
            canvas.draw_round_rect(
                sk::Rect::from_xywh(-8., -3., width + 16., style.size + 6.),
                r,
                r,
                &outline,
            );
        }
        if let Some(picture) = recorder.finish_recording_as_picture(None) {
            self.bullets.push(Bullet {
                lane,
                x: style.w,
                width,
                speed,
                own,
                picture,
            });
        }
    }

    fn adapt_style(&mut self, old: OverlayStyle, next: OverlayStyle) {
        if next.block_scroll && !old.block_scroll {
            self.bullets.retain(|b| b.own);
        }
        let width_scale = if old.w > 0. { next.w / old.w } else { 1. };
        let speed_scale = if old.speed > 0. {
            next.speed / old.speed
        } else {
            1.
        };
        let lanes = next.lanes.max(1);
        for bullet in &mut self.bullets {
            if (width_scale - 1.).abs() > 1e-3 {
                bullet.x *= width_scale;
            }
            if (speed_scale - 1.).abs() > 1e-3 {
                bullet.speed *= speed_scale;
            }
            if bullet.lane >= lanes {
                bullet.lane %= lanes;
            }
        }
    }
}
impl LiveChat {
    /// A connected room can be silent for minutes. Never schedule overlay
    /// frames merely because the session has enabled comments.
    pub fn moving(&self, settings: &Value) -> bool {
        self.active.as_ref().is_some_and(|s| {
            let layer = s.overlay.borrow();
            if layer.pending.is_empty() && layer.bullets.is_empty() {
                return false;
            }
            (s.enabled && settings["showDanmaku"] == true) || layer.fade.active()
        })
    }

    pub fn enabled(&self) -> bool {
        self.active.as_ref().is_some_and(|s| s.enabled)
    }
    pub(crate) fn toggle(&mut self, program: &Program) -> crate::model::Result<()> {
        if let Some(active) = self.active.as_mut() {
            active.enabled = program
                .social(&json!({"type":"liveToggle","room":room_id(active.room)}))
                .map_err(|_| "弹幕开关操作失败")?;
            let overlay = active.overlay.get_mut();
            overlay.pending.clear();
            overlay.fade.to(if active.enabled { 1. } else { 0. }, false);
        }
        Ok(())
    }
    /// Called with the same clipped, local canvas as the video surface.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        canvas: &sk::Canvas,
        fonts: &FontCollection,
        w: f32,
        h: f32,
        settings: &Value,
        paused: bool,
        reduced: bool,
    ) {
        let Some(active) = self.active.as_ref() else {
            return;
        };
        let mut overlay = active.overlay.borrow_mut();
        let visible = active.enabled && settings["showDanmaku"] == true;
        overlay.fade.to(if visible { 1. } else { 0. }, reduced);
        let now = crate::motion::now();
        let alpha = overlay.fade.step(
            now,
            crate::motion::MICRO,
            crate::motion::Curve::Smooth,
            reduced,
        );
        if w <= 0. || h <= 0. || (!visible && alpha <= 1e-3) {
            overlay.pending.clear();
            overlay.bullets.clear();
            overlay.last = None;
            return;
        }
        let style = OverlayStyle::read(settings, w, h, reduced);
        if let Some(old) = overlay.style
            && old != style
        {
            overlay.adapt_style(old, style);
        }
        overlay.style = Some(style);
        let elapsed = overlay.last.replace(now).map_or(0., |t| {
            now.saturating_duration_since(t).as_secs_f32().min(0.1)
        });
        if paused {
            overlay.pending.clear();
        } else {
            for bullet in &mut overlay.bullets {
                bullet.x -= elapsed * bullet.speed;
            }
            overlay.bullets.retain(|b| b.x + b.width >= -16.);
            if visible {
                // Bound shaping and picture recording per frame even in a burst.
                for _ in 0..8 {
                    let Some((arrival, msg)) = overlay.pending.pop_front() else {
                        break;
                    };
                    if now.saturating_duration_since(arrival) <= Duration::from_millis(1500) {
                        overlay.spawn(fonts, style, &msg);
                    }
                }
            }
        }
        let fade_paint = (alpha < 0.999).then(|| {
            let mut paint = sk::Paint::default();
            paint.set_alpha_f(alpha.clamp(0., 1.));
            paint
        });
        for bullet in &overlay.bullets {
            canvas.draw_picture(
                &bullet.picture,
                Some(&sk::Matrix::translate((
                    bullet.x,
                    4. + bullet.lane as f32 * style.line,
                ))),
                fade_paint.as_ref(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    fn wrap(bytes: &[u8], version: u16) -> Vec<u8> {
        let mut frame = packet(NOTIFICATION, bytes);
        frame[6..8].copy_from_slice(&version.to_be_bytes());
        frame
    }
    fn notification(data: Value) -> Vec<u8> {
        wrap(data.to_string().as_bytes(), 0)
    }
    fn compress(raw: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(raw).unwrap();
        wrap(&encoder.finish().unwrap(), 2)
    }
    fn decode(raw: &[u8]) -> Batch {
        Decoder::decode(
            raw,
            &Filters::read(&json!({})).unwrap(),
            &mut 0,
            &mut Traffic::new(),
        )
    }
    #[tokio::test]
    async fn leaving_a_room_aborts_a_blocked_task() {
        let (notify, stopped) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            std::future::pending::<()>().await;
            let _ = notify.send(());
        });
        let session = Session {
            room: 42,
            task,
            feed: Shared::default(),
            publish_at: Instant::now(),
            enabled: true,
            overlay: RefCell::default(),
        };
        drop(session);
        assert!(
            timeout(Duration::from_secs(1), stopped)
                .await
                .unwrap()
                .is_err()
        );
    }

    #[test]
    fn incremental_publish_keeps_only_new_rows_and_caps_history() {
        let mut feed = Feed::default();
        let mut page = Page::default();
        for i in 0..HISTORY {
            feed.push(json!({"id":i}));
        }
        feed.publish(&mut page, true);
        feed.push(json!({"id":HISTORY}));
        feed.publish(&mut page, false);
        feed.status("disconnected");
        feed.publish(&mut page, false);
        let messages = page.extra["messages"].as_array().unwrap();
        assert_eq!(messages.len(), HISTORY);
        assert_eq!(messages[0]["id"], 1);
        assert_eq!(messages[HISTORY - 1]["id"], HISTORY);
        assert_eq!(feed.unpublished, 0);
    }

    #[tokio::test]
    async fn owner_room_session_preserves_history_across_network_and_rejects_late_echo() {
        use miaobb_native_host::{HostConfig, NativeHost};
        let dir = tempfile::tempdir().unwrap();
        let host = NativeHost::new(HostConfig {
            data_dir: dir.path().to_owned(),
            platform: "desktop".into(),
            source_mode: Some("fixture".into()),
        })
        .await
        .unwrap();
        let owner = crate::script::Script::new().unwrap().program();
        let mut chat = LiveChat::default();
        let mut page = std::rc::Rc::new(Page {
            extra: json!({"room":{"roomId":42,"liveStatus":1}}),
            ..Default::default()
        });
        let route = Route::new("live", json!({"roomId":42}));
        let runtime = Handle::current();
        assert!(
            chat.poll(&owner, &host, &runtime, &route, &mut page)
                .unwrap()
        );
        let previous = chat.active.as_ref().unwrap().feed.clone();
        let payload = json!({"roomId":42,"msg":"  测试  "});
        let post = prepare(&owner, &payload).unwrap();
        assert_eq!(
            send(&host, payload.clone(), post).await.unwrap(),
            "弹幕已发送"
        );
        chat.sent(&owner, &Value::Null, &payload).unwrap();
        chat.network_changed(false);
        chat.poll(&owner, &host, &runtime, &route, &mut page)
            .unwrap();
        chat.network_changed(true);
        assert!(
            chat.poll(&owner, &host, &runtime, &route, &mut page)
                .unwrap()
        );
        assert!(!Arc::ptr_eq(&previous, &chat.active.as_ref().unwrap().feed));
        assert_eq!(page.extra["messages"][0]["text"], "测试");
        std::rc::Rc::make_mut(&mut page).extra["room"]["roomId"] = json!(43);
        let next = Route::new("live", json!({"roomId":43}));
        chat.poll(&owner, &host, &runtime, &next, &mut page)
            .unwrap();
        chat.sent(&owner, &Value::Null, &payload).unwrap();
        assert!(
            chat.active
                .as_ref()
                .unwrap()
                .feed
                .lock()
                .unwrap()
                .messages
                .is_empty()
        );
        chat.poll(&owner, &host, &runtime, &Route::root("home"), &mut page)
            .unwrap();
        assert!(chat.active.is_none());
        assert!(chat.next_deadline().is_none());
    }

    #[test]
    fn relay_is_verified_wss_only() {
        let mut server = LiveDanmuHost {
            host: "broadcastlv.chat.bilibili.com".into(),
            ws_port: 2244,
            ..Default::default()
        };
        assert_eq!(
            endpoint(&server).as_deref(),
            Some("wss://broadcastlv.chat.bilibili.com:443/sub")
        );
        server.wss_port = 443;
        for host in [
            "",
            "127.0.0.1",
            "ws://a.bilibili.com",
            "x@chat.bilibili.com",
            "a..bilibili.com",
            "chat.bilibili.com.example.org",
            "chat.bilibili.com:80/other.bilibili.com",
        ] {
            server.host = host.into();
            assert_eq!(endpoint(&server), None);
        }
    }
    #[test]
    fn authorization_packet_and_heartbeat_are_big_endian() {
        let info = LiveDanmuInfo {
            room_id: 1234,
            uid: 9,
            token: "test ticket".into(),
            buvid: "test device".into(),
            ..Default::default()
        };
        let frame = authenticate(&info);
        assert_eq!(&frame[0..4], &(frame.len() as u32).to_be_bytes());
        assert_eq!(&frame[4..16], &[0, 16, 0, 1, 0, 0, 0, 7, 0, 0, 0, 1]);
        let body: Value = serde_json::from_slice(&frame[16..]).unwrap();
        assert_eq!(
            body,
            json!({"uid":9,"roomid":1234,"protover":2,"type":2,"platform":"web","key":"test ticket","buvid":"test device"})
        );
        assert_eq!(&packet(HEARTBEAT, b"[object Object]")[8..12], &[0, 0, 0, 2]);
        assert_eq!(
            decode(&packet(AUTH_REPLY, br#"{"code":-101}"#)).authenticated,
            Some(false)
        );
    }
    #[test]
    fn concatenated_and_nested_messages_preserve_order_and_typed_events() {
        let dm = notification(
            json!({"cmd":"DANMU_MSG:4:0:2","info":[[0,1,25,0x00dd66,1710000000u64],"  现场好听！  ",[10086,"听众A"]]}),
        );
        let sc = notification(
            json!({"cmd":"SUPER_CHAT_MESSAGE_JPN","data":{"user_info":{"uid":"123","uname":"听众B"},"message":"谢谢","price":"99.5","id":"477","start_time":1700123456789u64}}),
        );
        let count = notification(json!({"cmd":"ONLINE_RANK_COUNT","data":{"count":18420}}));
        let raw = [
            packet(AUTH_REPLY, br#"{"code":0}"#),
            compress(&[dm, compress(&[sc, count].concat())].concat()),
            packet(HEARTBEAT_REPLY, &9999u32.to_be_bytes()),
        ]
        .concat();
        let batch = decode(&raw);
        assert_eq!(batch.authenticated, Some(true));
        assert!(batch.heartbeat);
        assert_eq!(batch.online, Some(18420));
        assert_eq!(batch.messages.len(), 2);
        assert_eq!(batch.messages[0]["color"], "#00dd66");
        assert_eq!(batch.messages[0]["timestamp"], 1710000000000u64);
        assert_eq!(batch.messages[0]["text"], "现场好听！");
        assert_eq!(batch.messages[1]["price"], 100);
        assert_eq!(batch.messages[1]["id"], "live-sc-477");
        assert_eq!(batch.messages[1]["timestamp"], 1700123456789u64);
    }
    #[test]
    fn apply_filters_before_trimming_history() {
        let filters = Filters::read(&json!({
            "ups": [{"mid": "17"}],
            "keywords": [{"pattern":"spam"},{"pattern":"foo.?bar","isRegex":true},{"pattern":"[","isRegex":true}]
        })).unwrap();
        let mut notifications = Vec::new();
        for (uid, text) in [(17, "blocked"), (18, "SPAM!"), (19, "foo bar")] {
            notifications.extend(notification(
                json!({"cmd":"DANMU_MSG","info":[[],text,[uid]]}),
            ));
        }
        let mut sequence = 0;
        let blocked = Decoder::decode(&notifications, &filters, &mut sequence, &mut Traffic::new());
        assert!(blocked.messages.is_empty());
        let mut feed = Feed::default();
        for i in 1..=235 {
            let raw =
                notification(json!({"cmd":"DANMU_MSG","info":[[],format!("弹幕消息 {i}"),[10]]}));
            feed.apply(Decoder::decode(
                &raw,
                &filters,
                &mut sequence,
                &mut Traffic::new(),
            ));
        }
        assert_eq!(feed.messages.len(), HISTORY);
        assert_eq!(feed.messages[0]["text"], "弹幕消息 36");
        assert_eq!(feed.messages[HISTORY - 1]["text"], "弹幕消息 235");
        assert_eq!(feed.messages[HISTORY - 1]["uname"], "观众");
        assert_eq!(feed.unpublished, HISTORY);
    }
    #[test]
    fn decoder_enforces_shared_limits_and_handles_bad_frames() {
        let valid = notification(json!({"cmd":"WATCHED_CHANGE","data":{"num":27}}));
        let invalid = wrap(&[1, 2, 3, 4], 2);
        let mut nested = valid.clone();
        for _ in 0..MAX_DEPTH {
            nested = compress(&nested);
        }
        assert_eq!(decode(&nested).online, Some(27));
        assert_eq!(decode(&compress(&nested)).online, None);
        assert_eq!(decode(&[invalid, valid.clone()].concat()).online, Some(27));
        assert_eq!(decode(&valid[..valid.len() - 1]).online, None);
        assert_eq!(
            decode(&[vec![0; HEADER], valid.clone()].concat()).online,
            None
        );
        assert_eq!(
            decode(&[vec![255; HEADER], valid.clone()].concat()).online,
            None
        );
        let many = packet(HEARTBEAT_REPLY, &[0; 4]).repeat(MAX_PACKETS);
        assert_eq!(decode(&[many, valid.clone()].concat()).online, None);
        let shared = [compress(&vec![0; MAX_INFLATED]), compress(&valid)].concat();
        assert_eq!(decode(&shared).online, None);
        let mut too_large = valid;
        too_large.resize(MAX_INFLATED + 1, 0);
        assert_eq!(decode(&compress(&too_large)).online, None);
    }
    #[test]
    fn reject_oversized_messages_and_limit_expansion_across_frames() {
        let mut wire = notification(json!({"cmd":"WATCHED_CHANGE","data":{"num":7}}));
        wire.resize(MAX_WIRE + 1, 0);
        assert_eq!(decode(&wire).online, None);
        let huge =
            notification(json!({"cmd":"DANMU_MSG","info":[[],"x".repeat(MAX_DANMAKU_TEXT+1),[]]}));
        assert!(decode(&huge).messages.is_empty());
        let mut traffic = Traffic::new();
        traffic.inflated = 4 * MAX_INFLATED - 8;
        let event = compress(&notification(
            json!({"cmd":"WATCHED_CHANGE","data":{"num":7}}),
        ));
        let filters = Filters::read(&Value::Null).unwrap();
        let decoded = Decoder::decode(&event, &filters, &mut 0, &mut traffic);
        assert_eq!(decoded.online, None);
        assert_eq!(traffic.inflated, 4 * MAX_INFLATED);
        traffic.since = Instant::now();
        assert!(!traffic.admit(1));
        traffic.since -= Duration::from_secs(2);
        assert!(traffic.admit(1));
    }
    #[test]
    fn user_posts_are_trimmed_and_validated_without_network_io() {
        let owner = crate::script::Script::new().unwrap().program();
        let post = |msg: &str| prepare(&owner, &json!({"roomId":99,"msg":msg}));
        assert_eq!(message(&json!({"msg":"  现场  "})), "现场");
        assert!(post("  现场  ").is_ok());
        assert!(post(" ").is_err());
        assert!(post(&"弹".repeat(40)).is_ok());
        assert!(post(&"弹".repeat(41)).is_err());
        assert!(post(&"🐈".repeat(40)).is_ok());
        assert!(post(&"🐈".repeat(41)).is_err());
    }

    #[tokio::test]
    async fn overlay_uses_frame_clock_retains_bullets_on_resize_and_fades_on_toggle() {
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(sk::FontMgr::new(), None);
        let mut surface = sk::surfaces::raster_n32_premul((640, 360)).unwrap();
        let settings = json!({"showDanmaku": true});
        let t0 = std::time::Instant::now();
        let task = tokio::spawn(std::future::pending::<()>());
        let mut chat = LiveChat {
            active: Some(Session {
                room: 99,
                task,
                feed: Shared::default(),
                publish_at: Instant::now(),
                enabled: true,
                overlay: RefCell::new(Overlay::default()),
            }),
            ..Default::default()
        };
        chat.active
            .as_mut()
            .unwrap()
            .overlay
            .get_mut()
            .pending
            .push_back((t0, json!({"text":"测试弹幕","color":"#ffffff"})));
        {
            let _f = crate::motion::Frame::at(t0);
            chat.paint(
                surface.canvas(),
                &fonts,
                640.,
                360.,
                &settings,
                false,
                false,
            );
        }
        assert_eq!(
            chat.active.as_ref().unwrap().overlay.borrow().bullets.len(),
            1
        );
        let x0 = chat.active.as_ref().unwrap().overlay.borrow().bullets[0].x;
        // Advance frame clock by 50 ms and resize viewport: bullet must stay alive and advance.
        {
            let _f = crate::motion::Frame::at(t0 + Duration::from_millis(50));
            chat.paint(
                surface.canvas(),
                &fonts,
                800.,
                450.,
                &settings,
                false,
                false,
            );
        }
        let bullets_after_resize = chat.active.as_ref().unwrap().overlay.borrow().bullets.len();
        assert_eq!(bullets_after_resize, 1);
        let x1 = chat.active.as_ref().unwrap().overlay.borrow().bullets[0].x;
        assert!(x1 < x0 * (800. / 640.));
        // Toggle off: smoothly fades out over 120 ms rather than wiping immediately.
        let owner = crate::script::Script::new().unwrap().program();
        let plan: Value = owner
            .social(
                &json!({"type":"liveChat","requested":true,"live":true,"room":"99",
           "active":"","fresh":true,"finished":false,"status":"","refresh":false,"offline":false}),
            )
            .unwrap();
        assert_eq!(plan["action"], "start");
        chat.toggle(&owner).unwrap();
        assert!(chat.moving(&settings));
        {
            let _f = crate::motion::Frame::at(t0 + Duration::from_millis(60));
            chat.paint(
                surface.canvas(),
                &fonts,
                800.,
                450.,
                &settings,
                false,
                false,
            );
        }
        {
            let _f = crate::motion::Frame::at(t0 + Duration::from_millis(90));
            chat.paint(
                surface.canvas(),
                &fonts,
                800.,
                450.,
                &settings,
                false,
                false,
            );
        }
        let mid_alpha = chat.active.as_ref().unwrap().overlay.borrow().fade.value;
        assert!(
            mid_alpha > 0. && mid_alpha < 1.,
            "expected mid-fade alpha, got {mid_alpha}"
        );
        assert_eq!(
            chat.active.as_ref().unwrap().overlay.borrow().bullets.len(),
            1
        );
        // After 120 ms fade-out completes, bullets clear and moving() stops.
        for step in 1..=6 {
            let _f = crate::motion::Frame::at(t0 + Duration::from_millis(90 + step * 30));
            chat.paint(
                surface.canvas(),
                &fonts,
                800.,
                450.,
                &settings,
                false,
                false,
            );
        }
        assert!(
            chat.active
                .as_ref()
                .unwrap()
                .overlay
                .borrow()
                .bullets
                .is_empty()
        );
        assert!(!chat.moving(&settings));
    }
}
