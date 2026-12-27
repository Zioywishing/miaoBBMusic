//! Native macOS streaming HTTP backend powered by Foundation `NSURLSession` +
//! `NSURLSessionDataDelegate` (`objc2`, `objc2-foundation`, `block2`).
//!
//! Zero subprocesses, zero OpenSSL, zero Tokio:
//! - True incremental streaming via `URLSession:dataTask:didReceiveResponse:completionHandler:` and
//!   `URLSession:dataTask:didReceiveData:`.
//! - Immediate owned copy (`Arc<[u8]>`) of `NSData` bytes inside `didReceiveData:` so no native
//!   temporary receive buffer ever escapes the delegate callback.
//! - True redirect enforcement (`RedirectPolicy::Manual` and `RedirectPolicy::Follow`) via
//!   `URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:`.
//! - Bounded backpressure via `NSURLSessionTask::suspend()` / `resume()`.
//! - Native cancellation via `NSURLSessionTask::cancel()` + `NSURLSession::invalidateAndCancel()`.

use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use block2::Block;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{ClassType, DeclaredClass, declare_class, msg_send, msg_send_id, mutability};
use objc2_foundation::{
    NSData, NSDictionary, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL,
    NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate,
    NSURLSessionDataTask, NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};

use crate::FetchBackend;
use crate::stream::{FetchHandle, FetchProducer, PushOutcome, StreamConfig, fetch_channel};
use crate::types::{
    FetchError, Header, RedirectPolicy, Request, RequestBody, ResponseHead, parse_content_range,
};

/// Apple `NSURLErrorCancelled` code.
const NS_URL_ERROR_CANCELLED: isize = -999;
/// Apple `NSURLErrorTimedOut` code.
const NS_URL_ERROR_TIMED_OUT: isize = -1001;

struct DelegateIvars {
    producer: FetchProducer,
    redirect_policy: RedirectPolicy,
    redirects_followed: AtomicU8,
    fallback_url: String,
}

declare_class!(
    struct LimFetchSessionDelegate;

    // SAFETY:
    // - `NSObject` has no subclassing restrictions.
    // - `InteriorMutable` matches thread-safe Objective-C delegate usage across URLSession's
    //   private serial operation queue.
    // - `LimFetchSessionDelegate` does not implement `Drop`.
    unsafe impl ClassType for LimFetchSessionDelegate {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "LimFetchSessionDelegate";
    }

    impl DeclaredClass for LimFetchSessionDelegate {
        type Ivars = DelegateIvars;
    }

    unsafe impl NSObjectProtocol for LimFetchSessionDelegate {}

    unsafe impl NSURLSessionDelegate for LimFetchSessionDelegate {}

    unsafe impl NSURLSessionTaskDelegate for LimFetchSessionDelegate {
        #[method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:)]
        unsafe fn url_session_will_redirect(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            new_request: &NSURLRequest,
            completion_handler: &Block<dyn Fn(*mut NSURLRequest)>,
        ) {
            let ivars = self.ivars();
            if ivars.producer.is_cancelled() {
                completion_handler.call((ptr::null_mut(),));
                return;
            }
            match ivars.redirect_policy {
                RedirectPolicy::Manual => {
                    completion_handler.call((ptr::null_mut(),));
                }
                RedirectPolicy::PlatformManaged => {
                    let req_ptr = (new_request as *const NSURLRequest).cast_mut();
                    completion_handler.call((req_ptr,));
                }
                RedirectPolicy::Follow { max_redirects } => {
                    let previous = ivars.redirects_followed.fetch_add(1, Ordering::Relaxed);
                    if previous < max_redirects {
                        let req_ptr = (new_request as *const NSURLRequest).cast_mut();
                        completion_handler.call((req_ptr,));
                    } else {
                        ivars
                            .producer
                            .fail(FetchError::Protocol("redirect limit exceeded".to_string()));
                        // SAFETY: Cancelling the task stops further redirect processing cleanly.
                        unsafe { task.cancel() };
                        completion_handler.call((ptr::null_mut(),));
                    }
                }
            }
        }

        #[method(URLSession:task:didCompleteWithError:)]
        unsafe fn url_session_did_complete(
            &self,
            session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            let ivars = self.ivars();
            match error {
                None => {
                    ivars.producer.finish();
                }
                Some(ns_error) => {
                    if !ivars.producer.is_cancelled() {
                        ivars.producer.fail(map_ns_error(ns_error));
                    }
                }
            }
            // SAFETY: Releases URLSession's strong reference to this delegate once the single task
            // finishes, preventing any retain cycle.
            unsafe {
                session.finishTasksAndInvalidate();
            }
        }
    }

    unsafe impl NSURLSessionDataDelegate for LimFetchSessionDelegate {
        #[method(URLSession:dataTask:didReceiveResponse:completionHandler:)]
        unsafe fn url_session_did_receive_response(
            &self,
            _session: &NSURLSession,
            _data_task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            completion_handler: &Block<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            let ivars = self.ivars();
            if ivars.producer.is_cancelled() {
                completion_handler.call((
                    NSURLSessionResponseDisposition::NSURLSessionResponseCancel,
                ));
                return;
            }

            if !response.is_kind_of::<NSHTTPURLResponse>() {
                ivars.producer.fail(FetchError::Protocol(
                    "expected NSHTTPURLResponse from NSURLSession".to_string(),
                ));
                completion_handler.call((
                    NSURLSessionResponseDisposition::NSURLSessionResponseCancel,
                ));
                return;
            }

            // SAFETY: Verified `is_kind_of::<NSHTTPURLResponse>()` immediately above.
            let http_response =
                unsafe { &*(response as *const NSURLResponse).cast::<NSHTTPURLResponse>() };
            let head = extract_response_head(response, http_response, &ivars.fallback_url);
            let _ = ivars.producer.publish_head(head);
            completion_handler.call((NSURLSessionResponseDisposition::NSURLSessionResponseAllow,));
        }

        #[method(URLSession:dataTask:didReceiveData:)]
        unsafe fn url_session_did_receive_data(
            &self,
            _session: &NSURLSession,
            data_task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            let ivars = self.ivars();
            if ivars.producer.is_cancelled() {
                // SAFETY: Cancel active task if consumer cancelled concurrently.
                unsafe { data_task.cancel() };
                return;
            }
            // Copy bytes immediately into an owned `Arc<[u8]>` so `NSData` buffer never escapes.
            let owned: Arc<[u8]> = Arc::from(data.bytes());
            if ivars.producer.push_chunk(owned) == PushOutcome::Closed {
                // SAFETY: Stream closed concurrently; cancel the underlying task.
                unsafe { data_task.cancel() };
            }
        }
    }
);

impl LimFetchSessionDelegate {
    fn new(
        producer: FetchProducer,
        redirect_policy: RedirectPolicy,
        fallback_url: String,
    ) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars {
            producer,
            redirect_policy,
            redirects_followed: AtomicU8::new(0),
            fallback_url,
        });
        // SAFETY: `-[NSObject init]` is the designated initializer of superclass `NSObject`.
        unsafe { msg_send_id![super(this), init] }
    }
}

/// Converts an `AnyObject` from `NSHTTPURLResponse.allHeaderFields` into a Rust `String`.
fn any_object_to_string(obj: &AnyObject) -> String {
    // SAFETY: Checking `isKindOfClass:` against `NSString` and reading string or `description`.
    unsafe {
        let is_str: bool = msg_send![obj, isKindOfClass: NSString::class()];
        if is_str {
            let ns_str = &*(obj as *const AnyObject).cast::<NSString>();
            ns_str.to_string()
        } else {
            let desc: Retained<NSString> = msg_send_id![obj, description];
            desc.to_string()
        }
    }
}

/// Extracts a [`ResponseHead`] from Foundation's `NSHTTPURLResponse`.
fn extract_response_head(
    response: &NSURLResponse,
    http_response: &NSHTTPURLResponse,
    fallback_url: &str,
) -> ResponseHead {
    // SAFETY: `statusCode`, `URL`, `expectedContentLength`, and `allHeaderFields` are standard
    // read-only getters on `NSHTTPURLResponse` / `NSURLResponse`.
    let (status_raw, final_url, expected_len, raw_headers): (
        isize,
        String,
        i64,
        Retained<NSDictionary>,
    ) = unsafe {
        let status = http_response.statusCode();
        let url = response
            .URL()
            .and_then(|u| u.absoluteString())
            .map(|s| s.to_string())
            .unwrap_or_else(|| fallback_url.to_string());
        let expected = response.expectedContentLength();
        let fields = http_response.allHeaderFields();
        (status, url, expected, fields)
    };

    let status = u16::try_from(status_raw).unwrap_or(0);
    let (keys, values) = raw_headers.to_vecs();
    let mut headers = Vec::with_capacity(keys.len());
    for (k, v) in keys.into_iter().zip(values) {
        headers.push(Header::new(any_object_to_string(k), any_object_to_string(v)));
    }

    let content_length = if expected_len >= 0 {
        u64::try_from(expected_len).ok()
    } else {
        headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case("content-length"))
            .and_then(|h| h.value.trim().parse::<u64>().ok())
    };

    let content_range = headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-range"))
        .and_then(|h| parse_content_range(&h.value).ok());

    ResponseHead {
        status,
        headers,
        final_url,
        content_length,
        content_range,
    }
}

/// Maps Foundation `NSError` codes to [`FetchError`].
fn map_ns_error(error: &NSError) -> FetchError {
    let code = error.code();
    match code {
        NS_URL_ERROR_CANCELLED => FetchError::Cancelled,
        NS_URL_ERROR_TIMED_OUT => FetchError::Timeout,
        _ => {
            let domain = error.domain().to_string();
            let desc = error.localizedDescription().to_string();
            FetchError::Network(format!("{domain} (code {code}): {desc}"))
        }
    }
}

/// Builds a configured `NSMutableURLRequest` from a validated [`Request`].
fn build_ns_request(request: &Request) -> Result<Retained<NSMutableURLRequest>, FetchError> {
    let url_str = NSString::from_str(&request.url);
    // SAFETY: `+[NSURL URLWithString:]` parses an `NSString` and returns `None` if malformed.
    let ns_url = unsafe { NSURL::URLWithString(&url_str) }
        .ok_or(FetchError::InvalidUrl("NSURL rejected request URL"))?;

    // SAFETY: `NSMutableURLRequest` getters/setters are safe on a freshly created unique instance.
    let mut ns_request = unsafe { NSMutableURLRequest::requestWithURL(&ns_url) };
    unsafe {
        ns_request.setHTTPMethod(&NSString::from_str(request.method.as_str()));
        if let Some(timeout) = request.timeout {
            ns_request.setTimeoutInterval(timeout.as_secs_f64());
        }
        for header in &request.headers {
            if request.range.is_some() && header.name.eq_ignore_ascii_case("range") {
                continue;
            }
            ns_request.addValue_forHTTPHeaderField(
                &NSString::from_str(&header.value),
                &NSString::from_str(&header.name),
            );
        }
        if let Some(range) = &request.range {
            let range_val = range.to_header_value()?;
            ns_request.setValue_forHTTPHeaderField(
                Some(&NSString::from_str(&range_val)),
                &NSString::from_str("Range"),
            );
        }
        if let Some(RequestBody::Bytes(bytes)) = &request.body {
            let data = NSData::with_bytes(bytes);
            ns_request.setHTTPBody(Some(&data));
        }
    }

    Ok(ns_request)
}

/// Native macOS [`FetchBackend`] backed by Foundation `NSURLSession`.
#[derive(Debug, Clone)]
pub struct MacOsFetchBackend {
    config: StreamConfig,
}

impl Default for MacOsFetchBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MacOsFetchBackend {
    /// Creates a macOS `NSURLSession` backend with default bounded stream watermarks.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(StreamConfig::default())
    }

    /// Creates a macOS `NSURLSession` backend with custom bounded stream watermarks.
    #[must_use]
    pub fn with_config(config: StreamConfig) -> Self {
        Self { config }
    }
}

impl FetchBackend for MacOsFetchBackend {
    fn fetch(&self, request: Request) -> Result<FetchHandle, FetchError> {
        request.validate()?;

        autoreleasepool(|_| {
            let ns_request = build_ns_request(&request)?;
            let (producer, handle) = fetch_channel(self.config);
            producer.mark_awaiting_headers();

            let delegate =
                LimFetchSessionDelegate::new(producer.clone(), request.redirect, request.url);
            let delegate_proto: &ProtocolObject<dyn NSURLSessionDelegate> =
                ProtocolObject::from_ref(&*delegate);

            // SAFETY: Creates an ephemeral `NSURLSession` with a private serial delegate queue
            // (`None`), schedules a single `NSURLSessionDataTask`, wires thread-safe cancel and
            // suspend/resume hooks, and starts the task.
            unsafe {
                let session_config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
                let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                    &session_config,
                    Some(delegate_proto),
                    None,
                );
                let task = session.dataTaskWithRequest(&ns_request);

                let cancel_task = task.clone();
                let cancel_session = session.clone();
                producer.set_cancel_hook(move || {
                    cancel_task.cancel();
                    cancel_session.invalidateAndCancel();
                });

                let pause_task = task.clone();
                let resume_task = task.clone();
                producer.set_backpressure_hooks(
                    move || {
                        pause_task.suspend();
                    },
                    move || {
                        resume_task.resume();
                    },
                );

                task.resume();
            }

            Ok(handle)
        })
    }
}
