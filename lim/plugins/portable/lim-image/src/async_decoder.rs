//! Bounded background image decoder with explicit revision tagging, atomic zero-leak cancellation,
//! cross-thread wakeup hooks, and Wasm-safe single-threaded fallback.

use std::collections::{HashMap, VecDeque};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};

use crate::{DecodeRequest, DecodedImage, ImageError, decode};

/// Monotonic identifier for an asynchronous image decode job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DecodeId(u64);

impl DecodeId {
    /// Returns the raw numeric identifier.
    #[inline]
    pub fn raw(self) -> u64 {
        self.0
    }
}

/// Honest execution model reported by [`AsyncImageDecoder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecoderExecutionMode {
    /// Dedicated native background worker thread.
    AsyncWorker,
    /// Single-threaded target (e.g. Wasm without threads): decodes synchronously under strict
    /// byte bounds and queues completion for deferred delivery on the next poll.
    BoundedSync,
}

/// Explicit memory and queue budgets for [`AsyncImageDecoder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AsyncDecoderConfig {
    /// Maximum number of concurrent queued + running jobs.
    pub max_in_flight_jobs: usize,
    /// Maximum total encoded input bytes across queued + running jobs.
    pub max_in_flight_encoded_bytes: usize,
    /// Maximum number of unpolled completed results held before refusing new submissions.
    pub max_pending_completions: usize,
    /// Optional per-image decoded pixel memory limit applied to every submitted request.
    pub max_decode_memory_bytes: Option<usize>,
}

impl Default for AsyncDecoderConfig {
    fn default() -> Self {
        Self {
            max_in_flight_jobs: 64,
            max_in_flight_encoded_bytes: 64 * 1024 * 1024,
            max_pending_completions: 64,
            max_decode_memory_bytes: Some(crate::DEFAULT_MAX_DECODE_MEMORY_BYTES),
        }
    }
}

/// Completed decode job returned by [`AsyncImageDecoder::poll_completed`].
#[derive(Debug)]
pub struct DecodeCompletion {
    /// Identifier returned when the request was submitted.
    pub id: DecodeId,
    /// Caller-supplied content revision for rejecting stale completions on recycled nodes.
    pub revision: u64,
    /// Materialized decode output or explicit error.
    pub result: Result<DecodedImage, ImageError>,
}

#[cfg(not(target_arch = "wasm32"))]
struct WorkItem {
    id: DecodeId,
    revision: u64,
    request: DecodeRequest,
}

type WakeupHook = Arc<dyn Fn() + Send + Sync>;

/// Single authoritative lock-coordinated state shared between caller and worker.
///
/// Storing both `active` and unpolled `completed` under one lock guarantees atomic cancellation
/// (even if the worker finishes microseconds before `cancel()`) and zero cancellation bookkeeping
/// leaks even when the worker skips cancelled jobs pre-decode.
struct SharedRegistry {
    /// Maps active (queued/running, non-cancelled) job ID -> encoded input byte size.
    active: HashMap<DecodeId, usize>,
    encoded_bytes: usize,
    completed: VecDeque<DecodeCompletion>,
    wakeup: Option<WakeupHook>,
}

impl SharedRegistry {
    fn new(wakeup: Option<WakeupHook>) -> Self {
        Self {
            active: HashMap::new(),
            encoded_bytes: 0,
            completed: VecDeque::new(),
            wakeup,
        }
    }
}

/// Bounded asynchronous image decoder (zero Tokio dependency).
///
/// Guarantees:
/// - **Zero-leak atomic cancellation**: cancelling removes `id` from either `active` or unpolled
///   `completed` atomically under one lock; cancelled IDs are never published and never leak
///   bookkeeping records.
/// - **Bounded memory**: enforces explicit caps on in-flight job count, queued encoded input
///   bytes, unpolled completions, and per-image decoded pixel memory.
/// - **Wasm-safe**: never calls `std::thread::spawn` on `wasm32` targets, honestly reporting
///   [`DecoderExecutionMode::BoundedSync`].
pub struct AsyncImageDecoder {
    config: AsyncDecoderConfig,
    next_id: u64,
    registry: Arc<Mutex<SharedRegistry>>,
    #[cfg(not(target_arch = "wasm32"))]
    shutdown: Arc<AtomicBool>,
    #[cfg(not(target_arch = "wasm32"))]
    tx: Option<mpsc::Sender<WorkItem>>,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<JoinHandle<()>>,
}

impl Default for AsyncImageDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl AsyncImageDecoder {
    /// Creates an [`AsyncImageDecoder`] with default bounds.
    ///
    /// Prefer [`Self::try_new`] when fallible worker startup is desired.
    pub fn new() -> Self {
        Self::try_new(AsyncDecoderConfig::default())
            .expect("failed to initialize lim-image AsyncImageDecoder")
    }

    /// Creates a bounded [`AsyncImageDecoder`], returning an explicit [`ImageError`] if the
    /// background worker thread cannot be spawned.
    pub fn try_new(config: AsyncDecoderConfig) -> Result<Self, ImageError> {
        Self::try_new_with_wakeup(config, None)
    }

    /// Creates a bounded [`AsyncImageDecoder`] with an optional cross-thread wakeup hook invoked
    /// whenever a non-cancelled decode completion becomes ready.
    pub fn try_new_with_wakeup(
        config: AsyncDecoderConfig,
        wakeup: Option<WakeupHook>,
    ) -> Result<Self, ImageError> {
        if config.max_in_flight_jobs == 0
            || config.max_in_flight_encoded_bytes == 0
            || config.max_pending_completions == 0
        {
            return Err(ImageError::InvalidCapacity(
                "AsyncDecoderConfig queue and byte limits must be > 0",
            ));
        }

        let registry = Arc::new(Mutex::new(SharedRegistry::new(wakeup)));

        #[cfg(not(target_arch = "wasm32"))]
        {
            let (work_tx, work_rx) = mpsc::channel::<WorkItem>();
            let shutdown = Arc::new(AtomicBool::new(false));
            let worker_reg = Arc::clone(&registry);
            let worker_shutdown = Arc::clone(&shutdown);

            let worker = thread::Builder::new()
                .name("lim-image-decoder".into())
                .spawn(move || {
                    while let Ok(item) = work_rx.recv() {
                        if worker_shutdown.load(Ordering::Acquire) {
                            break;
                        }
                        let still_active = {
                            let guard = worker_reg
                                .lock()
                                .unwrap_or_else(|p| p.into_inner());
                            guard.active.contains_key(&item.id)
                        };
                        if !still_active {
                            continue;
                        }

                        let result = decode(item.request);

                        if worker_shutdown.load(Ordering::Acquire) {
                            break;
                        }

                        let hook_opt = {
                            let mut guard = worker_reg
                                .lock()
                                .unwrap_or_else(|p| p.into_inner());
                            if let Some(bytes) = guard.active.remove(&item.id) {
                                guard.encoded_bytes = guard.encoded_bytes.saturating_sub(bytes);
                                guard.completed.push_back(DecodeCompletion {
                                    id: item.id,
                                    revision: item.revision,
                                    result,
                                });
                                guard.wakeup.clone()
                            } else {
                                None
                            }
                        };

                        if let Some(hook) = hook_opt {
                            hook();
                        }
                    }
                })
                .map_err(|e| {
                    ImageError::DecodeFailed(format!(
                        "failed to spawn lim-image background decoder thread: {e}"
                    ))
                })?;

            Ok(Self {
                config,
                next_id: 1,
                registry,
                shutdown,
                tx: Some(work_tx),
                worker: Some(worker),
            })
        }

        #[cfg(target_arch = "wasm32")]
        {
            Ok(Self {
                config,
                next_id: 1,
                registry,
            })
        }
    }

    /// Replaces the wakeup callback invoked when decode completions become ready.
    pub fn set_wakeup_hook(&self, wakeup: Option<WakeupHook>) {
        let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
        guard.wakeup = wakeup;
    }

    /// Reports the honest execution mode of this decoder on the current target.
    #[inline]
    #[must_use]
    pub const fn execution_mode(&self) -> DecoderExecutionMode {
        #[cfg(not(target_arch = "wasm32"))]
        {
            DecoderExecutionMode::AsyncWorker
        }
        #[cfg(target_arch = "wasm32")]
        {
            DecoderExecutionMode::BoundedSync
        }
    }

    /// Returns the configured queue and memory budgets.
    #[inline]
    #[must_use]
    pub const fn config(&self) -> AsyncDecoderConfig {
        self.config
    }

    /// Submits a decode request tagged with a caller-owned `revision`.
    pub fn submit(
        &mut self,
        mut request: DecodeRequest,
        revision: u64,
    ) -> Result<DecodeId, ImageError> {
        let input_bytes = request.data.len();
        if input_bytes == 0 {
            return Err(ImageError::EmptyInput);
        }
        if input_bytes > self.config.max_in_flight_encoded_bytes {
            return Err(ImageError::MemoryLimitExceeded(
                "encoded input exceeds max_in_flight_encoded_bytes",
            ));
        }
        if request.max_decode_memory.is_none() {
            request.max_decode_memory = self.config.max_decode_memory_bytes;
        }

        let id = DecodeId(self.next_id);
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| ImageError::DecodeFailed("decode id space exhausted".into()))?;

        {
            let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
            if guard.completed.len() >= self.config.max_pending_completions {
                return Err(ImageError::QueueFull(
                    "unpolled decode completions reached max_pending_completions",
                ));
            }
            if guard.active.len() >= self.config.max_in_flight_jobs {
                return Err(ImageError::QueueFull(
                    "in-flight decode jobs reached max_in_flight_jobs",
                ));
            }
            if guard.encoded_bytes.saturating_add(input_bytes)
                > self.config.max_in_flight_encoded_bytes
            {
                return Err(ImageError::QueueFull(
                    "queued encoded bytes would exceed max_in_flight_encoded_bytes",
                ));
            }
            guard.active.insert(id, input_bytes);
            guard.encoded_bytes = guard.encoded_bytes.saturating_add(input_bytes);
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(tx) = self.tx.as_ref() else {
                let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(bytes) = guard.active.remove(&id) {
                    guard.encoded_bytes = guard.encoded_bytes.saturating_sub(bytes);
                }
                return Err(ImageError::DecodeFailed(
                    "background image decoder has shut down".into(),
                ));
            };
            if tx
                .send(WorkItem {
                    id,
                    revision,
                    request,
                })
                .is_err()
            {
                let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(bytes) = guard.active.remove(&id) {
                    guard.encoded_bytes = guard.encoded_bytes.saturating_sub(bytes);
                }
                return Err(ImageError::DecodeFailed(
                    "background image decoder worker exited unexpectedly".into(),
                ));
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            let result = decode(request);
            let hook_opt = {
                let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(bytes) = guard.active.remove(&id) {
                    guard.encoded_bytes = guard.encoded_bytes.saturating_sub(bytes);
                }
                guard.completed.push_back(DecodeCompletion {
                    id,
                    revision,
                    result,
                });
                guard.wakeup.clone()
            };
            if let Some(hook) = hook_opt {
                hook();
            }
        }

        self.next_id = next_id;
        Ok(id)
    }

    /// Cancels an active or unpolled decode job atomically.
    ///
    /// Returns [`ImageError::UnknownDecode`] if `id` is unknown, already polled, or already
    /// cancelled. Once cancelled, `id` will never be returned by [`Self::poll_completed`] and
    /// zero cancellation bookkeeping entries are retained.
    pub fn cancel(&mut self, id: DecodeId) -> Result<(), ImageError> {
        let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(bytes) = guard.active.remove(&id) {
            guard.encoded_bytes = guard.encoded_bytes.saturating_sub(bytes);
            return Ok(());
        }
        if let Some(pos) = guard.completed.iter().position(|c| c.id == id) {
            guard.completed.remove(pos);
            return Ok(());
        }
        Err(ImageError::UnknownDecode(id))
    }

    /// Drains all completed, non-cancelled decode results without blocking.
    pub fn poll_completed(&mut self) -> Vec<DecodeCompletion> {
        let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
        guard.completed.drain(..).collect()
    }

    /// Number of currently active (non-cancelled, non-polled) decode jobs.
    #[inline]
    pub fn in_flight_count(&self) -> usize {
        let guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
        guard.active.len().saturating_add(guard.completed.len())
    }

    /// Total encoded input bytes currently held by queued/running decode jobs.
    #[inline]
    pub fn in_flight_encoded_bytes(&self) -> usize {
        self.registry
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .encoded_bytes
    }
}

impl Drop for AsyncImageDecoder {
    fn drop(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.shutdown.store(true, Ordering::Release);
            {
                let mut guard = self.registry.lock().unwrap_or_else(|p| p.into_inner());
                guard.active.clear();
                guard.encoded_bytes = 0;
                guard.completed.clear();
                guard.wakeup = None;
            }
            self.tx.take();
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }
}
