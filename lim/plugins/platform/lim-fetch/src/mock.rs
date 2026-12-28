//! Deterministic in-memory streaming [`MockFetchBackend`] for tests and contract verification.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::FetchBackend;
use crate::stream::{
    FetchHandle, FetchProducer, PushOutcome, StreamConfig, StreamLifecycle, TryPushError,
    fetch_channel,
};
use crate::types::{
    ByteChunk, ByteRange, ContentRange, FetchError, Header, Request, ResponseHead,
};

/// Scripted response delivered by [`MockFetchBackend`].
#[derive(Debug, Clone)]
pub enum MockResponse {
    /// Delivers `head`, then streams `chunks` in order, optionally terminating with `trailing_error`
    /// instead of clean EOF.
    Stream {
        /// Response head delivered first.
        head: ResponseHead,
        /// Ordered body chunks to deliver.
        chunks: Vec<ByteChunk>,
        /// Optional error injected after all `chunks` are delivered (simulates mid-stream drop).
        trailing_error: Option<FetchError>,
    },
    /// Fails before delivering response headers (simulates DNS/TLS/timeout/network failure).
    TransportError(FetchError),
}

impl MockResponse {
    /// Builds a `200 OK` response streaming the given chunks.
    #[must_use]
    pub fn ok(url: impl Into<String>, chunks: Vec<ByteChunk>) -> Self {
        let total: u64 = chunks.iter().map(|c| c.len() as u64).sum();
        Self::Stream {
            head: ResponseHead {
                status: 200,
                headers: vec![Header::new("content-length", total.to_string())],
                final_url: url.into(),
                content_length: Some(total),
                content_range: None,
            },
            chunks,
            trailing_error: None,
        }
    }

    /// Builds a valid HTTP error response (e.g. `404`, `500`) — NOT a transport error.
    #[must_use]
    pub fn status(status: u16, url: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        let bytes = body.into();
        let len = bytes.len() as u64;
        let chunks = if bytes.is_empty() {
            Vec::new()
        } else {
            vec![Arc::from(bytes)]
        };
        Self::Stream {
            head: ResponseHead {
                status,
                headers: vec![Header::new("content-length", len.to_string())],
                final_url: url.into(),
                content_length: Some(len),
                content_range: None,
            },
            chunks,
            trailing_error: None,
        }
    }

    /// Serves a full in-memory resource honoring [`Request::range`] with RFC 9110 `206` / `416`
    /// semantics (or `200` when no range is requested), splitting the slice into `chunk_size` chunks.
    #[must_use]
    pub fn resource(
        url: impl Into<String>,
        data: &[u8],
        range: Option<ByteRange>,
        chunk_size: usize,
        etag: Option<&str>,
    ) -> Self {
        let url = url.into();
        let total = data.len() as u64;
        let step = chunk_size.max(1);
        let mut base_headers = Vec::new();
        if let Some(tag) = etag {
            base_headers.push(Header::new("etag", tag));
        }

        let Some(req_range) = range else {
            let chunks: Vec<ByteChunk> = data.chunks(step).map(Arc::from).collect();
            base_headers.push(Header::new("content-length", total.to_string()));
            return Self::Stream {
                head: ResponseHead {
                    status: 200,
                    headers: base_headers,
                    final_url: url,
                    content_length: Some(total),
                    content_range: None,
                },
                chunks,
                trailing_error: None,
            };
        };

        let resolved: Option<(u64, u64)> = if total == 0 {
            None
        } else {
            match req_range {
                ByteRange::From(start) => {
                    if start >= total {
                        None
                    } else {
                        Some((start, total - 1))
                    }
                }
                ByteRange::Inclusive { start, end } => {
                    if start >= total || end < start {
                        None
                    } else {
                        Some((start, end.min(total - 1)))
                    }
                }
                ByteRange::Suffix(suffix) => {
                    if suffix == 0 {
                        None
                    } else {
                        let start = total.saturating_sub(suffix);
                        Some((start, total - 1))
                    }
                }
            }
        };

        match resolved {
            Some((start, end)) => {
                let slice = &data[start as usize..=end as usize];
                let len = slice.len() as u64;
                let cr = ContentRange {
                    start,
                    end,
                    total: Some(total),
                };
                base_headers.push(Header::new(
                    "content-range",
                    format!("bytes {start}-{end}/{total}"),
                ));
                base_headers.push(Header::new("content-length", len.to_string()));
                let chunks: Vec<ByteChunk> = slice.chunks(step).map(Arc::from).collect();
                Self::Stream {
                    head: ResponseHead {
                        status: 206,
                        headers: base_headers,
                        final_url: url,
                        content_length: Some(len),
                        content_range: Some(cr),
                    },
                    chunks,
                    trailing_error: None,
                }
            }
            None => {
                base_headers.push(Header::new("content-range", format!("bytes */{total}")));
                base_headers.push(Header::new("content-length", "0"));
                Self::Stream {
                    head: ResponseHead {
                        status: 416,
                        headers: base_headers,
                        final_url: url,
                        content_length: Some(0),
                        content_range: None,
                    },
                    chunks: Vec::new(),
                    trailing_error: None,
                }
            }
        }
    }
}

type RouteHandler = Arc<dyn Fn(&Request) -> MockResponse + Send + Sync>;

/// Manual stream controller allowing deterministic step-by-step chunk delivery, backpressure
/// testing, and mid-stream cancellation / error injection.
#[derive(Debug, Clone)]
pub struct MockStreamController {
    producer: FetchProducer,
    request: Request,
}

impl MockStreamController {
    /// Returns the validated [`Request`] that initiated this stream.
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// Publishes response headers to the consumer.
    pub fn publish_head(&self, head: ResponseHead) -> bool {
        self.producer.publish_head(head)
    }

    /// Pushes a chunk using bounded push semantics.
    pub fn push_chunk(&self, chunk: ByteChunk) -> PushOutcome {
        self.producer.push_chunk(chunk)
    }

    /// Strictly pushes a chunk only if the bounded buffer is not full.
    pub fn try_push_chunk(&self, chunk: ByteChunk) -> Result<(), TryPushError> {
        self.producer.try_push_chunk(chunk)
    }

    /// Completes the stream cleanly (EOF).
    pub fn finish(&self) -> bool {
        self.producer.finish()
    }

    /// Fails the stream with `error`.
    pub fn fail(&self, error: FetchError) -> bool {
        self.producer.fail(error)
    }

    /// Returns `true` if the consumer cancelled the handle.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.producer.is_cancelled()
    }

    /// Returns `true` if bounded backpressure is currently active.
    #[must_use]
    pub fn is_backpressure_paused(&self) -> bool {
        self.producer.is_backpressure_paused()
    }

    /// Returns the current [`StreamLifecycle`].
    #[must_use]
    pub fn lifecycle(&self) -> StreamLifecycle {
        self.producer.lifecycle()
    }
}

/// Deterministic in-memory streaming [`FetchBackend`] for testing without real network I/O.
#[derive(Clone)]
pub struct MockFetchBackend {
    routes: Arc<Mutex<HashMap<String, RouteHandler>>>,
    config: StreamConfig,
}

impl fmt::Debug for MockFetchBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockFetchBackend")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl Default for MockFetchBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MockFetchBackend {
    /// Creates an empty `MockFetchBackend` with default bounded stream watermarks.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(StreamConfig::default())
    }

    /// Creates a `MockFetchBackend` with custom bounded buffer watermarks.
    #[must_use]
    pub fn with_config(config: StreamConfig) -> Self {
        Self {
            routes: Arc::new(Mutex::new(HashMap::new())),
            config,
        }
    }

    /// Registers a static [`MockResponse`] for an exact URL.
    pub fn register_response(&self, url: impl Into<String>, response: MockResponse) {
        self.register_handler(url, move |_| response.clone());
    }

    /// Registers a dynamic handler for an exact URL.
    pub fn register_handler<F>(&self, url: impl Into<String>, handler: F)
    where
        F: Fn(&Request) -> MockResponse + Send + Sync + 'static,
    {
        let mut guard = self
            .routes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.insert(url.into(), Arc::new(handler));
    }

    /// Opens a manually driven stream, validating `request` first and returning both the
    /// [`MockStreamController`] and consumer [`FetchHandle`].
    pub fn open_manual_stream(
        &self,
        request: Request,
    ) -> Result<(MockStreamController, FetchHandle), FetchError> {
        request.validate()?;
        let (producer, handle) = fetch_channel(self.config);
        producer.mark_awaiting_headers();
        Ok((MockStreamController { producer, request }, handle))
    }
}

impl FetchBackend for MockFetchBackend {
    fn fetch(&self, request: Request) -> Result<FetchHandle, FetchError> {
        request.validate()?;

        let handler = {
            let guard = self
                .routes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.get(&request.url).cloned()
        };

        let response = match handler {
            Some(h) => h(&request),
            None => MockResponse::status(404, request.url.clone(), b"not found".to_vec()),
        };

        let (producer, handle) = fetch_channel(self.config);
        producer.mark_awaiting_headers();

        match response {
            MockResponse::TransportError(err) => {
                producer.fail(err);
            }
            MockResponse::Stream {
                head,
                chunks,
                trailing_error,
            } => {
                producer.publish_head(head);
                for chunk in chunks {
                    if producer.push_chunk(chunk) == PushOutcome::Closed {
                        return Ok(handle);
                    }
                }
                match trailing_error {
                    Some(err) => {
                        producer.fail(err);
                    }
                    None => {
                        producer.finish();
                    }
                }
            }
        }

        Ok(handle)
    }
}
