use std::collections::HashMap;
use std::convert::Infallible;
use std::path::{Path as FilePath, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, RwLock};

use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::{Path, State};
use axum::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, Response, StatusCode};
use axum::routing::get;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::infrastructure::http::webpki_client_builder;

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

#[derive(Clone)]
struct MediaEntry {
    source: MediaSource,
    content_type: HeaderValue,
}

#[derive(Clone)]
enum MediaSource {
    File(PathBuf),
    Bytes(Arc<Vec<u8>>),
    Remote {
        url: String,
        cookie_header: Option<HeaderValue>,
    },
    Live(Arc<LiveMedia>),
}

struct LiveMedia {
    chunks: StdMutex<Vec<Vec<u8>>>,
    completed: AtomicBool,
    expected_pcm_bytes: AtomicU64,
    notify: tokio::sync::Notify,
}

#[derive(Clone)]
pub struct LiveMediaWriter {
    media: Arc<LiveMedia>,
}

impl LiveMediaWriter {
    pub fn set_expected_pcm_bytes(&self, expected_pcm_bytes: u64) {
        let expected_pcm_bytes = expected_pcm_bytes.min(u64::from(u32::MAX) - 36);
        self.media
            .expected_pcm_bytes
            .store(expected_pcm_bytes, Ordering::Release);
        self.media.notify.notify_waiters();
    }

    pub fn push_pcm(&self, bytes: Vec<u8>) {
        if bytes.is_empty() || self.media.completed.load(Ordering::Acquire) {
            return;
        }
        self.media
            .chunks
            .lock()
            .expect("live media lock poisoned")
            .push(bytes);
        self.media.notify.notify_waiters();
    }

    pub fn finish(&self) {
        self.media.completed.store(true, Ordering::Release);
        self.media.notify.notify_waiters();
    }
}

pub struct NativeMediaGateway {
    origin: String,
    listener: Mutex<Option<TcpListener>>,
    entries: RwLock<HashMap<String, MediaEntry>>,
    remote_client: reqwest::Client,
}

impl NativeMediaGateway {
    pub async fn bind_local() -> Result<Self, MediaGatewayError> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let origin = format!("http://{}", listener.local_addr()?);
        Ok(Self {
            origin,
            listener: Mutex::new(Some(listener)),
            entries: RwLock::new(HashMap::new()),
            remote_client: webpki_client_builder()
                .user_agent("Mozilla/5.0 miaoBBMusic/0.1")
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
        self.entries
            .write()
            .expect("media registry poisoned")
            .remove(token)
            .is_some()
    }

    /// Only native-issued live registrations may be consumed by the media CLI.
    pub fn contains_registration(&self, url: &str) -> bool {
        let prefix = format!("{}/media/", self.origin);
        let Some(token) = url.strip_prefix(&prefix) else {
            return false;
        };
        self.entries
            .read()
            .expect("media registry poisoned")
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
            .header("Referer", "https://www.bilibili.com/");
        if let Some(cookie_header) = cookie_header {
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
        self.entries
            .write()
            .expect("media registry poisoned")
            .insert(
                token.clone(),
                MediaEntry {
                    source: MediaSource::File(path.canonicalize()?),
                    content_type,
                },
            );
        Ok(format!("{}/media/{token}", self.origin))
    }

    pub fn register_bytes(
        &self,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<String, MediaGatewayError> {
        self.register_source(MediaSource::Bytes(Arc::new(bytes)), content_type)
    }

    pub fn register_remote(
        &self,
        url: &str,
        content_type: &str,
        cookie_header: Option<&str>,
    ) -> Result<String, MediaGatewayError> {
        let parsed = reqwest::Url::parse(url).map_err(|_| MediaGatewayError::InvalidMediaPath)?;
        if !permits_secure_media_url(&parsed) {
            return Err(MediaGatewayError::InvalidMediaPath);
        }
        let cookie_header = cookie_header
            .filter(|_| permits_bilibili_cookie(&parsed))
            .map(HeaderValue::from_str)
            .transpose()
            .map_err(|_| MediaGatewayError::InvalidContentType)?;
        self.register_source(
            MediaSource::Remote {
                url: url.to_owned(),
                cookie_header,
            },
            content_type,
        )
    }

    pub fn register_live_wav(&self) -> Result<(String, LiveMediaWriter), MediaGatewayError> {
        let media = Arc::new(LiveMedia {
            chunks: StdMutex::new(Vec::new()),
            completed: AtomicBool::new(false),
            expected_pcm_bytes: AtomicU64::new(0),
            notify: tokio::sync::Notify::new(),
        });
        let url = self.register_source(MediaSource::Live(media.clone()), "audio/wav")?;
        Ok((url, LiveMediaWriter { media }))
    }

    fn register_source(
        &self,
        source: MediaSource,
        content_type: &str,
    ) -> Result<String, MediaGatewayError> {
        let content_type = HeaderValue::from_str(content_type)
            .map_err(|_| MediaGatewayError::InvalidContentType)?;
        let token = Uuid::new_v4().simple().to_string();
        self.entries
            .write()
            .expect("media registry poisoned")
            .insert(
                token.clone(),
                MediaEntry {
                    source,
                    content_type,
                },
            );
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
        .entries
        .read()
        .expect("media registry poisoned")
        .get(&token)
        .cloned();
    let Some(entry) = entry else {
        return response(StatusCode::NOT_FOUND, Body::empty(), &[], None);
    };
    if let MediaSource::Remote { url, cookie_header } = &entry.source {
        let Ok(upstream) = gateway
            .remote_request(url, cookie_header.as_ref(), request_headers.get(RANGE))
            .send()
            .await
        else {
            return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
        };
        let status = upstream.status();
        let headers = upstream.headers().clone();
        let mut builder = Response::builder()
            .status(status)
            .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
            .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(ACCEPT_RANGES, "bytes")
            .header(CONTENT_TYPE, entry.content_type);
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
    if let MediaSource::Live(media) = &entry.source {
        let media = media.clone();
        let Some(expected_pcm_bytes) = wait_for_expected_pcm_bytes(&media).await else {
            return response(StatusCode::GONE, Body::empty(), &[], None);
        };
        let expected_pcm_bytes = expected_pcm_bytes as u32;
        let total = expected_pcm_bytes as usize + 44;
        let requested_range = request_headers
            .get(RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| parse_range(value, total));
        let (start, end) = requested_range.unwrap_or((0, total - 1));
        let header = wav_stream_header(expected_pcm_bytes);
        let stream = async_stream::stream! {
            let mut position = start;
            while position <= end {
                if position < header.len() {
                    let slice_end = (end + 1).min(header.len());
                    yield Ok::<_, Infallible>(header[position..slice_end].to_vec());
                    position = slice_end;
                    continue;
                }
                let notified = media.notify.notified();
                if let Some(chunk) = live_pcm_slice(&media, position - header.len(), end + 1 - position) {
                    position += chunk.len();
                    yield Ok(chunk);
                    continue;
                }
                if media.completed.load(Ordering::Acquire) {
                    break;
                }
                notified.await;
            }
        };
        let mut builder = Response::builder()
            .status(if requested_range.is_some() {
                StatusCode::PARTIAL_CONTENT
            } else {
                StatusCode::OK
            })
            .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
            .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(ACCEPT_RANGES, "bytes")
            .header(CONTENT_TYPE, entry.content_type)
            .header(CONTENT_LENGTH, end + 1 - start);
        if requested_range.is_some() {
            builder = builder.header(CONTENT_RANGE, format!("bytes {start}-{end}/{total}"));
        }
        return builder
            .body(Body::from_stream(stream))
            .expect("valid live media response");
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

async fn wait_for_expected_pcm_bytes(media: &LiveMedia) -> Option<u64> {
    loop {
        let notified = media.notify.notified();
        let expected = media.expected_pcm_bytes.load(Ordering::Acquire);
        if expected > 0 {
            return Some(expected);
        }
        if media.completed.load(Ordering::Acquire) {
            return None;
        }
        notified.await;
    }
}

fn live_pcm_slice(media: &LiveMedia, offset: usize, maximum: usize) -> Option<Vec<u8>> {
    let chunks = media.chunks.lock().expect("live media lock poisoned");
    let mut chunk_start = 0;
    for chunk in chunks.iter() {
        let chunk_end = chunk_start + chunk.len();
        if offset < chunk_end {
            let local_start = offset.saturating_sub(chunk_start);
            let local_end = (local_start + maximum).min(chunk.len());
            return Some(chunk[local_start..local_end].to_vec());
        }
        chunk_start = chunk_end;
    }
    None
}

fn wav_stream_header(expected_pcm_bytes: u32) -> Vec<u8> {
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(expected_pcm_bytes + 36).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16_u32.to_le_bytes());
    header.extend_from_slice(&1_u16.to_le_bytes());
    header.extend_from_slice(&2_u16.to_le_bytes());
    header.extend_from_slice(&44_100_u32.to_le_bytes());
    header.extend_from_slice(&(44_100_u32 * 4).to_le_bytes());
    header.extend_from_slice(&4_u16.to_le_bytes());
    header.extend_from_slice(&16_u16.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&expected_pcm_bytes.to_le_bytes());
    header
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

fn parse_range(value: &str, total: usize) -> Option<(usize, usize)> {
    let range = value.strip_prefix("bytes=")?;
    let (start, end) = range.split_once('-')?;
    let start: usize = start.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end.is_empty() {
        total - 1
    } else {
        end.parse().ok()?
    };
    Some((start, end.min(total - 1))).filter(|(start, end)| start <= end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{COOKIE, REFERER};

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
        let entries = gateway.entries.read().unwrap();
        let MediaSource::Remote { cookie_header, .. } = &entries[token].source else {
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
}
