//! Core HTTP request, response, range, and error primitives for `lim-fetch` (Blueprint §14.1–14.3).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Immutable owned chunk of streamed response bytes.
///
/// Native temporary receive buffers must always be copied into a `ByteChunk` before crossing
/// thread or future boundaries (Blueprint §14.1).
pub type ByteChunk = Arc<[u8]>;

/// Supported HTTP request methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    /// HTTP `GET`.
    Get,
    /// HTTP `HEAD`.
    Head,
    /// HTTP `POST`.
    Post,
    /// HTTP `PUT`.
    Put,
    /// HTTP `DELETE`.
    Delete,
    /// HTTP `PATCH`.
    Patch,
}

impl Method {
    /// Returns the uppercase HTTP method token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
            Self::Patch => "PATCH",
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A single HTTP header name/value pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Header field name (RFC 9110 token).
    pub name: String,
    /// Header field value (must not contain CR, LF, or NUL).
    pub value: String,
}

impl Header {
    /// Constructs a new HTTP header pair.
    #[must_use]
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    /// Validates that the header name is a non-empty RFC 9110 token and the value contains no
    /// CR, LF, or NUL characters.
    pub fn validate(&self) -> Result<(), FetchError> {
        if self.name.is_empty() {
            return Err(FetchError::InvalidHeader("header name must not be empty"));
        }
        if !self.name.bytes().all(is_tchar) {
            return Err(FetchError::InvalidHeader(
                "header name contains invalid RFC 9110 token characters",
            ));
        }
        if self
            .value
            .bytes()
            .any(|b| b == b'\r' || b == b'\n' || b == b'\0')
        {
            return Err(FetchError::InvalidHeader(
                "header value must not contain CR, LF, or NUL bytes",
            ));
        }
        Ok(())
    }
}

/// RFC 9110 §5.6.2 `tchar` check.
fn is_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

/// RFC 9110 single-range byte specification for `Range: bytes=...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ByteRange {
    /// Open-ended byte range starting at `start` (`bytes=<start>-`).
    From(u64),
    /// Closed inclusive byte range (`bytes=<start>-<end>`). Requires `end >= start`.
    Inclusive {
        /// First byte offset (inclusive).
        start: u64,
        /// Last byte offset (inclusive).
        end: u64,
    },
    /// Trailing suffix byte range (`bytes=-<len>`). Requires `len > 0`.
    Suffix(u64),
}

impl ByteRange {
    /// Formats this byte range as an RFC 9110 `Range` header value, rejecting invalid ranges.
    pub fn to_header_value(&self) -> Result<String, FetchError> {
        match *self {
            Self::From(start) => Ok(format!("bytes={start}-")),
            Self::Inclusive { start, end } => {
                if end < start {
                    return Err(FetchError::InvalidRange(
                        "inclusive byte range end must be >= start",
                    ));
                }
                Ok(format!("bytes={start}-{end}"))
            }
            Self::Suffix(len) => {
                if len == 0 {
                    return Err(FetchError::InvalidRange(
                        "suffix byte range length must be > 0",
                    ));
                }
                Ok(format!("bytes=-{len}"))
            }
        }
    }
}

/// HTTP redirect handling policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RedirectPolicy {
    /// Automatically follow up to `max_redirects` HTTP redirects (enforced natively on desktop and
    /// mobile; unsupported on browser Fetch where custom redirect limits cannot be enforced).
    Follow {
        /// Maximum number of redirects to follow before failing with [`FetchError::Protocol`].
        max_redirects: u8,
    },
    /// Do not follow redirects; deliver the `3xx` response directly to the caller (unsupported on
    /// browser Fetch where `redirect: "manual"` yields an opaque status-0 response).
    Manual,
    /// Delegate redirect following to the platform HTTP stack using its standard behavior (valid
    /// on macOS, Android, and Web browsers without promising a caller-defined hop limit).
    PlatformManaged,
}

impl Default for RedirectPolicy {
    fn default() -> Self {
        Self::Follow { max_redirects: 10 }
    }
}

/// Immutable request body payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestBody {
    /// Raw byte slice owned via `Arc<[u8]>`.
    Bytes(Arc<[u8]>),
}

impl RequestBody {
    /// Returns the underlying byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Bytes(bytes) => bytes,
        }
    }

    /// Returns the length of the body in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_bytes().len()
    }

    /// Returns `true` if the body is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_bytes().is_empty()
    }
}

impl From<Arc<[u8]>> for RequestBody {
    fn from(value: Arc<[u8]>) -> Self {
        Self::Bytes(value)
    }
}

impl From<Vec<u8>> for RequestBody {
    fn from(value: Vec<u8>) -> Self {
        Self::Bytes(Arc::from(value))
    }
}

impl From<&[u8]> for RequestBody {
    fn from(value: &[u8]) -> Self {
        Self::Bytes(Arc::from(value))
    }
}

/// HTTP fetch request descriptor (Blueprint §14.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// HTTP method.
    pub method: Method,
    /// Absolute `http://` or `https://` URL.
    pub url: String,
    /// Additional request headers.
    pub headers: Vec<Header>,
    /// Optional request body payload.
    pub body: Option<RequestBody>,
    /// Optional byte range (`Range: bytes=...`).
    pub range: Option<ByteRange>,
    /// Optional request timeout.
    pub timeout: Option<Duration>,
    /// Redirect policy.
    pub redirect: RedirectPolicy,
}

impl Request {
    /// Constructs a new `Request` with the given method and URL and sensible defaults.
    #[must_use]
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            range: None,
            timeout: None,
            redirect: RedirectPolicy::default(),
        }
    }

    /// Convenience constructor for an HTTP `GET` request.
    #[must_use]
    pub fn get(url: impl Into<String>) -> Self {
        Self::new(Method::Get, url)
    }

    /// Validates URL scheme/syntax, header safety (no CR/LF/NUL), and byte range invariants.
    pub fn validate(&self) -> Result<(), FetchError> {
        validate_http_url(&self.url)?;
        for header in &self.headers {
            header.validate()?;
        }
        if let Some(range) = &self.range {
            let _ = range.to_header_value()?;
        }
        Ok(())
    }
}

/// Validates that `url` is a syntactically well-formed `http://` or `https://` URL with a
/// non-empty host and no whitespace or control characters.
fn validate_http_url(url: &str) -> Result<(), FetchError> {
    if url.is_empty() {
        return Err(FetchError::InvalidUrl("URL must not be empty"));
    }
    if url
        .bytes()
        .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(FetchError::InvalidUrl(
            "URL must not contain whitespace or control characters",
        ));
    }

    let rest = if url.len() >= 7 && url[..7].eq_ignore_ascii_case("http://") {
        &url[7..]
    } else if url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://") {
        &url[8..]
    } else {
        return Err(FetchError::InvalidUrl(
            "URL scheme must be http:// or https://",
        ));
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Strip optional userinfo@
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(bracketed) = host_port.strip_prefix('[') {
        match bracketed.split_once(']') {
            Some((ipv6, port_part)) => {
                if ipv6.is_empty() {
                    return Err(FetchError::InvalidUrl("IPv6 URL host must not be empty"));
                }
                if let Some(port) = port_part.strip_prefix(':') {
                    validate_port(port)?;
                } else if !port_part.is_empty() {
                    return Err(FetchError::InvalidUrl("invalid characters after IPv6 host"));
                }
                ipv6
            }
            None => return Err(FetchError::InvalidUrl("unclosed IPv6 bracket in URL host")),
        }
    } else if let Some((h, port)) = host_port.rsplit_once(':') {
        validate_port(port)?;
        h
    } else {
        host_port
    };

    if host.is_empty() {
        return Err(FetchError::InvalidUrl("URL host must not be empty"));
    }
    Ok(())
}

fn validate_port(port: &str) -> Result<(), FetchError> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(FetchError::InvalidUrl("URL port must be numeric"));
    }
    let parsed: u16 = port
        .parse()
        .map_err(|_| FetchError::InvalidUrl("URL port out of u16 range"))?;
    if parsed == 0 {
        return Err(FetchError::InvalidUrl("URL port must be non-zero"));
    }
    Ok(())
}

/// Parsed RFC 9110 `Content-Range: bytes <start>-<end>/<total|*>` header value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentRange {
    /// First byte position (inclusive).
    pub start: u64,
    /// Last byte position (inclusive, guaranteed `>= start`).
    pub end: u64,
    /// Complete representation length if known (`None` when `*`).
    pub total: Option<u64>,
}

impl ContentRange {
    /// Returns the number of bytes covered by this range (`end - start + 1`), or `None` on
    /// `u64` overflow (i.e. `0..=u64::MAX`).
    #[must_use]
    pub const fn len(&self) -> Option<u64> {
        (self.end - self.start).checked_add(1)
    }

    /// Always returns `false` for a valid RFC 9110 byte range since `start <= end`.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        false
    }
}

/// HTTP response metadata delivered once before streaming body chunks (Blueprint §14.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseHead {
    /// HTTP status code (e.g. `200`, `206`, `404`, `416`, `500`).
    pub status: u16,
    /// Response headers as received.
    pub headers: Vec<Header>,
    /// Final effective URL after any followed redirects.
    pub final_url: String,
    /// Expected body byte length if advertised by the server.
    pub content_length: Option<u64>,
    /// Parsed `Content-Range` if present and valid.
    pub content_range: Option<ContentRange>,
}

impl ResponseHead {
    /// Looks up the first header matching `name` (ASCII case-insensitive).
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.as_str())
    }

    /// Returns the `ETag` header value if present (for Blueprint §14.3 cache/range coherence).
    #[must_use]
    pub fn etag(&self) -> Option<&str> {
        self.header("etag")
    }
}

/// Result of validating an HTTP response against a requested [`ByteRange`] (Blueprint §14.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeOutcome {
    /// Server responded `206 Partial Content` with a validated [`ContentRange`] matching the request.
    Partial(ContentRange),
    /// Server responded `200 OK` with the full representation; the range request was not satisfied.
    FullResponseNotSatisfied,
    /// Server responded `416 Range Not Satisfiable`, optionally reporting the complete length.
    RangeNotSatisfiable {
        /// Complete representation length from `Content-Range: bytes */<total>`, if provided.
        total_length: Option<u64>,
    },
    /// Server returned another valid HTTP status code (e.g. `404`, `500`, `304`).
    OtherStatus(u16),
}

/// Errors produced by `lim-fetch` validation, transport, cancellation, or protocol checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The request URL is malformed or uses an unsupported scheme.
    InvalidUrl(&'static str),
    /// A request header name or value is invalid (e.g. contains CR/LF).
    InvalidHeader(&'static str),
    /// A requested [`ByteRange`] is invalid (e.g. `end < start` or `Suffix(0)`).
    InvalidRange(&'static str),
    /// The request was cancelled by the caller.
    Cancelled,
    /// The request exceeded its configured timeout.
    Timeout,
    /// A transport-layer failure occurred (DNS, TLS, connection reset, CORS, etc.).
    Network(String),
    /// A protocol-level violation occurred (malformed or mismatched `Content-Range`, redirect loop, etc.).
    Protocol(String),
    /// Fetch is unsupported on the current target or configuration.
    Unsupported(&'static str),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(msg) => write!(f, "invalid URL: {msg}"),
            Self::InvalidHeader(msg) => write!(f, "invalid header: {msg}"),
            Self::InvalidRange(msg) => write!(f, "invalid byte range: {msg}"),
            Self::Cancelled => f.write_str("fetch cancelled"),
            Self::Timeout => f.write_str("fetch timed out"),
            Self::Network(msg) => write!(f, "network error: {msg}"),
            Self::Protocol(msg) => write!(f, "protocol error: {msg}"),
            Self::Unsupported(msg) => write!(f, "fetch unsupported: {msg}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Parses an RFC 9110 `Content-Range` header of the form `bytes <start>-<end>/<total|*>`.
///
/// Enforces:
/// - `bytes` unit followed by a single ASCII space.
/// - Non-empty ASCII decimal digits for `start`, `end`, and optional `total`.
/// - `start <= end`.
/// - When `total` is present (`Some(t)`): `t > 0` and `end < t`.
pub fn parse_content_range(value: &str) -> Result<ContentRange, FetchError> {
    let trimmed = value.trim();
    let Some(rest) = strip_bytes_unit(trimmed) else {
        return Err(FetchError::Protocol(format!(
            "Content-Range must start with 'bytes ': {value:?}"
        )));
    };
    let Some((range_part, total_part)) = rest.split_once('/') else {
        return Err(FetchError::Protocol(format!(
            "Content-Range missing '/' delimiter: {value:?}"
        )));
    };
    let Some((start_str, end_str)) = range_part.split_once('-') else {
        return Err(FetchError::Protocol(format!(
            "Content-Range missing '-' delimiter: {value:?}"
        )));
    };

    let start = parse_strict_u64(start_str, "Content-Range start")?;
    let end = parse_strict_u64(end_str, "Content-Range end")?;
    if start > end {
        return Err(FetchError::Protocol(format!(
            "Content-Range start ({start}) > end ({end})"
        )));
    }

    let total = if total_part == "*" {
        None
    } else {
        let total_len = parse_strict_u64(total_part, "Content-Range total")?;
        if total_len == 0 || end >= total_len {
            return Err(FetchError::Protocol(format!(
                "Content-Range end ({end}) out of bounds for total ({total_len})"
            )));
        }
        Some(total_len)
    };

    Ok(ContentRange { start, end, total })
}

/// Parses an RFC 9110 unsatisfied-range `Content-Range: bytes */<complete-length>` header
/// (typically returned with HTTP `416 Range Not Satisfiable`).
pub fn parse_unsatisfied_content_range(value: &str) -> Result<u64, FetchError> {
    let trimmed = value.trim();
    let Some(rest) = strip_bytes_unit(trimmed) else {
        return Err(FetchError::Protocol(format!(
            "416 Content-Range must start with 'bytes ': {value:?}"
        )));
    };
    let Some(total_str) = rest.strip_prefix("*/") else {
        return Err(FetchError::Protocol(format!(
            "416 Content-Range must have 'bytes */<total>' syntax: {value:?}"
        )));
    };
    parse_strict_u64(total_str, "416 Content-Range total")
}

fn strip_bytes_unit(trimmed: &str) -> Option<&str> {
    let prefix = trimmed.get(..6)?;
    if prefix[..5].eq_ignore_ascii_case("bytes") && prefix.as_bytes()[5] == b' ' {
        Some(&trimmed[6..])
    } else {
        None
    }
}

fn parse_strict_u64(s: &str, label: &str) -> Result<u64, FetchError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(FetchError::Protocol(format!("{label} is not a valid u64: {s:?}")));
    }
    s.parse::<u64>()
        .map_err(|_| FetchError::Protocol(format!("{label} overflows u64: {s:?}")))
}

/// Validates a [`ResponseHead`] against a requested [`ByteRange`] per RFC 9110 and Blueprint §14.3:
/// - `206 Partial Content`: strictly parses/validates `Content-Range` against `requested` and
///   `content_length`, returning [`FetchError::Protocol`] on any missing header or mismatch.
/// - `200 OK`: preserves the full response and returns [`RangeOutcome::FullResponseNotSatisfied`].
/// - `416 Range Not Satisfiable`: preserves optional `bytes */<total>` length in
///   [`RangeOutcome::RangeNotSatisfiable`].
/// - Any other HTTP status (e.g. `404`, `500`, `304`): returns [`RangeOutcome::OtherStatus`].
pub fn validate_range_response(
    requested: &ByteRange,
    head: &ResponseHead,
) -> Result<RangeOutcome, FetchError> {
    // Ensure the requested range itself is valid.
    let _ = requested.to_header_value()?;

    match head.status {
        206 => {
            let parsed_from_header = match head.header("content-range") {
                Some(raw) => Some(parse_content_range(raw)?),
                None => None,
            };
            let content_range = match (parsed_from_header, head.content_range) {
                (Some(from_hdr), Some(from_field)) => {
                    if from_hdr != from_field {
                        return Err(FetchError::Protocol(
                            "ResponseHead.content_range conflicts with Content-Range header"
                                .to_string(),
                        ));
                    }
                    from_hdr
                }
                (Some(from_hdr), None) => from_hdr,
                (None, Some(from_field)) => {
                    if from_field.start > from_field.end {
                        return Err(FetchError::Protocol(
                            "ResponseHead.content_range has start > end".to_string(),
                        ));
                    }
                    if let Some(total) = from_field.total
                        && (total == 0 || from_field.end >= total)
                    {
                        return Err(FetchError::Protocol(
                            "ResponseHead.content_range end out of bounds for total".to_string(),
                        ));
                    }
                    from_field
                }
                (None, None) => {
                    return Err(FetchError::Protocol(
                        "206 Partial Content response is missing Content-Range".to_string(),
                    ));
                }
            };

            validate_range_match(*requested, content_range)?;

            if let Some(cl) = head.content_length {
                let expected = content_range.len().ok_or_else(|| {
                    FetchError::Protocol("Content-Range length overflowed u64".to_string())
                })?;
                if cl != expected {
                    return Err(FetchError::Protocol(format!(
                        "206 Content-Length ({cl}) does not match Content-Range length ({expected})"
                    )));
                }
            }

            Ok(RangeOutcome::Partial(content_range))
        }
        200 => Ok(RangeOutcome::FullResponseNotSatisfied),
        416 => {
            let total_length = match head.header("content-range") {
                Some(raw) => Some(parse_unsatisfied_content_range(raw)?),
                None => head.content_range.and_then(|cr| cr.total),
            };
            Ok(RangeOutcome::RangeNotSatisfiable { total_length })
        }
        status => Ok(RangeOutcome::OtherStatus(status)),
    }
}

fn validate_range_match(requested: ByteRange, actual: ContentRange) -> Result<(), FetchError> {
    match requested {
        ByteRange::From(req_start) => {
            if actual.start != req_start {
                return Err(FetchError::Protocol(format!(
                    "Content-Range start ({}) does not match requested From({req_start})",
                    actual.start
                )));
            }
            if let Some(total) = actual.total
                && actual.end + 1 != total
            {
                return Err(FetchError::Protocol(format!(
                    "Content-Range end ({}) does not reach total ({total}) for From({req_start})",
                    actual.end
                )));
            }
            Ok(())
        }
        ByteRange::Inclusive { start, end } => {
            if actual.start != start {
                return Err(FetchError::Protocol(format!(
                    "Content-Range start ({}) does not match requested start ({start})",
                    actual.start
                )));
            }
            if actual.end > end {
                return Err(FetchError::Protocol(format!(
                    "Content-Range end ({}) exceeds requested end ({end})",
                    actual.end
                )));
            }
            if let Some(total) = actual.total {
                let expected_end = end.min(total - 1);
                if actual.end != expected_end {
                    return Err(FetchError::Protocol(format!(
                        "Content-Range end ({}) does not match expected end ({expected_end}) for total ({total})",
                        actual.end
                    )));
                }
            }
            Ok(())
        }
        ByteRange::Suffix(suffix_len) => {
            if let Some(total) = actual.total {
                let expected_start = total.saturating_sub(suffix_len);
                let expected_end = total - 1;
                if actual.start != expected_start || actual.end != expected_end {
                    return Err(FetchError::Protocol(format!(
                        "Content-Range {}-{} does not match Suffix({suffix_len}) for total ({total})",
                        actual.start, actual.end
                    )));
                }
            } else {
                let Some(actual_len) = actual.len() else {
                    return Err(FetchError::Protocol(
                        "Content-Range length overflowed u64".to_string(),
                    ));
                };
                if actual_len > suffix_len {
                    return Err(FetchError::Protocol(format!(
                        "Content-Range length ({actual_len}) exceeds Suffix({suffix_len})"
                    )));
                }
            }
            Ok(())
        }
    }
}
