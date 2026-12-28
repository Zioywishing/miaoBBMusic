//! Platform-shell streaming bridge (`NativeFetchBridge`) for Android (`OkHttp` /
//! `HttpURLConnection`) and Web (`fetch()` + `AbortController` + `ReadableStream`).
//!
//! Enforces explicit `Queued -> Claimed -> Terminal` ownership transitions so a request cancelled
//! before the native shell claims it is atomically purged from the pending queue and NEVER starts
//! transport (preventing unintended POST side effects).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::FetchBackend;
use crate::stream::{FetchHandle, FetchProducer, PushOutcome, StreamConfig, fetch_channel};
#[cfg(target_arch = "wasm32")]
use crate::types::RedirectPolicy;
use crate::types::{ByteChunk, FetchError, Request, ResponseHead};

/// Opaque, monotonically increasing identifier for a bridged native fetch request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestId(pub u64);

/// A validated request queued for execution by the Android or Web native shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNativeRequest {
    /// Unique identifier used to correlate callbacks (`push_head`, `push_chunk`, `finish`, `fail`).
    pub id: RequestId,
    /// Validated HTTP request descriptor.
    pub request: Request,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryStage {
    Queued,
    Claimed,
}

struct ActiveEntry {
    producer: FetchProducer,
    stage: EntryStage,
}

type WakeupHook = Arc<dyn Fn() + Send + Sync>;

struct BridgeState {
    pending: VecDeque<PendingNativeRequest>,
    cancelled: VecDeque<RequestId>,
    active: HashMap<RequestId, ActiveEntry>,
    wakeup: Option<WakeupHook>,
}

/// Producer/consumer streaming bridge between Rust [`FetchHandle`] and Android/Web native shells.
#[derive(Clone)]
pub struct NativeFetchBridge {
    next_id: Arc<AtomicU64>,
    state: Arc<Mutex<BridgeState>>,
    config: StreamConfig,
}

impl std::fmt::Debug for NativeFetchBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeFetchBridge")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl Default for NativeFetchBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeFetchBridge {
    /// Creates a new `NativeFetchBridge` with default bounded stream watermarks.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(StreamConfig::default())
    }

    /// Creates a new `NativeFetchBridge` with custom bounded stream watermarks.
    #[must_use]
    pub fn with_config(config: StreamConfig) -> Self {
        Self {
            next_id: Arc::new(AtomicU64::new(1)),
            state: Arc::new(Mutex::new(BridgeState {
                pending: VecDeque::new(),
                cancelled: VecDeque::new(),
                active: HashMap::new(),
                wakeup: None,
            })),
            config,
        }
    }

    /// Installs an optional cross-thread wakeup hook invoked whenever the shell pushes response
    /// headers, chunks, completion, or errors into the bridge.
    pub fn set_wakeup_hook(&self, wakeup: Option<WakeupHook>) {
        self.lock().wakeup = wakeup;
    }

    /// Atomically claims all still-active queued requests for the native shell to start.
    ///
    /// Any request cancelled before this call was already purged and is guaranteed NEVER to be
    /// returned here.
    #[must_use]
    pub fn take_pending_requests(&self) -> Vec<PendingNativeRequest> {
        let mut guard = self.lock();
        let mut claimed = Vec::with_capacity(guard.pending.len());
        while let Some(req) = guard.pending.pop_front() {
            if let Some(entry) = guard.active.get_mut(&req.id)
                && !entry.producer.is_cancelled()
            {
                entry.stage = EntryStage::Claimed;
                claimed.push(req);
            }
        }
        claimed
    }

    /// Drains all already-claimed request IDs cancelled by Rust callers so the native shell can
    /// invoke `Call.cancel()` (Android) or `AbortController.abort()` (Web).
    #[must_use]
    pub fn take_cancelled_requests(&self) -> Vec<RequestId> {
        let mut guard = self.lock();
        guard.cancelled.drain(..).collect()
    }

    /// Returns `true` if `id` was cancelled or is no longer active.
    #[must_use]
    pub fn is_cancelled(&self, id: RequestId) -> bool {
        let guard = self.lock();
        match guard.active.get(&id) {
            Some(entry) => entry.producer.is_cancelled(),
            None => true,
        }
    }

    /// Returns `true` if the consumer's bounded buffer for `id` is currently under backpressure
    /// and the native shell should pause reading (`ReadableStream` / `InputStream`).
    #[must_use]
    pub fn is_paused(&self, id: RequestId) -> bool {
        let guard = self.lock();
        guard
            .active
            .get(&id)
            .is_some_and(|e| e.producer.is_backpressure_paused())
    }

    /// Publishes HTTP response headers for `id` (at most once).
    pub fn push_head(&self, id: RequestId, head: ResponseHead) -> bool {
        let (producer, wakeup) = {
            let guard = self.lock();
            (
                guard.active.get(&id).map(|e| e.producer.clone()),
                guard.wakeup.clone(),
            )
        };
        let ok = producer.is_some_and(|p| p.publish_head(head));
        if ok && let Some(w) = wakeup {
            w();
        }
        ok
    }

    /// Pushes an owned response body chunk for `id`.
    pub fn push_chunk(&self, id: RequestId, chunk: ByteChunk) -> PushOutcome {
        let (producer, wakeup) = {
            let guard = self.lock();
            (
                guard.active.get(&id).map(|e| e.producer.clone()),
                guard.wakeup.clone(),
            )
        };
        let outcome = match producer {
            Some(p) => p.push_chunk(chunk),
            None => PushOutcome::Closed,
        };
        if outcome != PushOutcome::Closed
            && let Some(w) = wakeup
        {
            w();
        }
        outcome
    }

    /// Completes request `id` cleanly (EOF) and removes it from the active table.
    pub fn finish(&self, id: RequestId) -> bool {
        let (producer, wakeup) = {
            let mut guard = self.lock();
            (
                guard.active.remove(&id).map(|e| e.producer),
                guard.wakeup.clone(),
            )
        };
        let ok = producer.is_some_and(|p| p.finish());
        if ok && let Some(w) = wakeup {
            w();
        }
        ok
    }

    /// Fails request `id` with `error` and removes it from the active table.
    pub fn fail(&self, id: RequestId, error: FetchError) -> bool {
        let (producer, wakeup) = {
            let mut guard = self.lock();
            (
                guard.active.remove(&id).map(|e| e.producer),
                guard.wakeup.clone(),
            )
        };
        let ok = producer.is_some_and(|p| p.fail(error));
        if ok && let Some(w) = wakeup {
            w();
        }
        ok
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BridgeState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl FetchBackend for NativeFetchBridge {
    fn fetch(&self, request: Request) -> Result<FetchHandle, FetchError> {
        request.validate()?;
        #[cfg(target_arch = "wasm32")]
        if !matches!(request.redirect, RedirectPolicy::PlatformManaged) {
            return Err(FetchError::Unsupported(
                "Web Fetch only supports RedirectPolicy::PlatformManaged (browser cannot expose custom redirect limits or transparent manual 3xx responses)",
            ));
        }

        let id = RequestId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let (producer, handle) = fetch_channel(self.config);
        producer.mark_awaiting_headers();

        let state_for_cancel = Arc::clone(&self.state);
        producer.set_cancel_hook(move || {
            let mut guard = state_for_cancel
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(entry) = guard.active.remove(&id) {
                match entry.stage {
                    EntryStage::Queued => {
                        // Purge before the native shell can claim it: zero chance of starting transport.
                        guard.pending.retain(|req| req.id != id);
                    }
                    EntryStage::Claimed => {
                        guard.cancelled.push_back(id);
                    }
                }
            }
        });

        {
            let mut guard = self.lock();
            guard.active.insert(
                id,
                ActiveEntry {
                    producer,
                    stage: EntryStage::Queued,
                },
            );
            guard.pending.push_back(PendingNativeRequest { id, request });
        }

        Ok(handle)
    }
}

/// Returns the process-wide default [`NativeFetchBridge`] used by Android and Web platform shells.
#[must_use]
pub fn native_fetch_bridge() -> &'static NativeFetchBridge {
    static BRIDGE: OnceLock<NativeFetchBridge> = OnceLock::new();
    BRIDGE.get_or_init(NativeFetchBridge::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Method;

    #[test]
    fn cancel_before_claim_purges_pending_request_without_starting_transport() {
        let bridge = NativeFetchBridge::new();
        let req = Request::new(Method::Post, "https://example.com/side-effect");
        let handle = bridge.fetch(req).expect("queue");
        handle.cancel();

        // Must never be handed to the native shell, and no redundant shell cancel needed.
        assert!(bridge.take_pending_requests().is_empty());
        assert!(bridge.take_cancelled_requests().is_empty());
    }

    #[test]
    fn cancel_after_claim_queues_native_abort_signal() {
        let bridge = NativeFetchBridge::new();
        let req = Request::new(Method::Get, "https://example.com/stream");
        let handle = bridge.fetch(req).expect("queue");
        let pending = bridge.take_pending_requests();
        assert_eq!(pending.len(), 1);
        let id = pending[0].id;

        handle.cancel();
        assert_eq!(bridge.take_cancelled_requests(), vec![id]);
    }
}
