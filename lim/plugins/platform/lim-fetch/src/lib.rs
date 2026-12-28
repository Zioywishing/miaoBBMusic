//! Native streaming HTTP fetch primitive for LIM (`NSURLSession` / Android / Web Fetch).
//!
//! Implements Blueprint §14 with zero subprocess hacks, zero Tokio, zero OpenSSL, and zero
//! horizontal plugin dependencies:
//! - Core HTTP & RFC 9110 Range primitives ([`Request`], [`ResponseHead`], [`ByteRange`],
//!   [`ContentRange`], [`parse_content_range`], [`validate_range_response`], [`FetchError`]).
//! - Pure `std::future::Future` bounded streaming [`FetchHandle`] with explicit backpressure,
//!   idempotent cancellation, and non-blocking frame-loop polling (`try_response_head` /
//!   `try_next_chunk`).
//! - Real native macOS `NSURLSession` streaming backend (`objc2-foundation` + `block2`).
//! - ABI-safe [`NativeFetchBridge`] for Android (`OkHttp` / `HttpURLConnection`) and Web
//!   (`fetch()` + `AbortController` + `ReadableStream`) platform shells.
//! - Deterministic in-memory [`MockFetchBackend`] and shared [`contract_tests`].

pub mod bridge;
pub mod contract_tests;
#[cfg(target_os = "macos")]
mod macos;
pub mod mock;
pub mod stream;
pub mod types;

pub use bridge::{NativeFetchBridge, PendingNativeRequest, RequestId, native_fetch_bridge};
#[cfg(target_os = "macos")]
pub use macos::MacOsFetchBackend;
pub use mock::{MockFetchBackend, MockResponse, MockStreamController};
pub use stream::{
    DEFAULT_MAX_BUFFERED_BYTES, DEFAULT_MAX_BUFFERED_CHUNKS, FetchHandle, FetchProducer,
    PushOutcome, StreamConfig, StreamLifecycle, TryPushError, fetch_channel,
};
pub use types::{
    ByteChunk, ByteRange, ContentRange, FetchError, Header, Method, RangeOutcome, RedirectPolicy,
    Request, RequestBody, ResponseHead, parse_content_range, parse_unsatisfied_content_range,
    validate_range_response,
};

/// Minimal streaming HTTP transport backend trait.
pub trait FetchBackend {
    /// Validates and initiates a streaming HTTP request, returning a [`FetchHandle`].
    fn fetch(&self, request: Request) -> Result<FetchHandle, FetchError>;
}

/// Platform-native [`FetchBackend`]:
/// - **macOS**: real Foundation `NSURLSession` streaming (`NSURLSessionDataDelegate`).
/// - **Android**: [`NativeFetchBridge`] (`OkHttp` / `HttpURLConnection` shell).
/// - **Web (Emscripten)**: [`NativeFetchBridge`] (`fetch()` + `AbortController` + `ReadableStream`).
/// - **Other targets**: returns [`FetchError::Unsupported`].
#[derive(Debug, Default, Clone)]
pub struct PlatformFetchBackend {
    #[cfg(target_os = "macos")]
    inner: macos::MacOsFetchBackend,
}

impl PlatformFetchBackend {
    /// Creates a new platform-native fetch backend with default bounded stream watermarks.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                inner: macos::MacOsFetchBackend::new(),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Self {}
        }
    }
}

impl FetchBackend for PlatformFetchBackend {
    fn fetch(&self, request: Request) -> Result<FetchHandle, FetchError> {
        #[cfg(target_os = "macos")]
        {
            self.inner.fetch(request)
        }
        #[cfg(any(target_os = "android", target_os = "emscripten"))]
        {
            native_fetch_bridge().fetch(request)
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "emscripten")))]
        {
            request.validate()?;
            Err(FetchError::Unsupported(
                "native fetch backend is not implemented for this target",
            ))
        }
    }
}

/// Starts a streaming HTTP request on the platform-native backend (Blueprint §14.1 entrypoint).
pub fn fetch(request: Request) -> Result<FetchHandle, FetchError> {
    PlatformFetchBackend::new().fetch(request)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use crate::contract_tests::block_on_with_timeout;
    use super::*;

    #[test]
    fn shared_fetch_contract_passes() {
        contract_tests::verify_fetch_contract();
    }

    #[test]
    fn native_fetch_bridge_streaming_and_cancel_roundtrip() {
        let bridge = NativeFetchBridge::with_config(StreamConfig {
            max_buffered_bytes: 16,
            max_buffered_chunks: 4,
        });
        contract_tests::verify_validation_contract(&bridge);

        let mut req = Request::new(Method::Post, "https://example.com/upload");
        req.headers.push(Header::new("X-Client", "lim"));
        req.body = Some(RequestBody::from(b"payload".as_slice()));
        let mut handle = bridge.fetch(req).expect("bridge fetch queues request");

        let pending = bridge.take_pending_requests();
        assert_eq!(pending.len(), 1);
        let id = pending[0].id;
        assert_eq!(pending[0].request.method, Method::Post);
        assert!(!bridge.is_cancelled(id));

        assert!(bridge.push_head(
            id,
            ResponseHead {
                status: 200,
                headers: vec![Header::new("content-type", "application/octet-stream")],
                final_url: "https://example.com/upload".to_string(),
                content_length: Some(10),
                content_range: None,
            }
        ));
        assert_eq!(
            bridge.push_chunk(id, Arc::from(&b"hello"[..])),
            PushOutcome::Accepted
        );
        assert_eq!(
            bridge.push_chunk(id, Arc::from(&b"world"[..])),
            PushOutcome::Accepted
        );
        assert!(bridge.finish(id));

        let head = block_on_with_timeout(handle.response_head(), Duration::from_secs(1))
            .expect("bridge head");
        assert_eq!(head.status, 200);
        let mut body = Vec::new();
        while let Some(c) =
            block_on_with_timeout(handle.next_chunk(), Duration::from_secs(1)).expect("chunk")
        {
            body.extend_from_slice(&c);
        }
        assert_eq!(body, b"helloworld");

        // Cancel flow reports cancelled RequestId to shell
        let cancel_handle = bridge
            .fetch(Request::get("https://example.com/abort"))
            .expect("queues cancel test");
        let pending2 = bridge.take_pending_requests();
        assert_eq!(pending2.len(), 1);
        let cancel_id = pending2[0].id;
        cancel_handle.cancel();
        assert!(bridge.is_cancelled(cancel_id));
        assert_eq!(bridge.take_cancelled_requests(), vec![cancel_id]);
        assert_eq!(
            bridge.push_chunk(cancel_id, Arc::from(&b"late"[..])),
            PushOutcome::Closed
        );
    }

    #[cfg(target_os = "macos")]
    mod macos_live_tests {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;
        use std::time::Duration;

        use super::*;

        fn read_http_request(stream: &mut std::net::TcpStream) -> String {
            let mut buf = Vec::new();
            let mut tmp = [0u8; 1024];
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            while let Ok(n) = stream.read(&mut tmp) {
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head_str = String::from_utf8_lossy(&buf[..pos + 4]);
                    let content_len = head_str
                        .lines()
                        .find_map(|line| {
                            let (k, v) = line.split_once(':')?;
                            if k.eq_ignore_ascii_case("content-length") {
                                v.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + content_len {
                        break;
                    }
                }
            }
            String::from_utf8_lossy(&buf).into_owned()
        }

        #[test]
        fn macos_nsurlsession_real_streaming_range_headers_post_and_404() {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
            let addr = listener.local_addr().expect("local addr");

            let server = thread::spawn(move || {
                // Serve 4 sequential requests: 206 Range, POST echo, 404, Manual 302
                for _ in 0..4 {
                    let (mut stream, _) = listener.accept().expect("accept");
                    let raw = read_http_request(&mut stream);
                    let first_line = raw.lines().next().unwrap_or("");
                    if first_line.starts_with("GET /range ") {
                        assert!(
                            raw.to_ascii_lowercase().contains("range: bytes=2-6"),
                            "expected Range header in request: {raw}"
                        );
                        let resp = concat!(
                            "HTTP/1.1 206 Partial Content\r\n",
                            "Content-Range: bytes 2-6/10\r\n",
                            "Content-Length: 5\r\n",
                            "ETag: \"abc\"\r\n",
                            "Connection: close\r\n\r\n",
                            "23456"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    } else if first_line.starts_with("POST /echo ") {
                        assert!(raw.to_ascii_lowercase().contains("x-lim-test: native"));
                        let body = raw.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    } else if first_line.starts_with("GET /missing ") {
                        let resp = concat!(
                            "HTTP/1.1 404 Not Found\r\n",
                            "Content-Length: 4\r\n",
                            "Connection: close\r\n\r\n",
                            "nope"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    } else if first_line.starts_with("GET /redirect ") {
                        let resp = concat!(
                            "HTTP/1.1 302 Found\r\n",
                            "Location: /target\r\n",
                            "Content-Length: 0\r\n",
                            "Connection: close\r\n\r\n"
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    let _ = stream.flush();
                }
            });

            // 1. 206 Partial Content via real NSURLSession
            let range = ByteRange::Inclusive { start: 2, end: 6 };
            let mut req1 = Request::get(format!("http://{addr}/range"));
            req1.range = Some(range);
            let mut h1 = fetch(req1).expect("nsurlsession 206 start");
            let head1 = block_on_with_timeout(h1.response_head(), Duration::from_secs(5))
                .expect("nsurlsession 206 head");
            assert_eq!(head1.status, 206);
            assert_eq!(head1.etag(), Some("\"abc\""));
            assert_eq!(
                validate_range_response(&range, &head1),
                Ok(RangeOutcome::Partial(ContentRange {
                    start: 2,
                    end: 6,
                    total: Some(10),
                }))
            );
            let mut body1 = Vec::new();
            while let Some(c) = block_on_with_timeout(h1.next_chunk(), Duration::from_secs(5))
                .expect("206 chunk")
            {
                body1.extend_from_slice(&c);
            }
            assert_eq!(body1, b"23456");

            // 2. POST with custom header & body
            let mut req2 = Request::new(Method::Post, format!("http://{addr}/echo"));
            req2.headers.push(Header::new("X-Lim-Test", "native"));
            req2.body = Some(RequestBody::from(b"hello-nsurlsession".as_slice()));
            let mut h2 = fetch(req2).expect("nsurlsession post start");
            let head2 = block_on_with_timeout(h2.response_head(), Duration::from_secs(5))
                .expect("post head");
            assert_eq!(head2.status, 200);
            let mut body2 = Vec::new();
            while let Some(c) = block_on_with_timeout(h2.next_chunk(), Duration::from_secs(5))
                .expect("post chunk")
            {
                body2.extend_from_slice(&c);
            }
            assert_eq!(body2, b"hello-nsurlsession");

            // 3. HTTP 404 delivered as valid HTTP response
            let mut h3 = fetch(Request::get(format!("http://{addr}/missing")))
                .expect("404 start");
            let head3 = block_on_with_timeout(h3.response_head(), Duration::from_secs(5))
                .expect("404 must be valid HTTP head");
            assert_eq!(head3.status, 404);
            let mut body3 = Vec::new();
            while let Some(c) = block_on_with_timeout(h3.next_chunk(), Duration::from_secs(5))
                .expect("404 body")
            {
                body3.extend_from_slice(&c);
            }
            assert_eq!(body3, b"nope");

            // 4. RedirectPolicy::Manual returns 302 directly without following
            let mut req4 = Request::get(format!("http://{addr}/redirect"));
            req4.redirect = RedirectPolicy::Manual;
            let mut h4 = fetch(req4).expect("302 manual start");
            let head4 = block_on_with_timeout(h4.response_head(), Duration::from_secs(5))
                .expect("302 head");
            assert_eq!(head4.status, 302);
            assert_eq!(head4.header("location"), Some("/target"));

            server.join().expect("server thread finished");
        }

        #[test]
        fn macos_nsurlsession_real_task_cancel_stops_inflight_request() {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
            let addr = listener.local_addr().expect("local addr");
            let (accepted_tx, accepted_rx) = std::sync::mpsc::channel::<()>();
            let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();

            let server = thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = read_http_request(&mut stream);
                    let _ = accepted_tx.send(());
                    // Hold connection open until client cancels
                    let _ = release_rx.recv_timeout(Duration::from_secs(5));
                }
            });

            let mut req = Request::get(format!("http://{addr}/hang"));
            req.timeout = Some(Duration::from_secs(10));
            let mut handle = fetch(req).expect("hang request starts");
            accepted_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("NSURLSession should connect to localhost server");
            handle.cancel();
            handle.cancel(); // idempotent
            assert!(handle.is_cancelled());
            assert_eq!(
                block_on_with_timeout(handle.response_head(), Duration::from_secs(2)),
                Err(FetchError::Cancelled)
            );
            let _ = release_tx.send(());
            server.join().expect("server thread finished");
        }

        #[test]
        fn macos_nsurlsession_incremental_streaming_delivers_head_before_eof() {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind localhost");
            let addr = listener.local_addr().expect("local addr");
            let (head_seen_tx, head_seen_rx) = std::sync::mpsc::channel::<()>();

            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().expect("accept");
                let _ = read_http_request(&mut stream);
                // Write response head + first chunk, flush, then wait until client sees them
                // before writing the second chunk and closing (proves incremental streaming!).
                let _ = stream.write_all(concat!(
                    "HTTP/1.1 200 OK\r\n",
                    "Content-Type: application/octet-stream\r\n",
                    "Transfer-Encoding: chunked\r\n",
                    "Connection: close\r\n\r\n",
                    "6\r\nfirst-\r\n"
                ).as_bytes());
                let _ = stream.flush();
                head_seen_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("client must observe head + first chunk before EOF");
                let _ = stream.write_all(b"6\r\nsecond\r\n0\r\n\r\n");
                let _ = stream.flush();
            });

            let mut handle =
                fetch(Request::get(format!("http://{addr}/stream"))).expect("stream starts");
            let head = block_on_with_timeout(handle.response_head(), Duration::from_secs(5))
                .expect("incremental head");
            assert_eq!(head.status, 200);
            let chunk1 = block_on_with_timeout(handle.next_chunk(), Duration::from_secs(5))
                .expect("chunk1 ok")
                .expect("chunk1 present");
            assert_eq!(&*chunk1, b"first-");
            // Unblock server to send second chunk and EOF
            let _ = head_seen_tx.send(());
            let mut rest = Vec::new();
            while let Some(c) =
                block_on_with_timeout(handle.next_chunk(), Duration::from_secs(5))
                    .expect("rest ok")
            {
                rest.extend_from_slice(&c);
            }
            assert_eq!(rest, b"second");
            server.join().expect("server thread finished");
        }
    }
}
