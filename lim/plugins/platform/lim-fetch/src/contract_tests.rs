//! Shared behavioral contract tests for `lim-fetch` (Blueprint §14 & §24).
//!
//! Uses only pure `std::future::Future` + `std::task::Waker` (zero Tokio) so every backend
//! (`MockFetchBackend`, `NativeFetchBridge`, and real native platform backends) can be verified
//! against identical observable semantics.

use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use crate::FetchBackend;
use crate::mock::{MockFetchBackend, MockResponse};
use crate::stream::{PushOutcome, StreamConfig, StreamLifecycle, TryPushError};
use crate::types::{
    ByteChunk, ByteRange, ContentRange, FetchError, Header, Method, RangeOutcome, Request,
    ResponseHead, parse_content_range, validate_range_response,
};

/// Minimal pure-`std` waker backed by a `Condvar` for blocking on `Future`s without Tokio.
struct ThreadWaker {
    notified: Mutex<bool>,
    condvar: Condvar,
}

impl ThreadWaker {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            notified: Mutex::new(false),
            condvar: Condvar::new(),
        })
    }

    fn wait_timeout(&self, timeout: Duration) -> bool {
        let mut guard = self
            .notified
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *guard {
            *guard = false;
            return true;
        }
        let (mut guard, result) = self
            .condvar
            .wait_timeout(guard, timeout)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *guard {
            *guard = false;
            true
        } else {
            !result.timed_out()
        }
    }
}

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let mut guard = self
            .notified
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = true;
        self.condvar.notify_one();
    }
}

/// Polls a pure `std::future::Future` to completion using a minimal `std::task::Waker`,
/// panicking if it does not finish within `timeout`.
///
/// # Panics
///
/// Panics if the future does not resolve within `timeout`.
pub fn block_on_with_timeout<F: Future>(future: F, timeout: Duration) -> F::Output {
    let thread_waker = ThreadWaker::new();
    let waker = Waker::from(Arc::clone(&thread_waker));
    let mut cx = Context::from_waker(&waker);
    let mut pinned = pin!(future);
    let deadline = std::time::Instant::now() + timeout;

    loop {
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => {
                let now = std::time::Instant::now();
                assert!(now < deadline, "future timed out after {timeout:?}");
                let remaining = deadline.saturating_duration_since(now);
                let _ = thread_waker.wait_timeout(remaining);
            }
        }
    }
}

/// Minimal flag-based `Waker` for verifying single-step `Poll::Pending` -> wake -> `Poll::Ready`
/// transitions deterministically on a single thread.
struct FlagWaker {
    woken: AtomicBool,
}

impl FlagWaker {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            woken: AtomicBool::new(false),
        })
    }

    fn take_woken(&self) -> bool {
        self.woken.swap(false, Ordering::SeqCst)
    }
}

impl Wake for FlagWaker {
    fn wake(self: Arc<Self>) {
        self.woken.store(true, Ordering::SeqCst);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.woken.store(true, Ordering::SeqCst);
    }
}

/// Verifies request validation contracts against any [`FetchBackend`]:
/// invalid URLs, CR/LF header injection, and invalid byte ranges must be rejected explicitly.
///
/// # Panics
///
/// Panics if any invalid request is accepted or returns the wrong error variant.
pub fn verify_validation_contract<B: FetchBackend>(backend: &B) {
    let invalid_urls = [
        "",
        "ftp://example.com/file",
        "file:///etc/passwd",
        "http://",
        "https:///missing-host",
        "https://example.com/has space",
        "https://example.com/bad\r\nheader",
        "https://example.com:0/bad-port",
        "https://example.com:notaport/x",
    ];
    for url in invalid_urls {
        let err = backend
            .fetch(Request::get(url))
            .expect_err(&format!("URL {url:?} must be rejected"));
        assert!(
            matches!(err, FetchError::InvalidUrl(_)),
            "expected InvalidUrl for {url:?}, got {err:?}"
        );
    }

    // CR/LF header injection and invalid header names
    let bad_headers = [
        Header::new("", "value"),
        Header::new("Bad Name", "value"),
        Header::new("X-Test", "ok\r\nEvil: injected"),
        Header::new("X-Test", "line1\nline2"),
        Header::new("X-Test", "null\0byte"),
    ];
    for header in bad_headers {
        let mut req = Request::get("https://example.com/ok");
        req.headers.push(header.clone());
        let err = backend
            .fetch(req)
            .expect_err(&format!("header {header:?} must be rejected"));
        assert!(
            matches!(err, FetchError::InvalidHeader(_)),
            "expected InvalidHeader for {header:?}, got {err:?}"
        );
    }

    // Invalid ByteRange values
    let bad_ranges = [
        ByteRange::Inclusive { start: 100, end: 50 },
        ByteRange::Suffix(0),
    ];
    for range in bad_ranges {
        let mut req = Request::get("https://example.com/range");
        req.range = Some(range);
        let err = backend
            .fetch(req)
            .expect_err(&format!("range {range:?} must be rejected"));
        assert!(
            matches!(err, FetchError::InvalidRange(_)),
            "expected InvalidRange for {range:?}, got {err:?}"
        );
    }
}

/// Verifies RFC 9110 `Content-Range` parsing and `206` / `200` / `416` / mismatch validation.
///
/// # Panics
///
/// Panics if any RFC 9110 range contract check fails.
pub fn verify_range_protocol_contract() {
    assert_eq!(
        parse_content_range("bytes 0-99/1000"),
        Ok(ContentRange {
            start: 0,
            end: 99,
            total: Some(1000)
        })
    );
    assert_eq!(
        parse_content_range("bytes 10-19/*"),
        Ok(ContentRange {
            start: 10,
            end: 19,
            total: None
        })
    );
    for malformed in [
        "",
        "items 0-10/20",
        "bytes 20-10/100",
        "bytes 0-100/100",
        "bytes 0-0/0",
        "bytes */100",
        "bytes -10/100",
    ] {
        assert!(
            matches!(parse_content_range(malformed), Err(FetchError::Protocol(_))),
            "expected Protocol error for {malformed:?}"
        );
    }

    // Mismatched 206 Content-Range must yield Protocol error
    let bad_206 = ResponseHead {
        status: 206,
        headers: vec![Header::new("Content-Range", "bytes 50-99/200")],
        final_url: "https://example.com/asset".to_string(),
        content_length: Some(50),
        content_range: None,
    };
    let mismatch = validate_range_response(&ByteRange::Inclusive { start: 0, end: 49 }, &bad_206);
    assert!(
        matches!(mismatch, Err(FetchError::Protocol(_))),
        "expected Protocol mismatch error, got {mismatch:?}"
    );

    // 206 missing Content-Range must yield Protocol error
    let missing_cr = ResponseHead {
        status: 206,
        headers: Vec::new(),
        final_url: "https://example.com/asset".to_string(),
        content_length: Some(10),
        content_range: None,
    };
    assert!(matches!(
        validate_range_response(&ByteRange::Inclusive { start: 0, end: 9 }, &missing_cr),
        Err(FetchError::Protocol(_))
    ));

    // 206 Content-Length contradicting Content-Range must yield Protocol error
    let bad_len = ResponseHead {
        status: 206,
        headers: vec![Header::new("Content-Range", "bytes 0-9/100")],
        final_url: "https://example.com/asset".to_string(),
        content_length: Some(11),
        content_range: None,
    };
    assert!(matches!(
        validate_range_response(&ByteRange::Inclusive { start: 0, end: 9 }, &bad_len),
        Err(FetchError::Protocol(_))
    ));
}

/// Full shared behavioral contract suite for `lim-fetch` (Blueprint §14 & §24):
/// - Request validation (invalid URL, header CR/LF, invalid range)
/// - `206` Partial Content + `Content-Range`, `200` (range not satisfied), `416` (with total length)
/// - `404` and `500` as valid HTTP responses (NOT transport errors)
/// - Ordered multi-chunk streaming, `response_head` delivered at most once, clean EOF once
/// - Pure `std::future::Future` + `Waker` wakeup verification
/// - Bounded backpressure pause/resume
/// - Idempotent mid-stream cancellation stopping all subsequent chunk delivery
/// - Transport error & timeout propagation
///
/// # Panics
///
/// Panics if any contract assertion fails.
pub fn verify_fetch_contract() {
    verify_range_protocol_contract();

    let payload: Vec<u8> = (0u8..120).collect();
    let backend = MockFetchBackend::new();
    verify_validation_contract(&backend);

    // 1. Ordered multi-chunk streaming + 206 Partial Content + Content-Range + 416
    let asset_url = "https://example.com/video.bin";
    let payload_clone = payload.clone();
    backend.register_handler(asset_url, move |req| {
        MockResponse::resource(asset_url, &payload_clone, req.range, 7, Some("\"v1\""))
    });

    // 206 Inclusive
    let range_req = ByteRange::Inclusive { start: 10, end: 34 };
    let mut req = Request::get(asset_url);
    req.range = Some(range_req);
    let mut handle = backend.fetch(req).expect("206 request should start");
    let head = block_on_with_timeout(handle.response_head(), Duration::from_secs(1))
        .expect("206 head should succeed");
    assert_eq!(head.status, 206);
    assert_eq!(head.etag(), Some("\"v1\""));
    assert_eq!(
        validate_range_response(&range_req, &head),
        Ok(RangeOutcome::Partial(ContentRange {
            start: 10,
            end: 34,
            total: Some(120),
        }))
    );
    // response_head must be delivered at most once
    assert!(matches!(
        block_on_with_timeout(handle.response_head(), Duration::from_secs(1)),
        Err(FetchError::Protocol(_))
    ));
    let mut received = Vec::new();
    let mut chunk_count = 0usize;
    while let Some(chunk) =
        block_on_with_timeout(handle.next_chunk(), Duration::from_secs(1)).expect("chunk ok")
    {
        chunk_count += 1;
        received.extend_from_slice(&chunk);
    }
    assert!(chunk_count > 1, "expected multi-chunk delivery");
    assert_eq!(received, &payload[10..=34]);
    assert_eq!(
        block_on_with_timeout(handle.next_chunk(), Duration::from_secs(1)),
        Ok(None),
        "EOF must remain cleanly Ok(None)"
    );

    // 416 Range Not Satisfiable preserves total length
    let mut req_416 = Request::get(asset_url);
    let oob_range = ByteRange::From(500);
    req_416.range = Some(oob_range);
    let mut handle_416 = backend.fetch(req_416).expect("416 request should start");
    let head_416 = block_on_with_timeout(handle_416.response_head(), Duration::from_secs(1))
        .expect("416 is a valid HTTP response");
    assert_eq!(head_416.status, 416);
    assert_eq!(
        validate_range_response(&oob_range, &head_416),
        Ok(RangeOutcome::RangeNotSatisfiable {
            total_length: Some(120)
        })
    );
    assert_eq!(
        block_on_with_timeout(handle_416.next_chunk(), Duration::from_secs(1)),
        Ok(None)
    );

    // 2. 200 OK when range was requested preserves full body & reports FullResponseNotSatisfied
    let no_range_url = "https://example.com/no-range";
    backend.register_response(
        no_range_url,
        MockResponse::ok(
            no_range_url,
            vec![Arc::from(&b"full-"[..]), Arc::from(&b"body"[..])],
        ),
    );
    let mut req_200 = Request::get(no_range_url);
    let ignored_range = ByteRange::Inclusive { start: 0, end: 3 };
    req_200.range = Some(ignored_range);
    let mut handle_200 = backend.fetch(req_200).expect("200 fallback should start");
    let head_200 = block_on_with_timeout(handle_200.response_head(), Duration::from_secs(1))
        .expect("200 head");
    assert_eq!(head_200.status, 200);
    assert_eq!(
        validate_range_response(&ignored_range, &head_200),
        Ok(RangeOutcome::FullResponseNotSatisfied)
    );
    let mut full = Vec::new();
    while let Some(c) =
        block_on_with_timeout(handle_200.next_chunk(), Duration::from_secs(1)).expect("chunk")
    {
        full.extend_from_slice(&c);
    }
    assert_eq!(full, b"full-body");

    // 3. HTTP 404 & 500 are valid HTTP responses (NOT transport errors)
    for (status, url, body) in [
        (404u16, "https://example.com/missing", b"not found".as_slice()),
        (500u16, "https://example.com/boom", b"server error".as_slice()),
    ] {
        backend.register_response(url, MockResponse::status(status, url, body.to_vec()));
        let mut h = backend.fetch(Request::get(url)).expect("http error starts");
        let head = block_on_with_timeout(h.response_head(), Duration::from_secs(1))
            .expect("HTTP 404/500 must not be reported as transport Err");
        assert_eq!(head.status, status);
        let chunk = block_on_with_timeout(h.next_chunk(), Duration::from_secs(1))
            .expect("body ok")
            .expect("body chunk");
        assert_eq!(&*chunk, body);
        assert_eq!(
            block_on_with_timeout(h.next_chunk(), Duration::from_secs(1)),
            Ok(None)
        );
    }

    // 4. Transport error & timeout propagation
    let timeout_url = "https://example.com/slow";
    backend.register_response(timeout_url, MockResponse::TransportError(FetchError::Timeout));
    let mut h_timeout = backend.fetch(Request::get(timeout_url)).expect("starts");
    assert_eq!(
        block_on_with_timeout(h_timeout.response_head(), Duration::from_secs(1)),
        Err(FetchError::Timeout)
    );

    // 5. Mid-stream cancel, idempotency, bounded backpressure, and Future Waker wakeups
    let small_backend = MockFetchBackend::with_config(StreamConfig {
        max_buffered_bytes: 8,
        max_buffered_chunks: 2,
    });
    let (ctrl, mut handle) = small_backend
        .open_manual_stream(Request::new(Method::Get, "https://example.com/stream"))
        .expect("manual stream");
    assert_eq!(handle.lifecycle(), StreamLifecycle::AwaitingHeaders);

    // Verify Future registers Waker while Pending and wakes when head is published
    let flag = FlagWaker::new();
    let waker = Waker::from(Arc::clone(&flag));
    let mut cx = Context::from_waker(&waker);
    {
        let mut head_fut = pin!(handle.response_head());
        assert!(matches!(head_fut.as_mut().poll(&mut cx), Poll::Pending));
        assert!(!flag.take_woken());

        assert!(ctrl.publish_head(ResponseHead {
            status: 200,
            headers: Vec::new(),
            final_url: "https://example.com/stream".to_string(),
            content_length: None,
            content_range: None,
        }));
        // Duplicate publish_head must be ignored (at most once)
        assert!(!ctrl.publish_head(ResponseHead {
            status: 201,
            headers: Vec::new(),
            final_url: "https://example.com/stream".to_string(),
            content_length: None,
            content_range: None,
        }));
        assert!(flag.take_woken(), "publishing head must wake consumer waker");

        match head_fut.as_mut().poll(&mut cx) {
            Poll::Ready(Ok(head)) => assert_eq!(head.status, 200),
            other => panic!("expected Ready(Ok(200)), got {other:?}"),
        }
    }

    // Fill bounded buffer to trigger backpressure
    let c1: ByteChunk = Arc::from(&b"1234"[..]);
    let c2: ByteChunk = Arc::from(&b"5678"[..]);
    let c3: ByteChunk = Arc::from(&b"9999"[..]);
    assert_eq!(ctrl.try_push_chunk(Arc::clone(&c1)), Ok(()));
    assert_eq!(ctrl.try_push_chunk(Arc::clone(&c2)), Ok(()));
    assert!(ctrl.is_backpressure_paused());
    assert_eq!(
        ctrl.try_push_chunk(Arc::clone(&c3)),
        Err(TryPushError::Full(Arc::clone(&c3)))
    );

    // Drain chunk 1 via non-blocking try_next_chunk
    assert_eq!(handle.try_next_chunk(), Some(Ok(Some(c1))));
    assert!(!ctrl.is_backpressure_paused(), "draining below watermark releases backpressure");

    // Cancel mid-stream while chunk 2 is still buffered: chunk 2 MUST NOT be delivered!
    handle.cancel();
    handle.cancel(); // idempotent!
    assert!(handle.is_cancelled());
    assert!(ctrl.is_cancelled());
    assert_eq!(handle.lifecycle(), StreamLifecycle::Cancelled);
    assert_eq!(ctrl.push_chunk(c3), PushOutcome::Closed);
    assert_eq!(
        block_on_with_timeout(handle.next_chunk(), Duration::from_secs(1)),
        Err(FetchError::Cancelled)
    );
}
