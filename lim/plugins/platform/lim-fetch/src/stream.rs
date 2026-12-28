//! Pure `std::future::Future` bounded streaming channel and [`FetchHandle`] (Blueprint §14.2).
//!
//! Zero Tokio, zero external async runtimes: built solely on `std::sync::Mutex`, `VecDeque`,
//! and `std::task::Waker` with bounded memory and explicit backpressure hooks.

use std::collections::VecDeque;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use crate::types::{ByteChunk, FetchError, ResponseHead};

/// Default maximum buffered body bytes per [`FetchHandle`] before signaling backpressure.
pub const DEFAULT_MAX_BUFFERED_BYTES: usize = 256 * 1024;

/// Default maximum buffered body chunks per [`FetchHandle`] before signaling backpressure.
pub const DEFAULT_MAX_BUFFERED_CHUNKS: usize = 32;

/// Lifecycle state of a streaming fetch request (Blueprint §14.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StreamLifecycle {
    /// Request handle has been created but transport has not started waiting for headers yet.
    Created,
    /// Request is in flight awaiting HTTP response headers.
    AwaitingHeaders,
    /// Response headers have been published and body chunks may stream.
    Streaming,
    /// Stream reached clean EOF.
    Completed,
    /// Stream was cancelled by the caller; no further chunks will be published.
    Cancelled,
    /// Stream terminated with a transport or protocol error.
    Failed,
}

impl StreamLifecycle {
    /// Returns `true` if this state is terminal (`Completed`, `Cancelled`, or `Failed`).
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled | Self::Failed)
    }
}

/// Bounded buffer configuration for a fetch stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamConfig {
    /// Byte watermark at or above which backpressure pauses the producer.
    pub max_buffered_bytes: usize,
    /// Chunk-count watermark at or above which backpressure pauses the producer.
    pub max_buffered_chunks: usize,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            max_buffered_bytes: DEFAULT_MAX_BUFFERED_BYTES,
            max_buffered_chunks: DEFAULT_MAX_BUFFERED_CHUNKS,
        }
    }
}

impl StreamConfig {
    /// Normalizes zero capacities to at least `1` so progress is always possible.
    #[must_use]
    const fn normalized(self) -> Self {
        Self {
            max_buffered_bytes: if self.max_buffered_bytes == 0 {
                1
            } else {
                self.max_buffered_bytes
            },
            max_buffered_chunks: if self.max_buffered_chunks == 0 {
                1
            } else {
                self.max_buffered_chunks
            },
        }
    }

    #[must_use]
    const fn low_water_bytes(self) -> usize {
        self.max_buffered_bytes / 2
    }
}

/// Outcome of pushing a chunk from a push-based native callback (such as `NSURLSession`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    /// Chunk accepted below backpressure watermarks.
    Accepted,
    /// Chunk accepted, and the channel has reached or exceeded backpressure watermarks;
    /// the producer should suspend delivery until resumed.
    Backpressure,
    /// Stream is already cancelled or terminal; the chunk was dropped.
    Closed,
}

/// Error returned by strict non-blocking [`FetchProducer::try_push_chunk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TryPushError {
    /// The bounded channel is currently full; caller should wait for consumer drain.
    Full(ByteChunk),
    /// The stream is cancelled or already terminated.
    Closed(ByteChunk),
}

type CancelHook = Box<dyn FnOnce() + Send>;
type FlowHook = Arc<dyn Fn() + Send + Sync>;

struct ChannelState {
    config: StreamConfig,
    lifecycle: StreamLifecycle,
    head: Option<ResponseHead>,
    head_published: bool,
    head_delivered: bool,
    chunks: VecDeque<ByteChunk>,
    buffered_bytes: usize,
    backpressure_paused: bool,
    eof: bool,
    error: Option<FetchError>,
    cancelled: bool,
    consumer_waker: Option<Waker>,
    producer_waker: Option<Waker>,
    on_cancel: Option<CancelHook>,
    on_pause: Option<FlowHook>,
    on_resume: Option<FlowHook>,
    on_ready: Option<FlowHook>,
}

impl ChannelState {
    fn new(config: StreamConfig) -> Self {
        Self {
            config: config.normalized(),
            lifecycle: StreamLifecycle::Created,
            head: None,
            head_published: false,
            head_delivered: false,
            chunks: VecDeque::new(),
            buffered_bytes: 0,
            backpressure_paused: false,
            eof: false,
            error: None,
            cancelled: false,
            consumer_waker: None,
            producer_waker: None,
            on_cancel: None,
            on_pause: None,
            on_resume: None,
            on_ready: None,
        }
    }

    fn is_full(&self) -> bool {
        self.buffered_bytes >= self.config.max_buffered_bytes
            || self.chunks.len() >= self.config.max_buffered_chunks
    }

    fn would_overflow(&self, incoming_len: usize) -> bool {
        if self.chunks.len() >= self.config.max_buffered_chunks {
            return true;
        }
        if self.buffered_bytes >= self.config.max_buffered_bytes {
            return true;
        }
        self.buffered_bytes > 0
            && self.buffered_bytes.saturating_add(incoming_len) > self.config.max_buffered_bytes
    }

    fn is_below_low_water(&self) -> bool {
        self.buffered_bytes <= self.config.low_water_bytes()
            && self.chunks.len() < self.config.max_buffered_chunks
    }

    fn clear_hooks(&mut self) {
        self.on_cancel = None;
        self.on_pause = None;
        self.on_resume = None;
    }

    fn take_wakers(&mut self) -> (Option<Waker>, Option<Waker>) {
        (self.consumer_waker.take(), self.producer_waker.take())
    }
}

/// Creates a paired bounded [`FetchProducer`] and consumer [`FetchHandle`].
#[must_use]
pub fn fetch_channel(config: StreamConfig) -> (FetchProducer, FetchHandle) {
    let state = Arc::new(Mutex::new(ChannelState::new(config)));
    (
        FetchProducer {
            state: Arc::clone(&state),
        },
        FetchHandle { state },
    )
}

/// Producer end of a streaming fetch channel, driven by native backends, bridges, or mocks.
#[derive(Clone)]
pub struct FetchProducer {
    state: Arc<Mutex<ChannelState>>,
}

impl fmt::Debug for FetchProducer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FetchProducer")
            .field("lifecycle", &self.lifecycle())
            .field("buffered_bytes", &self.buffered_bytes())
            .finish()
    }
}

impl FetchProducer {
    /// Registers a one-shot hook invoked outside the channel lock when [`FetchHandle::cancel`]
    /// transitions an active stream to [`StreamLifecycle::Cancelled`].
    ///
    /// If the stream is already cancelled, the hook is invoked immediately.
    pub fn set_cancel_hook(&self, hook: impl FnOnce() + Send + 'static) {
        let immediate = {
            let mut guard = self.lock();
            if guard.cancelled {
                Some(Box::new(hook) as CancelHook)
            } else if !guard.lifecycle.is_terminal() {
                guard.on_cancel = Some(Box::new(hook));
                None
            } else {
                None
            }
        };
        if let Some(cancel) = immediate {
            cancel();
        }
    }

    /// Registers hooks invoked outside the channel lock when bounded backpressure engages or
    /// releases (e.g. `NSURLSessionTask::suspend` / `resume`).
    pub fn set_backpressure_hooks(
        &self,
        on_pause: impl Fn() + Send + Sync + 'static,
        on_resume: impl Fn() + Send + Sync + 'static,
    ) {
        let mut guard = self.lock();
        if !guard.lifecycle.is_terminal() {
            guard.on_pause = Some(Arc::new(on_pause));
            guard.on_resume = Some(Arc::new(on_resume));
        }
    }

    /// Advances lifecycle from [`StreamLifecycle::Created`] to [`StreamLifecycle::AwaitingHeaders`].
    pub fn mark_awaiting_headers(&self) {
        let mut guard = self.lock();
        if guard.lifecycle == StreamLifecycle::Created {
            guard.lifecycle = StreamLifecycle::AwaitingHeaders;
        }
    }

    /// Publishes HTTP response headers at most once.
    ///
    /// Returns `false` if headers were already published or if the stream is cancelled/terminal.
    pub fn publish_head(&self, head: ResponseHead) -> bool {
        let (waker, ready_hook) = {
            let mut guard = self.lock();
            if guard.cancelled || guard.head_published || guard.lifecycle.is_terminal() {
                return false;
            }
            guard.head = Some(head);
            guard.head_published = true;
            guard.lifecycle = StreamLifecycle::Streaming;
            (guard.consumer_waker.take(), guard.on_ready.clone())
        };
        if let Some(w) = waker {
            w.wake();
        }
        if let Some(hook) = ready_hook {
            hook();
        }
        true
    }

    /// Pushes a response body chunk from a push-based transport callback.
    ///
    /// Empty chunks are ignored (`PushOutcome::Accepted`). If the stream is cancelled or terminal,
    /// the chunk is dropped and [`PushOutcome::Closed`] is returned. When the channel reaches
    /// backpressure watermarks, the registered `on_pause` hook is invoked outside the lock and
    /// [`PushOutcome::Backpressure`] is returned. **Note:** [`PushOutcome::Backpressure`] means
    /// this chunk WAS accepted; callers must pause upstream delivery without retrying the chunk.
    pub fn push_chunk(&self, chunk: ByteChunk) -> PushOutcome {
        let (outcome, waker, pause_hook, ready_hook) = {
            let mut guard = self.lock();
            if guard.cancelled || guard.lifecycle.is_terminal() {
                return PushOutcome::Closed;
            }
            if chunk.is_empty() {
                return PushOutcome::Accepted;
            }
            guard.buffered_bytes = guard.buffered_bytes.saturating_add(chunk.len());
            guard.chunks.push_back(chunk);
            if guard.lifecycle == StreamLifecycle::Created
                || guard.lifecycle == StreamLifecycle::AwaitingHeaders
            {
                guard.lifecycle = StreamLifecycle::Streaming;
            }
            let waker = guard.consumer_waker.take();
            let ready_hook = guard.on_ready.clone();
            if guard.is_full() {
                let hook = if !guard.backpressure_paused {
                    guard.backpressure_paused = true;
                    guard.on_pause.clone()
                } else {
                    None
                };
                (PushOutcome::Backpressure, waker, hook, ready_hook)
            } else {
                (PushOutcome::Accepted, waker, None, ready_hook)
            }
        };

        if let Some(hook) = pause_hook {
            hook();
        }
        if let Some(w) = waker {
            w.wake();
        }
        if let Some(hook) = ready_hook {
            hook();
        }
        outcome
    }

    /// Strict bounded non-blocking push that refuses new chunks with [`TryPushError::Full`] if
    /// inserting `chunk` would exceed configured chunk or byte watermarks (prospective accounting),
    /// until the consumer drains below watermarks.
    pub fn try_push_chunk(&self, chunk: ByteChunk) -> Result<(), TryPushError> {
        let (waker, pause_hook, ready_hook) = {
            let mut guard = self.lock();
            if guard.cancelled || guard.lifecycle.is_terminal() {
                return Err(TryPushError::Closed(chunk));
            }
            if chunk.is_empty() {
                return Ok(());
            }
            if guard.would_overflow(chunk.len()) {
                let hook = if !guard.backpressure_paused {
                    guard.backpressure_paused = true;
                    guard.on_pause.clone()
                } else {
                    None
                };
                drop(guard);
                if let Some(h) = hook {
                    h();
                }
                return Err(TryPushError::Full(chunk));
            }
            guard.buffered_bytes = guard.buffered_bytes.saturating_add(chunk.len());
            guard.chunks.push_back(chunk);
            if guard.lifecycle == StreamLifecycle::Created
                || guard.lifecycle == StreamLifecycle::AwaitingHeaders
            {
                guard.lifecycle = StreamLifecycle::Streaming;
            }
            let hook = if guard.is_full() && !guard.backpressure_paused {
                guard.backpressure_paused = true;
                guard.on_pause.clone()
            } else {
                None
            };
            (guard.consumer_waker.take(), hook, guard.on_ready.clone())
        };

        if let Some(hook) = pause_hook {
            hook();
        }
        if let Some(w) = waker {
            w.wake();
        }
        if let Some(hook) = ready_hook {
            hook();
        }
        Ok(())
    }

    /// Waits asynchronously until the channel has room for more chunks (`true`) or is closed (`false`).
    pub async fn wait_writable(&self) -> bool {
        WaitWritableFuture { producer: self }.await
    }

    /// Signals clean EOF at most once. Returns `false` if the stream is already terminal.
    pub fn finish(&self) -> bool {
        let (wakers, ready_hook) = {
            let mut guard = self.lock();
            if guard.lifecycle.is_terminal() {
                return false;
            }
            guard.eof = true;
            guard.lifecycle = StreamLifecycle::Completed;
            let ready_hook = guard.on_ready.clone();
            guard.clear_hooks();
            (guard.take_wakers(), ready_hook)
        };
        wake_pair(wakers);
        if let Some(hook) = ready_hook {
            hook();
        }
        true
    }

    /// Signals a transport or protocol failure at most once. Returns `false` if already terminal.
    pub fn fail(&self, error: FetchError) -> bool {
        let (wakers, ready_hook) = {
            let mut guard = self.lock();
            if guard.lifecycle.is_terminal() {
                return false;
            }
            guard.error = Some(error);
            guard.lifecycle = StreamLifecycle::Failed;
            let ready_hook = guard.on_ready.clone();
            guard.clear_hooks();
            (guard.take_wakers(), ready_hook)
        };
        wake_pair(wakers);
        if let Some(hook) = ready_hook {
            hook();
        }
        true
    }

    /// Returns `true` if the consumer has cancelled the request.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.lock().cancelled
    }

    /// Returns `true` if the channel is currently under backpressure.
    #[must_use]
    pub fn is_backpressure_paused(&self) -> bool {
        self.lock().backpressure_paused
    }

    /// Returns the number of unread bytes currently buffered in the channel.
    #[must_use]
    pub fn buffered_bytes(&self) -> usize {
        self.lock().buffered_bytes
    }

    /// Returns the current [`StreamLifecycle`] state.
    #[must_use]
    pub fn lifecycle(&self) -> StreamLifecycle {
        self.lock().lifecycle
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ChannelState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

struct WaitWritableFuture<'a> {
    producer: &'a FetchProducer,
}

impl Future for WaitWritableFuture<'_> {
    type Output = bool;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self.producer.lock();
        if guard.cancelled || guard.lifecycle.is_terminal() {
            return Poll::Ready(false);
        }
        if !guard.is_full() {
            return Poll::Ready(true);
        }
        guard.producer_waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

/// Consumer handle for an in-flight streaming HTTP request (Blueprint §14.1–14.2).
///
/// Dropping a `FetchHandle` before completion cancels the underlying request automatically.
pub struct FetchHandle {
    state: Arc<Mutex<ChannelState>>,
}

impl fmt::Debug for FetchHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FetchHandle")
            .field("lifecycle", &self.lifecycle())
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

impl FetchHandle {
    /// Installs a cross-thread consumer wakeup hook invoked outside the channel lock whenever
    /// response headers, a body chunk, EOF, or an error becomes available.
    ///
    /// If data or terminal state is already buffered when the hook is installed, the hook is
    /// invoked immediately so no wakeup is missed.
    pub fn set_wakeup_hook(&self, hook: Option<Arc<dyn Fn() + Send + Sync>>) {
        let notify_now = {
            let mut guard = self.lock();
            guard.on_ready = hook.clone();
            !guard.cancelled
                && (guard.head.is_some()
                    || !guard.chunks.is_empty()
                    || guard.eof
                    || guard.error.is_some())
        };
        if notify_now && let Some(h) = hook {
            h();
        }
    }

    /// Cancels the in-flight or unconsumed request idempotently.
    ///
    /// Immediately stops publishing any further headers or chunks (discarding unread buffered
    /// chunks even if transport already reached EOF before consumer drain), wakes any awaiting
    /// futures with [`FetchError::Cancelled`], and invokes the underlying platform cancel hook.
    pub fn cancel(&self) {
        let (cancel_hook, wakers) = {
            let mut guard = self.lock();
            let has_unread = guard.head.is_some() || !guard.chunks.is_empty();
            if guard.cancelled || (guard.lifecycle.is_terminal() && !has_unread) {
                guard.on_ready = None;
                return;
            }
            guard.cancelled = true;
            guard.lifecycle = StreamLifecycle::Cancelled;
            guard.head = None;
            guard.chunks.clear();
            guard.buffered_bytes = 0;
            guard.backpressure_paused = false;
            let cancel_hook = guard.on_cancel.take();
            guard.on_pause = None;
            guard.on_resume = None;
            guard.on_ready = None;
            (cancel_hook, guard.take_wakers())
        };

        if let Some(cancel) = cancel_hook {
            cancel();
        }
        wake_pair(wakers);
    }

    /// Returns `true` if [`FetchHandle::cancel`] was called while the request was active.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.lock().cancelled
    }

    /// Returns the current [`StreamLifecycle`] state.
    #[must_use]
    pub fn lifecycle(&self) -> StreamLifecycle {
        self.lock().lifecycle
    }

    /// Non-blocking poll for [`ResponseHead`] suitable for synchronous frame-loop polling.
    ///
    /// Returns `None` while still awaiting headers, or `Some(Result)` once ready, cancelled,
    /// failed, or already consumed.
    pub fn try_response_head(&mut self) -> Option<Result<ResponseHead, FetchError>> {
        let mut guard = self.lock();
        poll_response_head_locked(&mut guard, None)
    }

    /// Non-blocking poll for the next ordered [`ByteChunk`] suitable for synchronous frame loops.
    ///
    /// Returns `None` while no chunk or terminal state is available yet, `Some(Ok(Some(chunk)))`
    /// for the next chunk, `Some(Ok(None))` on clean EOF, or `Some(Err(err))` on cancel/failure.
    pub fn try_next_chunk(&mut self) -> Option<Result<Option<ByteChunk>, FetchError>> {
        let NextChunkPoll {
            result,
            producer_waker,
            resume_hook,
        } = {
            let mut guard = self.lock();
            poll_next_chunk_locked(&mut guard, None)
        };
        if let Some(hook) = resume_hook {
            hook();
        }
        if let Some(w) = producer_waker {
            w.wake();
        }
        result
    }

    /// Awaits the HTTP [`ResponseHead`], delivered at most once.
    ///
    /// Calling `response_head` a second time returns [`FetchError::Protocol`].
    pub async fn response_head(&mut self) -> Result<ResponseHead, FetchError> {
        ResponseHeadFuture { handle: self }.await
    }

    /// Awaits the next ordered [`ByteChunk`], returning `Ok(None)` cleanly at EOF.
    pub async fn next_chunk(&mut self) -> Result<Option<ByteChunk>, FetchError> {
        NextChunkFuture { handle: self }.await
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ChannelState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Drop for FetchHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn poll_response_head_locked(
    guard: &mut ChannelState,
    waker: Option<&Waker>,
) -> Option<Result<ResponseHead, FetchError>> {
    if guard.head_delivered {
        return Some(Err(FetchError::Protocol(
            "response_head may only be consumed once".to_string(),
        )));
    }
    if guard.cancelled {
        return Some(Err(FetchError::Cancelled));
    }
    if let Some(head) = guard.head.take() {
        guard.head_delivered = true;
        return Some(Ok(head));
    }
    if let Some(err) = &guard.error {
        return Some(Err(err.clone()));
    }
    if guard.eof {
        return Some(Err(FetchError::Protocol(
            "stream completed before publishing response headers".to_string(),
        )));
    }
    if let Some(w) = waker {
        guard.consumer_waker = Some(w.clone());
    }
    None
}

type ChunkPollResult = Option<Result<Option<ByteChunk>, FetchError>>;

struct NextChunkPoll {
    result: ChunkPollResult,
    producer_waker: Option<Waker>,
    resume_hook: Option<FlowHook>,
}

fn poll_next_chunk_locked(guard: &mut ChannelState, waker: Option<&Waker>) -> NextChunkPoll {
    if guard.cancelled {
        return NextChunkPoll {
            result: Some(Err(FetchError::Cancelled)),
            producer_waker: None,
            resume_hook: None,
        };
    }
    if let Some(chunk) = guard.chunks.pop_front() {
        guard.buffered_bytes = guard.buffered_bytes.saturating_sub(chunk.len());
        let (producer_waker, resume_hook) =
            if guard.backpressure_paused && guard.is_below_low_water() {
                guard.backpressure_paused = false;
                (guard.producer_waker.take(), guard.on_resume.clone())
            } else if !guard.is_full() {
                (guard.producer_waker.take(), None)
            } else {
                (None, None)
            };
        return NextChunkPoll {
            result: Some(Ok(Some(chunk))),
            producer_waker,
            resume_hook,
        };
    }
    if let Some(err) = &guard.error {
        return NextChunkPoll {
            result: Some(Err(err.clone())),
            producer_waker: None,
            resume_hook: None,
        };
    }
    if guard.eof {
        return NextChunkPoll {
            result: Some(Ok(None)),
            producer_waker: None,
            resume_hook: None,
        };
    }
    if let Some(w) = waker {
        guard.consumer_waker = Some(w.clone());
    }
    NextChunkPoll {
        result: None,
        producer_waker: None,
        resume_hook: None,
    }
}

struct ResponseHeadFuture<'a> {
    handle: &'a mut FetchHandle,
}

impl Future for ResponseHeadFuture<'_> {
    type Output = Result<ResponseHead, FetchError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self.handle.lock();
        match poll_response_head_locked(&mut guard, Some(cx.waker())) {
            Some(res) => Poll::Ready(res),
            None => Poll::Pending,
        }
    }
}

struct NextChunkFuture<'a> {
    handle: &'a mut FetchHandle,
}

impl Future for NextChunkFuture<'_> {
    type Output = Result<Option<ByteChunk>, FetchError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let NextChunkPoll {
            result,
            producer_waker,
            resume_hook,
        } = {
            let mut guard = self.handle.lock();
            poll_next_chunk_locked(&mut guard, Some(cx.waker()))
        };
        if let Some(hook) = resume_hook {
            hook();
        }
        if let Some(w) = producer_waker {
            w.wake();
        }
        match result {
            Some(res) => Poll::Ready(res),
            None => Poll::Pending,
        }
    }
}

fn wake_pair((w1, w2): (Option<Waker>, Option<Waker>)) {
    if let Some(w) = w1 {
        w.wake();
    }
    if let Some(w) = w2 {
        w.wake();
    }
}
