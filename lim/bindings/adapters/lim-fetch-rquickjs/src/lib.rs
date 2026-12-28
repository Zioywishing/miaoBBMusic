//! Independent QuickJS (`rquickjs 0.15`) adapter for `lim-fetch`.
//!
//! Strictly adheres to LIM's M×N zero-reverse-dependency boundary:
//! - Depends ONLY on `lim-rquickjs` and `lim-fetch`.
//! - Installs global `__lim_fetch` via [`install`].
//! - Enforces global per-frame byte & event budgets across all active requests (round-robin fair
//!   scheduling), end-to-end RFC 9110 Range validation, cross-thread host wakeups, and destructive
//!   cancellation (purging already-queued events for cancelled requests).

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use lim_fetch::{
    ByteChunk, ByteRange, ContentRange, FetchBackend, FetchError, FetchHandle, Header, Method,
    PlatformFetchBackend, RangeOutcome, RedirectPolicy, Request, RequestBody, ResponseHead,
    validate_range_response,
};
use lim_rquickjs::rquickjs::{Array, ArrayBuffer, Ctx, Exception, Function, Object, TypedArray, Value};

/// Global per-tick dispatch budget across all active fetch streams (prevents 120Hz frame stalls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchDrainBudget {
    /// Maximum total response body bytes delivered across all streams in one tick.
    pub max_bytes: usize,
    /// Maximum total fetch events delivered across all streams in one tick.
    pub max_events: usize,
}

impl Default for FetchDrainBudget {
    fn default() -> Self {
        Self {
            max_bytes: 512 * 1024,
            max_events: 64,
        }
    }
}

type WakeupHook = Arc<dyn Fn() + Send + Sync>;

struct ActiveFetch {
    handle: FetchHandle,
    head_delivered: bool,
    requested_range: Option<ByteRange>,
}

/// Event emitted from a streaming HTTP request to QuickJS.
#[derive(Debug, Clone)]
pub enum FetchAdapterEvent {
    /// Response headers arrived (with optional RFC 9110 Range validation outcome).
    Head {
        /// Request identifier.
        id: u64,
        /// HTTP response head.
        head: ResponseHead,
        /// Range validation outcome when the request carried a `range`.
        range_outcome: Option<Result<RangeOutcome, String>>,
    },
    /// Ordered body byte chunk.
    Chunk {
        /// Request identifier.
        id: u64,
        /// Owned immutable response bytes.
        data: ByteChunk,
    },
    /// Clean EOF reached.
    Done {
        /// Request identifier.
        id: u64,
    },
    /// Transport, protocol, timeout, or cancellation error.
    Error {
        /// Request identifier.
        id: u64,
        /// Stable domain error code.
        code: &'static str,
        /// Human-readable error message.
        message: String,
    },
}

impl FetchAdapterEvent {
    fn id(&self) -> u64 {
        match self {
            Self::Head { id, .. }
            | Self::Chunk { id, .. }
            | Self::Done { id }
            | Self::Error { id, .. } => *id,
        }
    }
}

/// Retained streaming HTTP fetch store shared between the Rust host loop and QuickJS.
pub struct FetchAdapterStore {
    backend: Rc<dyn FetchBackend>,
    wakeup: Option<WakeupHook>,
    active: HashMap<u64, ActiveFetch>,
    order: VecDeque<u64>,
    queued_events: VecDeque<FetchAdapterEvent>,
    next_id: u64,
}

impl Default for FetchAdapterStore {
    fn default() -> Self {
        Self::new()
    }
}

impl FetchAdapterStore {
    /// Creates a store backed by [`PlatformFetchBackend`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_backend(PlatformFetchBackend::new())
    }

    /// Creates a store with an explicit [`FetchBackend`] (e.g. `MockFetchBackend` in tests).
    #[must_use]
    pub fn with_backend(backend: impl FetchBackend + 'static) -> Self {
        Self {
            backend: Rc::new(backend),
            wakeup: None,
            active: HashMap::new(),
            order: VecDeque::new(),
            queued_events: VecDeque::new(),
            next_id: 1,
        }
    }

    /// Installs a cross-thread wakeup hook attached to every active and future [`FetchHandle`].
    pub fn set_wakeup_hook(&mut self, wakeup: Option<WakeupHook>) {
        self.wakeup = wakeup.clone();
        for entry in self.active.values() {
            entry.handle.set_wakeup_hook(wakeup.clone());
        }
    }

    /// Returns the number of currently active (non-terminal) fetch requests.
    #[inline]
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Returns `true` if any fetch requests are active or have unread queued events.
    #[inline]
    #[must_use]
    pub fn has_pending(&self) -> bool {
        !self.active.is_empty() || !self.queued_events.is_empty()
    }

    /// Polls active handles fairly (round-robin) up to `budget` and appends ready events into
    /// the internal queue. Returns `true` if any events are queued after polling.
    pub fn poll_into_queue(&mut self, budget: FetchDrainBudget) -> bool {
        let max_events = budget.max_events.max(1);
        let max_bytes = budget.max_bytes.max(1);
        let mut produced_events = 0usize;
        let mut produced_bytes = 0usize;
        let mut stalled_turns = 0usize;

        while produced_events < max_events && produced_bytes < max_bytes {
            let live_count = self.order.len();
            if live_count == 0 || stalled_turns >= live_count {
                break;
            }
            let Some(id) = self.order.pop_front() else {
                break;
            };
            let Some(entry) = self.active.get_mut(&id) else {
                continue;
            };

            let mut progressed = false;
            let mut terminal = false;

            if !entry.head_delivered {
                if let Some(res) = entry.handle.try_response_head() {
                    progressed = true;
                    match res {
                        Ok(head) => {
                            entry.head_delivered = true;
                            let range_outcome = entry.requested_range.as_ref().map(|req_range| {
                                validate_range_response(req_range, &head)
                                    .map_err(|e| e.to_string())
                            });
                            self.queued_events.push_back(FetchAdapterEvent::Head {
                                id,
                                head,
                                range_outcome,
                            });
                            produced_events += 1;
                        }
                        Err(err) => {
                            terminal = true;
                            self.queued_events.push_back(FetchAdapterEvent::Error {
                                id,
                                code: fetch_error_code(&err),
                                message: err.to_string(),
                            });
                            produced_events += 1;
                        }
                    }
                }
            } else if let Some(res) = entry.handle.try_next_chunk() {
                progressed = true;
                match res {
                    Ok(Some(chunk)) => {
                        produced_bytes = produced_bytes.saturating_add(chunk.len());
                        self.queued_events
                            .push_back(FetchAdapterEvent::Chunk { id, data: chunk });
                        produced_events += 1;
                    }
                    Ok(None) => {
                        terminal = true;
                        self.queued_events.push_back(FetchAdapterEvent::Done { id });
                        produced_events += 1;
                    }
                    Err(err) => {
                        terminal = true;
                        self.queued_events.push_back(FetchAdapterEvent::Error {
                            id,
                            code: fetch_error_code(&err),
                            message: err.to_string(),
                        });
                        produced_events += 1;
                    }
                }
            }

            if terminal {
                self.active.remove(&id);
                stalled_turns = 0;
            } else {
                self.order.push_back(id);
                if progressed {
                    stalled_turns = 0;
                } else {
                    stalled_turns += 1;
                }
            }
        }

        !self.queued_events.is_empty()
    }

    /// Cancels `id` immediately and purges any queued-but-undispatched events for `id`.
    pub fn cancel(&mut self, id: u64) -> bool {
        let removed_active = if let Some(entry) = self.active.remove(&id) {
            entry.handle.cancel();
            true
        } else {
            false
        };
        self.order.retain(|&x| x != id);
        let before = self.queued_events.len();
        self.queued_events.retain(|ev| ev.id() != id);
        removed_active || self.queued_events.len() != before
    }

    /// Cancels all active requests and purges all queued events cleanly on teardown.
    pub fn cancel_all(&mut self) {
        for (_, entry) in self.active.drain() {
            entry.handle.cancel();
        }
        self.order.clear();
        self.queued_events.clear();
    }

    fn drain_queued(&mut self, max_events: usize) -> Vec<FetchAdapterEvent> {
        let count = self.queued_events.len().min(max_events.max(1));
        self.queued_events.drain(..count).collect()
    }
}

fn fetch_error_code(err: &FetchError) -> &'static str {
    match err {
        FetchError::InvalidUrl(_) => "InvalidUrl",
        FetchError::InvalidHeader(_) => "InvalidHeader",
        FetchError::InvalidRange(_) => "InvalidRange",
        FetchError::Cancelled => "Cancelled",
        FetchError::Timeout => "Timeout",
        FetchError::Network(_) => "Network",
        FetchError::Protocol(_) => "Protocol",
        FetchError::Unsupported(_) => "Unsupported",
    }
}

fn throw_js<'js>(ctx: &Ctx<'js>, msg: impl AsRef<str>) -> lim_rquickjs::rquickjs::Error {
    Exception::throw_message(ctx, msg.as_ref())
}

fn require_string(val: &Value<'_>, field: &str) -> Result<String, String> {
    let Some(s) = val.as_string() else {
        return Err(format!(
            "TypeMismatch: expected string for '{field}', got {:?}",
            val.type_of()
        ));
    };
    s.to_string().map_err(|e| format!("JsError: {e}"))
}

fn parse_u64(val: &Value<'_>, field: &str) -> Result<u64, String> {
    if let Some(i) = val.as_int()
        && i >= 0
    {
        return Ok(i as u64);
    }
    if let Some(f) = val.as_float()
        && f.is_finite()
        && f.fract() == 0.0
        && (0.0..=9_007_199_254_740_991.0).contains(&f)
    {
        return Ok(f as u64);
    }
    Err(format!(
        "TypeMismatch: expected safe non-negative integer for '{field}', got {:?}",
        val.type_of()
    ))
}

fn read_body_bytes<'js>(val: Value<'js>) -> Result<Vec<u8>, String> {
    if let Some(s) = val.as_string() {
        return Ok(s.to_string().map_err(|e| format!("JsError: {e}"))?.into_bytes());
    }
    if let Ok(ta) = TypedArray::<u8>::from_value(val.clone()) {
        // SAFETY: No JS executes while the slice is borrowed; immediately copied to owned Vec.
        #[allow(unsafe_code)]
        let slice = unsafe { ta.as_bytes() }
            .ok_or_else(|| "InvalidSpec: Uint8Array body is detached".to_string())?;
        return Ok(slice.to_vec());
    }
    if let Some(ab) = ArrayBuffer::from_value(val) {
        // SAFETY: No JS executes while the slice is borrowed; immediately copied to owned Vec.
        #[allow(unsafe_code)]
        let slice = unsafe { ab.as_bytes() }
            .ok_or_else(|| "InvalidSpec: ArrayBuffer body is detached".to_string())?;
        return Ok(slice.to_vec());
    }
    Err("TypeMismatch: expected string, Uint8Array, or ArrayBuffer for 'body'".to_string())
}

fn parse_method(val: &Value<'_>) -> Result<Method, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(Method::Get);
    }
    let s = require_string(val, "method")?;
    match s.to_ascii_uppercase().as_str() {
        "GET" => Ok(Method::Get),
        "HEAD" => Ok(Method::Head),
        "POST" => Ok(Method::Post),
        "PUT" => Ok(Method::Put),
        "DELETE" => Ok(Method::Delete),
        "PATCH" => Ok(Method::Patch),
        other => Err(format!("InvalidSpec: unsupported HTTP method '{other}'")),
    }
}

fn parse_range(val: &Value<'_>) -> Result<Option<ByteRange>, String> {
    if val.is_undefined() || val.is_null() {
        return Ok(None);
    }
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected object for 'range'".to_string());
    };
    let from_v: Value<'_> = obj.get("from").map_err(|e| format!("JsError: {e}"))?;
    if !from_v.is_undefined() && !from_v.is_null() {
        return Ok(Some(ByteRange::From(parse_u64(&from_v, "range.from")?)));
    }
    let suffix_v: Value<'_> = obj.get("suffix").map_err(|e| format!("JsError: {e}"))?;
    if !suffix_v.is_undefined() && !suffix_v.is_null() {
        return Ok(Some(ByteRange::Suffix(parse_u64(&suffix_v, "range.suffix")?)));
    }
    let start_v: Value<'_> = obj.get("start").map_err(|e| format!("JsError: {e}"))?;
    let end_v: Value<'_> = obj.get("end").map_err(|e| format!("JsError: {e}"))?;
    if !start_v.is_undefined() && !start_v.is_null() && !end_v.is_undefined() && !end_v.is_null() {
        return Ok(Some(ByteRange::Inclusive {
            start: parse_u64(&start_v, "range.start")?,
            end: parse_u64(&end_v, "range.end")?,
        }));
    }
    Err("InvalidSpec: range must specify { from }, { suffix }, or { start, end }".to_string())
}

fn parse_redirect(val: &Value<'_>) -> Result<RedirectPolicy, String> {
    if val.is_undefined() || val.is_null() {
        #[cfg(target_arch = "wasm32")]
        return Ok(RedirectPolicy::PlatformManaged);
        #[cfg(not(target_arch = "wasm32"))]
        return Ok(RedirectPolicy::default());
    }
    if let Some(s) = val.as_string() {
        let s = s.to_string().map_err(|e| format!("JsError: {e}"))?;
        return match s.as_str() {
            "manual" => Ok(RedirectPolicy::Manual),
            "platform" | "follow" => Ok(RedirectPolicy::PlatformManaged),
            other => Err(format!("InvalidSpec: unknown redirect policy '{other}'")),
        };
    }
    if let Some(obj) = val.as_object() {
        let max_v: Value<'_> = obj
            .get("maxRedirects")
            .map_err(|e| format!("JsError: {e}"))?;
        let n = parse_u64(&max_v, "redirect.maxRedirects")?;
        let max_redirects =
            u8::try_from(n).map_err(|_| "InvalidSpec: maxRedirects must be in 0..=255")?;
        return Ok(RedirectPolicy::Follow { max_redirects });
    }
    Err("TypeMismatch: redirect must be 'platform', 'manual', or { maxRedirects }".to_string())
}

fn parse_request<'js>(val: &Value<'js>) -> Result<Request, String> {
    let Some(obj) = val.as_object() else {
        return Err("TypeMismatch: expected request object for __lim_fetch.start".to_string());
    };
    let url_v: Value<'js> = obj.get("url").map_err(|e| format!("JsError: {e}"))?;
    let url = require_string(&url_v, "url")?;
    let method_v: Value<'js> = obj.get("method").map_err(|e| format!("JsError: {e}"))?;
    let method = parse_method(&method_v)?;
    let mut req = Request::new(method, url);

    let headers_v: Value<'js> = obj.get("headers").map_err(|e| format!("JsError: {e}"))?;
    if !headers_v.is_undefined() && !headers_v.is_null() {
        if let Some(arr) = headers_v.as_array() {
            for i in 0..arr.len() {
                let pair_v: Value<'js> = arr.get(i).map_err(|e| format!("JsError: {e}"))?;
                let Some(pair) = pair_v.as_array() else {
                    return Err("TypeMismatch: headers array items must be [name, value]".to_string());
                };
                if pair.len() != 2 {
                    return Err("InvalidSpec: header tuple must have length 2".to_string());
                }
                let k: Value<'js> = pair.get(0).map_err(|e| format!("JsError: {e}"))?;
                let v: Value<'js> = pair.get(1).map_err(|e| format!("JsError: {e}"))?;
                req.headers.push(Header::new(
                    require_string(&k, "header.name")?,
                    require_string(&v, "header.value")?,
                ));
            }
        } else if let Some(hobj) = headers_v.as_object() {
            for entry in hobj.props::<String, Value<'js>>() {
                let (k, v) = entry.map_err(|e| format!("JsError: {e}"))?;
                req.headers
                    .push(Header::new(k, require_string(&v, "header.value")?));
            }
        } else {
            return Err("TypeMismatch: expected object or [name, value][] for 'headers'".to_string());
        }
    }

    let body_v: Value<'js> = obj.get("body").map_err(|e| format!("JsError: {e}"))?;
    if !body_v.is_undefined() && !body_v.is_null() {
        req.body = Some(RequestBody::from(read_body_bytes(body_v)?));
    }

    let range_v: Value<'js> = obj.get("range").map_err(|e| format!("JsError: {e}"))?;
    req.range = parse_range(&range_v)?;

    let timeout_v: Value<'js> = obj.get("timeoutMs").map_err(|e| format!("JsError: {e}"))?;
    if !timeout_v.is_undefined() && !timeout_v.is_null() {
        let ms = parse_u64(&timeout_v, "timeoutMs")?;
        req.timeout = Some(Duration::from_millis(ms));
    }

    let redirect_v: Value<'js> = obj.get("redirect").map_err(|e| format!("JsError: {e}"))?;
    req.redirect = parse_redirect(&redirect_v)?;

    req.validate().map_err(|e| format!("FetchError: {e}"))?;
    Ok(req)
}

fn content_range_to_js<'js>(
    ctx: &Ctx<'js>,
    cr: ContentRange,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    o.set("start", cr.start as f64)?;
    o.set("end", cr.end as f64)?;
    if let Some(total) = cr.total {
        o.set("total", total as f64)?;
    }
    Ok(o)
}

fn event_to_js<'js>(
    ctx: &Ctx<'js>,
    ev: FetchAdapterEvent,
) -> lim_rquickjs::rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    match ev {
        FetchAdapterEvent::Head {
            id,
            head,
            range_outcome,
        } => {
            o.set("kind", "head")?;
            o.set("id", id as f64)?;
            o.set("status", head.status)?;
            o.set("finalUrl", head.final_url)?;
            if let Some(cl) = head.content_length {
                o.set("contentLength", cl as f64)?;
            }
            if let Some(cr) = head.content_range {
                o.set("contentRange", content_range_to_js(ctx, cr)?)?;
            }
            let headers = Array::new(ctx.clone())?;
            for (i, h) in head.headers.iter().enumerate() {
                let pair = Array::new(ctx.clone())?;
                pair.set(0, h.name.as_str())?;
                pair.set(1, h.value.as_str())?;
                headers.set(i, pair)?;
            }
            o.set("headers", headers)?;
            if let Some(ro) = range_outcome {
                let r_obj = Object::new(ctx.clone())?;
                match ro {
                    Ok(RangeOutcome::Partial(cr)) => {
                        r_obj.set("kind", "partial")?;
                        r_obj.set("contentRange", content_range_to_js(ctx, cr)?)?;
                    }
                    Ok(RangeOutcome::FullResponseNotSatisfied) => {
                        r_obj.set("kind", "full")?;
                    }
                    Ok(RangeOutcome::RangeNotSatisfiable { total_length }) => {
                        r_obj.set("kind", "unsatisfiable")?;
                        if let Some(t) = total_length {
                            r_obj.set("total", t as f64)?;
                        }
                    }
                    Ok(RangeOutcome::OtherStatus(code)) => {
                        r_obj.set("kind", "other")?;
                        r_obj.set("status", code)?;
                    }
                    Err(msg) => {
                        r_obj.set("kind", "invalid")?;
                        r_obj.set("error", msg)?;
                    }
                }
                o.set("rangeOutcome", r_obj)?;
            }
        }
        FetchAdapterEvent::Chunk { id, data } => {
            o.set("kind", "chunk")?;
            o.set("id", id as f64)?;
            o.set("data", TypedArray::<u8>::new_copy(ctx.clone(), data.as_ref())?)?;
        }
        FetchAdapterEvent::Done { id } => {
            o.set("kind", "done")?;
            o.set("id", id as f64)?;
        }
        FetchAdapterEvent::Error { id, code, message } => {
            o.set("kind", "error")?;
            o.set("id", id as f64)?;
            o.set("code", code)?;
            o.set("message", message)?;
        }
    }
    Ok(o)
}

/// Polls active fetch streams under `budget` and dispatches queued events to `__lim_fetch._onEvents`
/// (if installed), releasing all Rust borrows BEFORE entering JavaScript.
pub fn step_and_dispatch_in_ctx<'js>(
    ctx: &Ctx<'js>,
    store: &Rc<RefCell<FetchAdapterStore>>,
    budget: FetchDrainBudget,
) -> lim_rquickjs::rquickjs::Result<usize> {
    let batch = {
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: FetchAdapterStore"))?;
        guard.poll_into_queue(budget);
        if guard.queued_events.is_empty() {
            return Ok(0);
        }
        guard.drain_queued(budget.max_events)
    };
    if batch.is_empty() {
        return Ok(0);
    }
    let ns: Option<Object<'js>> = ctx.globals().get("__lim_fetch").ok();
    let handler: Option<Function<'js>> = ns.and_then(|o| o.get("_onEvents").ok());
    let Some(func) = handler else {
        let mut guard = store
            .try_borrow_mut()
            .map_err(|_| throw_js(ctx, "ReentrantBorrow: FetchAdapterStore"))?;
        for ev in batch.into_iter().rev() {
            guard.queued_events.push_front(ev);
        }
        return Ok(0);
    };
    let arr = Array::new(ctx.clone())?;
    let count = batch.len();
    for (i, ev) in batch.into_iter().enumerate() {
        arr.set(i, event_to_js(ctx, ev)?)?;
    }
    let _: Value<'js> = func.call((arr,))?;
    Ok(count)
}

/// Installs the global `__lim_fetch` namespace into `ctx` for explicit static registration.
pub fn install<'js>(
    ctx: &Ctx<'js>,
    store: Rc<RefCell<FetchAdapterStore>>,
) -> lim_rquickjs::rquickjs::Result<()> {
    let ns = Object::new(ctx.clone())?;

    // start(req) -> requestId
    {
        let st = Rc::clone(&store);
        ns.set(
            "start",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, req_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<f64> {
                    let req = parse_request(&req_val).map_err(|m| throw_js(&ctx, m))?;
                    let requested_range = req.range;
                    let (backend, wakeup) = {
                        let guard = st
                            .try_borrow()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FetchAdapterStore"))?;
                        (Rc::clone(&guard.backend), guard.wakeup.clone())
                    };
                    let handle = backend
                        .fetch(req)
                        .map_err(|e| throw_js(&ctx, format!("FetchError: {e}")))?;
                    if let Some(w) = wakeup {
                        handle.set_wakeup_hook(Some(w));
                    }
                    let mut guard = st
                        .try_borrow_mut()
                        .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FetchAdapterStore"))?;
                    let id = guard.next_id;
                    guard.next_id = guard
                        .next_id
                        .checked_add(1)
                        .ok_or_else(|| throw_js(&ctx, "FetchError: request id space exhausted"))?;
                    guard.active.insert(
                        id,
                        ActiveFetch {
                            handle,
                            head_delivered: false,
                            requested_range,
                        },
                    );
                    guard.order.push_back(id);
                    Ok(id as f64)
                },
            )?,
        )?;
    }

    // cancel(id) -> boolean
    {
        let st = Rc::clone(&store);
        ns.set(
            "cancel",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>, id_val: Value<'js>| -> lim_rquickjs::rquickjs::Result<bool> {
                let id = parse_u64(&id_val, "id").map_err(|m| throw_js(&ctx, m))?;
                let mut guard = st
                    .try_borrow_mut()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FetchAdapterStore"))?;
                Ok(guard.cancel(id))
            })?,
        )?;
    }

    // activeCount() -> number
    {
        let st = Rc::clone(&store);
        ns.set(
            "activeCount",
            Function::new(ctx.clone(), move |ctx: Ctx<'js>| -> lim_rquickjs::rquickjs::Result<u32> {
                let guard = st
                    .try_borrow()
                    .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FetchAdapterStore"))?;
                Ok(guard.active.len() as u32)
            })?,
        )?;
    }

    // pollEvents(maxEvents?, maxBytes?) -> FetchEvent[]
    {
        let st = store;
        ns.set(
            "pollEvents",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>,
                      max_events_v: lim_rquickjs::rquickjs::function::Opt<Value<'js>>,
                      max_bytes_v: lim_rquickjs::rquickjs::function::Opt<Value<'js>>|
                      -> lim_rquickjs::rquickjs::Result<Array<'js>> {
                    let mut budget = FetchDrainBudget::default();
                    if let Some(v) = max_events_v.0
                        && !v.is_undefined()
                        && !v.is_null()
                    {
                        budget.max_events = parse_u64(&v, "maxEvents")
                            .map_err(|m| throw_js(&ctx, m))? as usize;
                    }
                    if let Some(v) = max_bytes_v.0
                        && !v.is_undefined()
                        && !v.is_null()
                    {
                        budget.max_bytes = parse_u64(&v, "maxBytes")
                            .map_err(|m| throw_js(&ctx, m))? as usize;
                    }
                    let batch = {
                        let mut guard = st
                            .try_borrow_mut()
                            .map_err(|_| throw_js(&ctx, "ReentrantBorrow: FetchAdapterStore"))?;
                        guard.poll_into_queue(budget);
                        guard.drain_queued(budget.max_events)
                    };
                    let arr = Array::new(ctx.clone())?;
                    for (i, ev) in batch.into_iter().enumerate() {
                        arr.set(i, event_to_js(&ctx, ev)?)?;
                    }
                    Ok(arr)
                },
            )?,
        )?;
    }

    // setEventHandler(fn | null)
    {
        ns.set(
            "setEventHandler",
            Function::new(
                ctx.clone(),
                move |ctx: Ctx<'js>, handler: Value<'js>| -> lim_rquickjs::rquickjs::Result<()> {
                    let ns_obj: Object<'js> = ctx.globals().get("__lim_fetch")?;
                    if handler.is_undefined() || handler.is_null() {
                        ns_obj.remove("_onEvents")?;
                    } else if handler.is_function() {
                        ns_obj.set("_onEvents", handler)?;
                    } else {
                        return Err(throw_js(
                            &ctx,
                            "TypeMismatch: expected function or null for setEventHandler",
                        ));
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    ctx.globals().set("__lim_fetch", ns)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use lim_fetch::{MockFetchBackend, MockResponse, parse_content_range};
    use lim_rquickjs::lim_ui_core::UiEngine;
    use lim_rquickjs::{EngineHandle, EnginePhase, LimJsRuntime};

    use super::*;

    #[test]
    fn fetch_rquickjs_streaming_range_validation_and_destructive_cancel() {
        let mock = MockFetchBackend::new();
        mock.register_response(
            "https://example.com/media.m4s",
            MockResponse::Stream {
                head: ResponseHead {
                    status: 206,
                    headers: vec![Header::new("content-range", "bytes 0-4/10")],
                    final_url: "https://example.com/media.m4s".into(),
                    content_length: Some(5),
                    content_range: Some(parse_content_range("bytes 0-4/10").unwrap()),
                },
                chunks: vec![Arc::from(&b"hello"[..])],
                trailing_error: None,
            },
        );
        mock.register_response(
            "https://example.com/cancel-me",
            MockResponse::Stream {
                head: ResponseHead {
                    status: 200,
                    headers: vec![],
                    final_url: "https://example.com/cancel-me".into(),
                    content_length: Some(5),
                    content_range: None,
                },
                chunks: vec![Arc::from(&b"stale"[..])],
                trailing_error: None,
            },
        );

        let handle = EngineHandle::new(UiEngine::new());
        let rt = LimJsRuntime::new(handle.clone()).expect("js");
        let store = Rc::new(RefCell::new(FetchAdapterStore::with_backend(mock)));

        {
            let _phase = handle.enter_phase(EnginePhase::Script).unwrap();
            rt.with_ctx(|ctx| install(&ctx, Rc::clone(&store)))
                .expect("install");
            let res: String = rt
                .eval(
                    r#"
                    const id1 = __lim_fetch.start({
                        url: 'https://example.com/media.m4s',
                        headers: { Referer: 'https://www.bilibili.com' },
                        range: { start: 0, end: 4 }
                    });
                    const id2 = __lim_fetch.start({ url: 'https://example.com/cancel-me' });
                    __lim_fetch.cancel(id2);
                    const evs = __lim_fetch.pollEvents(32);
                    const kinds = evs.map(e => e.id + ':' + e.kind).join(',');
                    const head = evs[0];
                    const chunk = evs[1];
                    const text = Array.from(chunk.data).map(b => String.fromCharCode(b)).join('');
                    kinds + '|' + head.rangeOutcome.kind + '|' + head.contentRange.total + '|' + text
                    "#,
                )
                .expect("eval");
            assert_eq!(res, "1:head,1:chunk,1:done|partial|10|hello");
        }
        assert_eq!(store.borrow().active_count(), 0);
    }
}
