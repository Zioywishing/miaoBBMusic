use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path as FilePath, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::{Path, State};
use axum::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_EXPOSE_HEADERS, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_TYPE, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, Response, StatusCode};
use axum::routing::get;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::infrastructure::http::webpki_client_builder;

const DEFAULT_MAX_ENTRIES: usize = 4096;
const CHROME_DESKTOP_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

#[derive(Debug, Error)]
pub enum MediaGatewayError {
    #[error("media gateway I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("media path is not an existing absolute file")]
    InvalidMediaPath,
    #[error("media content type is invalid")]
    InvalidContentType,
    #[error("media gateway has already started")]
    AlreadyStarted,
}

type RemoteKey = (String, Option<String>);

#[derive(Clone)]
struct MediaEntry {
    identity: Arc<RwLock<serde_json::Value>>,
    source: MediaSource,
    content_type: HeaderValue,
    generation: u64,
    remote_key: Option<RemoteKey>,
}

#[derive(Clone)]
enum MediaSource {
    File(PathBuf),
    Bytes(Arc<Vec<u8>>),
    Remote {
        urls: Vec<String>,
        active_index: Arc<AtomicUsize>,
        cookie_header: Option<HeaderValue>,
        headers: Option<HeaderMap>,
    },
}

struct MediaRegistry {
    entries: HashMap<String, MediaEntry>,
    remote_index: HashMap<RemoteKey, String>,
    order: VecDeque<(String, u64)>,
    generation: u64,
    max_entries: usize,
}

impl MediaRegistry {
    fn new(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            remote_index: HashMap::new(),
            order: VecDeque::new(),
            generation: 0,
            max_entries: max_entries.max(1),
        }
    }

    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn touch(&mut self, token: &str) {
        let generation = self.next_generation();
        if let Some(entry) = self.entries.get_mut(token) {
            entry.generation = generation;
            self.order.push_back((token.to_owned(), generation));
            self.compact_order_if_needed();
        }
    }

    fn insert(
        &mut self,
        token: String,
        source: MediaSource,
        content_type: HeaderValue,
        remote_key: Option<RemoteKey>,
    ) {
        self.evict_if_needed();
        let generation = self.next_generation();
        if let Some(ref key) = remote_key {
            self.remote_index.insert(key.clone(), token.clone());
        }
        self.entries.insert(
            token.clone(),
            MediaEntry {
                identity: Arc::new(RwLock::new(serde_json::Value::Null)),
                source,
                content_type,
                generation,
                remote_key,
            },
        );
        self.order.push_back((token, generation));
        self.compact_order_if_needed();
    }

    fn remove(&mut self, token: &str) -> bool {
        let Some(removed) = self.entries.remove(token) else {
            return false;
        };
        if let Some(ref key) = removed.remote_key
            && self
                .remote_index
                .get(key)
                .is_some_and(|mapped| mapped == token)
        {
            self.remote_index.remove(key);
        }
        true
    }

    fn evict_if_needed(&mut self) {
        while self.entries.len() >= self.max_entries {
            let Some((old_token, old_generation)) = self.order.pop_front() else {
                break;
            };
            let is_live = self
                .entries
                .get(&old_token)
                .is_some_and(|entry| entry.generation == old_generation);
            if is_live {
                self.remove(&old_token);
            }
        }
    }

    fn compact_order_if_needed(&mut self) {
        let limit = self.max_entries.saturating_mul(4);
        if self.order.len() > limit {
            let entries = &self.entries;
            self.order.retain(|(token, generation)| {
                entries
                    .get(token)
                    .is_some_and(|entry| entry.generation == *generation)
            });
        }
    }
}

pub struct NativeMediaGateway {
    origin: String,
    listener: Mutex<Option<TcpListener>>,
    registry: RwLock<MediaRegistry>,
    remote_client: reqwest::Client,
}

impl NativeMediaGateway {
    pub async fn bind_local() -> Result<Self, MediaGatewayError> {
        Self::bind_local_with_max_entries(DEFAULT_MAX_ENTRIES).await
    }

    pub async fn bind_local_with_max_entries(
        max_entries: usize,
    ) -> Result<Self, MediaGatewayError> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let origin = format!("http://{}", listener.local_addr()?);
        Ok(Self {
            origin,
            listener: Mutex::new(Some(listener)),
            registry: RwLock::new(MediaRegistry::new(max_entries)),
            remote_client: webpki_client_builder()
                .user_agent(CHROME_DESKTOP_USER_AGENT)
                .referer(true)
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() < 10 && permits_secure_media_url(attempt.url()) {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
                .expect("valid media proxy client"),
        })
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn entry_count(&self) -> usize {
        self.registry
            .read()
            .expect("media registry poisoned")
            .entries
            .len()
    }

    /// Release a registration owned by a media/artifact lease. Already-started
    /// requests may drain their Arc, while subsequent requests return 404.
    pub fn unregister(&self, resource_url: &str) -> bool {
        let prefix = format!("{}/media/", self.origin);
        let Some(token) = resource_url.strip_prefix(&prefix) else {
            return false;
        };
        if token.len() != 32 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return false;
        }
        self.registry
            .write()
            .expect("media registry poisoned")
            .remove(token)
    }

    pub fn resource_identity(&self, url: &str) -> Option<serde_json::Value> {
        let token = url.strip_prefix(&format!("{}/media/", self.origin))?;
        let entry = self
            .registry
            .read()
            .expect("media registry poisoned")
            .entries
            .get(token)
            .cloned()?;
        let identity = entry.identity.read().unwrap().clone();
        Some(identity)
    }

    /// Resolve a gateway proxy URL back to its original remote HTTPS URL if registered.
    pub fn remote_url_for(&self, resource_url: &str) -> Option<String> {
        let prefix = format!("{}/media/", self.origin);
        let token = resource_url.strip_prefix(&prefix)?;
        let registry = self.registry.read().expect("media registry poisoned");
        let entry = registry.entries.get(token)?;
        match &entry.source {
            MediaSource::Remote { urls, active_index, .. } => {
                if urls.is_empty() {
                    return None;
                }
                let idx = active_index.load(Ordering::Relaxed) % urls.len();
                urls.get(idx).or_else(|| urls.first()).cloned()
            }
            _ => None,
        }
    }

    /// Only native-issued live registrations may be consumed by the media CLI.
    pub fn contains_registration(&self, url: &str) -> bool {
        let prefix = format!("{}/media/", self.origin);
        let Some(token) = url.strip_prefix(&prefix) else {
            return false;
        };
        self.registry
            .read()
            .expect("media registry poisoned")
            .entries
            .contains_key(token)
    }

    fn remote_request(
        &self,
        url: &str,
        cookie_header: Option<&HeaderValue>,
        range: Option<&HeaderValue>,
    ) -> reqwest::RequestBuilder {
        let mut request = self
            .remote_client
            .get(url)
            .header("Referer", "https://www.bilibili.com/")
            .header("Origin", "https://www.bilibili.com");
        if let Some(cookie_header) = cookie_header
            && reqwest::Url::parse(url)
                .ok()
                .is_some_and(|parsed| permits_bilibili_cookie(&parsed))
        {
            request = request.header(reqwest::header::COOKIE, cookie_header.clone());
        }
        if let Some(range) = range {
            request = request.header(RANGE, range.clone());
        }
        request
    }

    pub fn register(
        &self,
        path: &FilePath,
        content_type: &str,
    ) -> Result<String, MediaGatewayError> {
        if !path.is_absolute() || !path.is_file() {
            return Err(MediaGatewayError::InvalidMediaPath);
        }
        let content_type = HeaderValue::from_str(content_type)
            .map_err(|_| MediaGatewayError::InvalidContentType)?;
        let token = Uuid::new_v4().simple().to_string();
        self.registry
            .write()
            .expect("media registry poisoned")
            .insert(
                token.clone(),
                MediaSource::File(path.canonicalize()?),
                content_type,
                None,
            );
        Ok(format!("{}/media/{token}", self.origin))
    }

    pub fn register_bytes(
        &self,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<String, MediaGatewayError> {
        self.register_source(MediaSource::Bytes(Arc::new(bytes)), content_type, None)
    }

    pub fn register_remote(
        &self,
        url: &str,
        content_type: &str,
        cookie_header: Option<&str>,
    ) -> Result<String, MediaGatewayError> {
        self.register_remote_with_fallbacks(&[url.to_owned()], content_type, cookie_header)
    }

    pub fn register_remote_with_fallbacks(
        &self,
        urls: &[String],
        content_type: &str,
        cookie_header: Option<&str>,
    ) -> Result<String, MediaGatewayError> {
        let mut valid_urls = Vec::with_capacity(urls.len());
        let mut seen = HashSet::new();
        let mut any_bilibili_host = false;
        for raw in urls {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(parsed) = reqwest::Url::parse(trimmed) else {
                continue;
            };
            if !permits_secure_media_url(&parsed) {
                continue;
            }
            if seen.insert(trimmed.to_owned()) {
                if permits_bilibili_cookie(&parsed) {
                    any_bilibili_host = true;
                }
                valid_urls.push(trimmed.to_owned());
            }
        }
        if valid_urls.is_empty() {
            return Err(MediaGatewayError::InvalidMediaPath);
        }
        let cookie_header = cookie_header
            .filter(|_| any_bilibili_host)
            .map(HeaderValue::from_str)
            .transpose()
            .map_err(|_| MediaGatewayError::InvalidContentType)?;
        let content_type = HeaderValue::from_str(content_type)
            .map_err(|_| MediaGatewayError::InvalidContentType)?;
        let key_url = if valid_urls.len() == 1 {
            valid_urls[0].clone()
        } else {
            valid_urls.join("\n")
        };
        let remote_key: RemoteKey = (
            key_url,
            cookie_header
                .as_ref()
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
        );
        let mut registry = self.registry.write().expect("media registry poisoned");
        if let Some(existing_token) = registry.remote_index.get(&remote_key).cloned()
            && registry.entries.contains_key(&existing_token)
        {
            registry.touch(&existing_token);
            return Ok(format!("{}/media/{existing_token}", self.origin));
        }
        let token = Uuid::new_v4().simple().to_string();
        registry.insert(
            token.clone(),
            MediaSource::Remote {
                urls: valid_urls,
                active_index: Arc::new(AtomicUsize::new(0)),
                cookie_header,
                headers: None,
            },
            content_type,
            Some(remote_key),
        );
        Ok(format!("{}/media/{token}", self.origin))
    }

    /// Headers explicitly supplied by an installed trusted plugin. Unlike app
    /// account injection this does not infer or restrict the credential origin.
    pub fn register_remote_headers(
        &self,
        url: &str,
        content_type: &str,
        headers: HeaderMap,
    ) -> Result<String, MediaGatewayError> {
        let parsed = reqwest::Url::parse(url).map_err(|_| MediaGatewayError::InvalidMediaPath)?;
        if !["http", "https"].contains(&parsed.scheme()) {
            return Err(MediaGatewayError::InvalidMediaPath);
        }
        self.register_source(
            MediaSource::Remote {
                urls: vec![url.into()],
                active_index: Arc::new(AtomicUsize::new(0)),
                cookie_header: None,
                headers: Some(headers),
            },
            content_type,
            None,
        )
    }

    fn register_source(
        &self,
        source: MediaSource,
        content_type: &str,
        remote_key: Option<RemoteKey>,
    ) -> Result<String, MediaGatewayError> {
        let content_type = HeaderValue::from_str(content_type)
            .map_err(|_| MediaGatewayError::InvalidContentType)?;
        let token = Uuid::new_v4().simple().to_string();
        self.registry
            .write()
            .expect("media registry poisoned")
            .insert(token.clone(), source, content_type, remote_key);
        Ok(format!("{}/media/{token}", self.origin))
    }

    pub async fn serve(self: Arc<Self>) -> Result<(), MediaGatewayError> {
        let listener = self
            .listener
            .lock()
            .await
            .take()
            .ok_or(MediaGatewayError::AlreadyStarted)?;
        let router = Router::new()
            .route("/media/{token}", get(serve_media).options(cors_preflight))
            .with_state(self);
        axum::serve(listener, router).await?;
        Ok(())
    }
}

fn should_failover_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 403 | 404 | 410 | 412) || status.is_server_error()
}

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub fn permits_secure_media_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some()
}

pub fn permits_bilibili_cookie(url: &reqwest::Url) -> bool {
    url.host_str()
        .is_some_and(|host| host_matches(host, "bilibili.com"))
}

async fn cors_preflight() -> Response<Body> {
    response(StatusCode::NO_CONTENT, Body::empty(), &[], None)
}

async fn serve_media(
    State(gateway): State<Arc<NativeMediaGateway>>,
    Path(token): Path<String>,
    request_headers: HeaderMap,
) -> Response<Body> {
    let entry = gateway
        .registry
        .read()
        .expect("media registry poisoned")
        .entries
        .get(&token)
        .cloned();
    let Some(entry) = entry else {
        return response(StatusCode::NOT_FOUND, Body::empty(), &[], None);
    };
    if let MediaSource::Remote {
        urls,
        active_index,
        cookie_header,
        headers,
    } = &entry.source
    {
        if urls.is_empty() {
            return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
        }
        let start_idx = active_index.load(Ordering::Relaxed) % urls.len();
        let mut chosen: Option<(usize, reqwest::Response)> = None;
        for offset in 0..urls.len() {
            let idx = (start_idx + offset) % urls.len();
            let candidate_url = &urls[idx];
            let request = if let Some(headers) = headers {
                let mut headers = headers.clone();
                if let Some(range) = request_headers.get(RANGE) {
                    headers.insert(RANGE, range.clone());
                }
                gateway.remote_client.get(candidate_url).headers(headers)
            } else {
                gateway.remote_request(
                    candidate_url,
                    cookie_header.as_ref(),
                    request_headers.get(RANGE),
                )
            };
            let Ok(upstream) = request.send().await else {
                continue;
            };
            let status = upstream.status();
            let has_more_candidates = offset + 1 < urls.len();
            if should_failover_status(status) && has_more_candidates {
                continue;
            }
            chosen = Some((idx, upstream));
            break;
        }
        let Some((winning_idx, upstream)) = chosen else {
            return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
        };
        let status = upstream.status();
        if status.is_success() {
            active_index.store(winning_idx, Ordering::Relaxed);
        }
        let headers = upstream.headers().clone();
        let etag = headers
            .get(reqwest::header::ETAG)
            .and_then(|value| value.to_str().ok())
            .filter(|etag| !etag.starts_with("W/"));
        *entry.identity.write().unwrap() = serde_json::json!({
            "etag": etag,
            "verified": etag.is_some(),
            "kind": if etag.is_some() { "strong-etag" } else { "unverified" }
        });
        let effective_content_type = headers
            .get(CONTENT_TYPE)
            .filter(|value| {
                value
                    .to_str()
                    .ok()
                    .map(str::trim)
                    .is_some_and(|ct| {
                        !ct.is_empty() && !ct.eq_ignore_ascii_case("application/octet-stream")
                    })
            })
            .cloned()
            .unwrap_or_else(|| entry.content_type.clone());
        let mut builder = Response::builder()
            .status(status)
            .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(
                ACCESS_CONTROL_EXPOSE_HEADERS,
                "Content-Range, Content-Length, Accept-Ranges, ETag, Last-Modified",
            )
            .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
            .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(ACCEPT_RANGES, "bytes")
            .header(CONTENT_TYPE, effective_content_type);
        for name in [reqwest::header::ETAG, reqwest::header::LAST_MODIFIED] {
            if let Some(value) = headers.get(&name) {
                builder = builder.header(name, value);
            }
        }
        if let Some(value) = headers.get(CONTENT_LENGTH) {
            builder = builder.header(CONTENT_LENGTH, value);
        }
        if let Some(value) = headers.get(CONTENT_RANGE) {
            builder = builder.header(CONTENT_RANGE, value);
        }
        return builder
            .body(Body::from_stream(upstream.bytes_stream()))
            .expect("valid proxy response");
    }
    let mut file = match &entry.source {
        MediaSource::File(path) => match tokio::fs::File::open(path).await {
            Ok(file) => Some(file),
            Err(_) => return response(StatusCode::NOT_FOUND, Body::empty(), &[], None),
        },
        _ => None,
    };
    let total = if let Some(file) = &file {
        match file.metadata().await {
            Ok(metadata) => metadata.len(),
            Err(_) => return response(StatusCode::INTERNAL_SERVER_ERROR, Body::empty(), &[], None),
        }
    } else if let MediaSource::Bytes(bytes) = &entry.source {
        bytes.len() as u64
    } else {
        unreachable!()
    };
    let requested = match request_headers.get(RANGE) {
        None => None,
        Some(value) => match value
            .to_str()
            .ok()
            .and_then(|value| parse_byte_range(value, total))
        {
            Some(range) => Some(range),
            None => {
                return response(
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    Body::empty(),
                    &[(CONTENT_RANGE, format!("bytes */{total}"))],
                    None,
                );
            }
        },
    };
    let (start, length) = requested.map_or((0, total), |(start, end)| (start, end - start + 1));
    let body = if let Some(mut file) = file.take() {
        if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return response(StatusCode::INTERNAL_SERVER_ERROR, Body::empty(), &[], None);
        }
        Body::from_stream(async_stream::stream! {
            let mut remaining = length;
            while remaining > 0 {
                let mut buffer = vec![0_u8; remaining.min(64 * 1024) as usize];
                let read = match file.read(&mut buffer).await { Ok(read) => read, Err(error) => { yield Err(error); break; } };
                if read == 0 { yield Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "media truncated during response")); break; }
                buffer.truncate(read);
                remaining -= read as u64;
                yield Ok::<_, std::io::Error>(buffer);
            }
        })
    } else if let MediaSource::Bytes(bytes) = &entry.source {
        Body::from(bytes[start as usize..(start + length) as usize].to_vec())
    } else {
        unreachable!()
    };
    let mut headers = vec![(CONTENT_LENGTH, length.to_string())];
    if let Some((start, end)) = requested {
        headers.push((CONTENT_RANGE, format!("bytes {start}-{end}/{total}")));
    }
    response(
        if requested.is_some() {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        },
        body,
        &headers,
        Some(entry.content_type),
    )
}

fn response(
    status: StatusCode,
    body: Body,
    extra_headers: &[(axum::http::HeaderName, String)],
    content_type: Option<HeaderValue>,
) -> Response<Body> {
    let size = body.size_hint().exact().unwrap_or(0);
    let mut response = Response::builder()
        .status(status)
        .header(ACCEPT_RANGES, "bytes")
        .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(
            ACCESS_CONTROL_EXPOSE_HEADERS,
            "Content-Range, Content-Length, Accept-Ranges, ETag, Last-Modified",
        )
        .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
        .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
        .header(CONTENT_LENGTH, size.to_string());
    if let Some(content_type) = content_type {
        response = response.header(CONTENT_TYPE, content_type);
    }
    for (name, value) in extra_headers {
        response
            .headers_mut()
            .expect("valid response builder")
            .insert(
                name.clone(),
                HeaderValue::from_str(value).expect("valid response header"),
            );
    }
    response.body(body).expect("valid media response")
}

fn parse_byte_range(value: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    if start.is_empty() {
        let suffix: u64 = end.parse().ok()?;
        return (suffix > 0).then_some((total.saturating_sub(suffix), total - 1));
    }
    let start: u64 = start.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end.is_empty() {
        total - 1
    } else {
        end.parse::<u64>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{COOKIE, ORIGIN, REFERER};

    #[tokio::test]
    async fn remote_media_request_keeps_the_native_bilibili_session_private() {
        let gateway = NativeMediaGateway::bind_local().await.unwrap();
        let request = gateway
            .remote_request(
                "https://api.bilibili.com/video.mp4",
                Some(&HeaderValue::from_static("SESSDATA=secret")),
                None,
            )
            .build()
            .unwrap();

        assert_eq!(request.headers()[REFERER], "https://www.bilibili.com/");
        assert_eq!(request.headers()[ORIGIN], "https://www.bilibili.com");
        assert_eq!(request.headers()[COOKIE], "SESSDATA=secret");
    }

    #[tokio::test]
    async fn remote_registry_rejects_cleartext_and_strips_cookies_from_untrusted_hosts() {
        let gateway = NativeMediaGateway::bind_local().await.unwrap();
        assert!(
            gateway
                .register_remote("http://example.com/video.mp4", "video/mp4", None)
                .is_err()
        );
        let url = gateway
            .register_remote(
                "https://example.com/video.m4s",
                "video/mp4",
                Some("SESSDATA=secret"),
            )
            .unwrap();
        let token = url.rsplit('/').next().unwrap();
        let registry = gateway.registry.read().unwrap();
        let MediaSource::Remote { cookie_header, .. } = &registry.entries[token].source else {
            panic!("remote source expected");
        };
        assert!(cookie_header.is_none());
        assert!(!permits_bilibili_cookie(
            &reqwest::Url::parse("https://bilibili.com.example.com/video").unwrap()
        ));
        assert!(permits_bilibili_cookie(
            &reqwest::Url::parse("https://api.bilibili.com/video").unwrap()
        ));
        assert!(!permits_secure_media_url(
            &reqwest::Url::parse("http://api.bilibili.com/video").unwrap()
        ));
    }

    #[tokio::test]
    async fn remote_gateway_fails_over_on_403_and_sticks_to_healthy_backup_mirror() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let primary_hits = Arc::new(AtomicUsize::new(0));
        let backup_hits = Arc::new(AtomicUsize::new(0));

        let primary_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let primary_addr = primary_listener.local_addr().unwrap();
        let primary_hits_task = primary_hits.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = primary_listener.accept().await {
                primary_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nopenresty",
                    )
                    .await;
            }
        });

        let backup_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let backup_addr = backup_listener.local_addr().unwrap();
        let backup_hits_task = backup_hits.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = backup_listener.accept().await {
                backup_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes 0-5/12\r\nContent-Length: 6\r\nConnection: close\r\n\r\nBACKUP",
                    )
                    .await;
            }
        });

        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        let media_url = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![
                        format!("http://{primary_addr}/flaky-mcdn.m4s"),
                        format!("http://{backup_addr}/healthy-upos.m4s"),
                    ],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    headers: None,
                },
                "video/mp4",
                None,
            )
            .unwrap();
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        let client = reqwest::Client::new();
        let first = client
            .get(&media_url)
            .header(RANGE, "bytes=0-5")
            .send()
            .await
            .unwrap();
        assert_eq!(first.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            first.headers()[CONTENT_RANGE],
            "bytes 0-5/12"
        );
        assert_eq!(first.bytes().await.unwrap().as_ref(), b"BACKUP");
        assert_eq!(primary_hits.load(Ordering::SeqCst), 1);
        assert_eq!(backup_hits.load(Ordering::SeqCst), 1);

        // Second Range request MUST jump directly to the sticky healthy backup without hitting primary again!
        let second = client
            .get(&media_url)
            .header(RANGE, "bytes=0-5")
            .send()
            .await
            .unwrap();
        assert_eq!(second.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(second.bytes().await.unwrap().as_ref(), b"BACKUP");
        assert_eq!(primary_hits.load(Ordering::SeqCst), 1);
        assert_eq!(backup_hits.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn remote_gateway_fails_over_on_502_and_dropped_connection() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let bad_502_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let bad_502_addr = bad_502_listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = bad_502_listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
        });

        let drop_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let drop_addr = drop_listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((socket, _)) = drop_listener.accept().await {
                drop(socket);
            }
        });

        let ok_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let ok_addr = ok_listener.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = ok_listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: 4\r\nConnection: close\r\n\r\nOKAY",
                    )
                    .await;
            }
        });

        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        let media_url = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![
                        format!("http://{bad_502_addr}/pcdn-502.m4s"),
                        format!("http://{drop_addr}/pcdn-drop.m4s"),
                        format!("http://{ok_addr}/mirror-ok.m4s"),
                    ],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    headers: None,
                },
                "audio/mp4",
                None,
            )
            .unwrap();
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        let resp = reqwest::Client::new().get(&media_url).send().await.unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        assert_eq!(resp.bytes().await.unwrap().as_ref(), b"OKAY");
    }
}
