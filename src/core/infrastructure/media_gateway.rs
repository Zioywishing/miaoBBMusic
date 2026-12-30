use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path as FilePath, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, HttpBody};
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_EXPOSE_HEADERS, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_TYPE, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, Response, StatusCode};
use axum::routing::get;
use serde::Deserialize;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, watch};
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::infrastructure::http::{ResettableClient, webpki_client_builder};
use crate::infrastructure::image_variants::{
    CompositeImageResolver, ImageFormatPref, ImageTier, ImageVariantResolver,
};

const DEFAULT_MAX_ENTRIES: usize = 4096;
const LIVE_HLS_MAX_SESSIONS: usize = 64;
const LIVE_HLS_MAX_SEGMENTS_PER_TOKEN: usize = 128;
const LIVE_HLS_MAX_PLAYLIST_BYTES: usize = 512 * 1024;
pub const UPSTREAM_BOUNDED_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
const CDN_HEALTH_MAX_HOSTS: usize = 256;
const CDN_FAIL_DEMOTE_TTL: Duration = Duration::from_secs(120);
const CDN_REPEAT_FAIL_DEMOTE_TTL: Duration = Duration::from_secs(300);
const CDN_SLOW_DEMOTE_TTL: Duration = Duration::from_secs(60);
const CDN_BOUNDED_PREF_TTL: Duration = Duration::from_secs(600);
const DEFAULT_MEDIA_HEDGE_DELAY: Duration = Duration::from_millis(200);
const DEFAULT_LIVE_HLS_HEDGE_DELAY: Duration = Duration::from_millis(300);
const MAX_HEDGED_INFLIGHT: usize = 3;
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

type RemoteKey = (String, Option<String>, Option<String>);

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
        referer: Option<HeaderValue>,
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

#[derive(Default)]
struct LiveSegmentAllowlist {
    by_id: HashMap<String, String>,
    by_url: HashMap<String, String>,
    order: VecDeque<String>,
}

impl LiveSegmentAllowlist {
    fn register_or_refresh(&mut self, upstream_url: String) -> String {
        if let Some(existing_id) = self.by_url.get(&upstream_url).cloned() {
            if let Some(pos) = self.order.iter().position(|id| id == &existing_id) {
                self.order.remove(pos);
            }
            self.order.push_back(existing_id.clone());
            return existing_id;
        }
        while self.by_id.len() >= LIVE_HLS_MAX_SEGMENTS_PER_TOKEN {
            let Some(oldest_id) = self.order.pop_front() else {
                break;
            };
            if let Some(old_url) = self.by_id.remove(&oldest_id) {
                self.by_url.remove(&old_url);
            }
        }
        let seg_id = Uuid::new_v4().simple().to_string();
        self.by_id.insert(seg_id.clone(), upstream_url.clone());
        self.by_url.insert(upstream_url, seg_id.clone());
        self.order.push_back(seg_id.clone());
        seg_id
    }

    fn lookup(&self, seg_id: &str) -> Option<String> {
        self.by_id.get(seg_id).cloned()
    }
}

#[derive(Clone)]
struct LiveHlsSession {
    playlist_urls: Vec<String>,
    active_index: Arc<AtomicUsize>,
    segments: Arc<RwLock<LiveSegmentAllowlist>>,
    #[cfg(test)]
    allow_insecure_for_test: bool,
}

#[derive(Default)]
struct LiveHlsRegistry {
    sessions: HashMap<String, LiveHlsSession>,
    order: VecDeque<String>,
}

impl LiveHlsRegistry {
    fn insert(&mut self, token: String, session: LiveHlsSession) {
        while self.sessions.len() >= LIVE_HLS_MAX_SESSIONS {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.sessions.remove(&oldest);
        }
        self.sessions.insert(token.clone(), session);
        self.order.push_back(token);
    }

    fn remove(&mut self, token: &str) -> bool {
        if self.sessions.remove(token).is_some() {
            if let Some(pos) = self.order.iter().position(|id| id == token) {
                self.order.remove(pos);
            }
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Debug)]
struct HostHealthEntry {
    demoted_until: Option<Instant>,
    slow_until: Option<Instant>,
    prefers_bounded_until: Option<Instant>,
    consecutive_failures: u32,
    last_seen: Instant,
}

#[derive(Default)]
struct CdnHostHealth {
    hosts: HashMap<String, HostHealthEntry>,
}

fn url_host_key(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    match parsed.port() {
        Some(port) => Some(format!("{host}:{port}")),
        None => Some(host),
    }
}

impl CdnHostHealth {
    fn host_rank(&self, url: &str, now: Instant) -> u8 {
        let Some(key) = url_host_key(url) else {
            return 0;
        };
        let Some(entry) = self.hosts.get(&key) else {
            return 0;
        };
        if entry.demoted_until.is_some_and(|until| until > now) {
            2
        } else if entry.slow_until.is_some_and(|until| until > now) {
            1
        } else {
            0
        }
    }

    fn prefers_bounded(&self, url: &str, now: Instant) -> bool {
        if host_prefers_bounded_range(url) {
            return true;
        }
        let Some(key) = url_host_key(url) else {
            return false;
        };
        self.hosts
            .get(&key)
            .and_then(|entry| entry.prefers_bounded_until)
            .is_some_and(|until| until > now)
    }

    fn entry_mut(&mut self, url: &str, now: Instant) -> Option<&mut HostHealthEntry> {
        let key = url_host_key(url)?;
        if !self.hosts.contains_key(&key) && self.hosts.len() >= CDN_HEALTH_MAX_HOSTS {
            if let Some(oldest_key) = self
                .hosts
                .iter()
                .min_by_key(|(_, entry)| entry.last_seen)
                .map(|(k, _)| k.clone())
            {
                self.hosts.remove(&oldest_key);
            }
        }
        let entry = self.hosts.entry(key).or_insert_with(|| HostHealthEntry {
            demoted_until: None,
            slow_until: None,
            prefers_bounded_until: None,
            consecutive_failures: 0,
            last_seen: now,
        });
        entry.last_seen = now;
        Some(entry)
    }

    fn record_success(&mut self, url: &str, learned_bounded: bool, now: Instant) {
        if let Some(entry) = self.entry_mut(url, now) {
            entry.demoted_until = None;
            entry.slow_until = None;
            entry.consecutive_failures = 0;
            if learned_bounded {
                entry.prefers_bounded_until = Some(now + CDN_BOUNDED_PREF_TTL);
            }
        }
    }

    fn record_failure(&mut self, url: &str, now: Instant) {
        if let Some(entry) = self.entry_mut(url, now) {
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
            let ttl = if entry.consecutive_failures >= 2 {
                CDN_REPEAT_FAIL_DEMOTE_TTL
            } else {
                CDN_FAIL_DEMOTE_TTL
            };
            entry.demoted_until = Some(now + ttl);
        }
    }

    fn record_slow(&mut self, url: &str, now: Instant) {
        if let Some(entry) = self.entry_mut(url, now) {
            entry.slow_until = Some(now + CDN_SLOW_DEMOTE_TTL);
        }
    }

    fn clear(&mut self) {
        self.hosts.clear();
    }
}

pub struct NativeMediaGateway {
    origin: String,
    listener: Mutex<Option<TcpListener>>,
    registry: RwLock<MediaRegistry>,
    live_hls: RwLock<LiveHlsRegistry>,
    remote_client: ResettableClient,
    network_generation: watch::Sender<u64>,
    image_resolver: RwLock<CompositeImageResolver>,
    cdn_health: RwLock<CdnHostHealth>,
    upstream_chunk_bytes: u64,
    media_hedge_delay: Duration,
    live_hls_hedge_delay: Duration,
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
        let (network_generation, _) = watch::channel(0u64);
        Ok(Self {
            origin,
            listener: Mutex::new(Some(listener)),
            registry: RwLock::new(MediaRegistry::new(max_entries)),
            live_hls: RwLock::new(LiveHlsRegistry::default()),
            remote_client: ResettableClient::new(|| {
                webpki_client_builder()
                    .user_agent(CHROME_DESKTOP_USER_AGENT)
                    .referer(true)
                    .connect_timeout(Duration::from_secs(8))
                    .read_timeout(Duration::from_secs(15))
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        if attempt.previous().len() < 10 && permits_secure_media_url(attempt.url())
                        {
                            attempt.follow()
                        } else {
                            attempt.stop()
                        }
                    }))
                    .build()
            })
            .expect("valid media proxy client"),
            network_generation,
            image_resolver: RwLock::new(CompositeImageResolver::new()),
            cdn_health: RwLock::new(CdnHostHealth::default()),
            upstream_chunk_bytes: UPSTREAM_BOUNDED_CHUNK_BYTES,
            media_hedge_delay: DEFAULT_MEDIA_HEDGE_DELAY,
            live_hls_hedge_delay: DEFAULT_LIVE_HLS_HEDGE_DELAY,
        })
    }

    /// Rebuilds the upstream HTTP client pool and cancels active remote proxy
    /// streams bound to the previous network so players and image loaders can
    /// reconnect immediately on the new network.
    pub fn reset_network_connections(&self) {
        let _ = self.remote_client.reset();
        self.cdn_health
            .write()
            .expect("cdn health lock poisoned")
            .clear();
        self.network_generation
            .send_modify(|generation| *generation = generation.wrapping_add(1));
    }

    /// Registers an additional pluggable CDN image variant resolver.
    pub fn push_image_resolver(&self, resolver: Box<dyn ImageVariantResolver>) {
        self.image_resolver
            .write()
            .expect("image resolver lock poisoned")
            .push_resolver(resolver);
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
        let base = resource_url.split('?').next()?;
        let prefix = format!("{}/media/", self.origin);
        let token = base.strip_prefix(&prefix)?;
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
        referer: Option<&HeaderValue>,
        range: Option<&HeaderValue>,
    ) -> reqwest::RequestBuilder {
        let mut request = self
            .remote_client
            .get(url)
            .header("Origin", "https://www.bilibili.com");
        if let Some(custom_referer) = referer {
            request = request.header(reqwest::header::REFERER, custom_referer.clone());
        } else {
            request = request.header("Referer", "https://www.bilibili.com/");
        }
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
        self.register_remote_with_options(urls, content_type, cookie_header, None)
    }

    pub fn register_remote_with_options(
        &self,
        urls: &[String],
        content_type: &str,
        cookie_header: Option<&str>,
        referer: Option<&str>,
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
        let normalized_referer = referer
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let referer_header = normalized_referer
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
            normalized_referer.map(str::to_owned),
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
                referer: referer_header,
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
                referer: None,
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

    pub fn register_live_hls(&self, urls: &[String]) -> Result<String, MediaGatewayError> {
        let mut valid_urls = Vec::with_capacity(urls.len());
        let mut seen = HashSet::new();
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
                valid_urls.push(trimmed.to_owned());
            }
        }
        if valid_urls.is_empty() {
            return Err(MediaGatewayError::InvalidMediaPath);
        }
        let token = Uuid::new_v4().simple().to_string();
        self.live_hls
            .write()
            .expect("live hls registry poisoned")
            .insert(
                token.clone(),
                LiveHlsSession {
                    playlist_urls: valid_urls,
                    active_index: Arc::new(AtomicUsize::new(0)),
                    segments: Arc::new(RwLock::new(LiveSegmentAllowlist::default())),
                    #[cfg(test)]
                    allow_insecure_for_test: false,
                },
            );
        Ok(format!("{}/live-hls/{token}/playlist.m3u8", self.origin))
    }

    pub fn unregister_live_hls(&self, playlist_url: &str) -> bool {
        let prefix = format!("{}/live-hls/", self.origin);
        let Some(rest) = playlist_url.strip_prefix(&prefix) else {
            return false;
        };
        let Some(token) = rest.strip_suffix("/playlist.m3u8") else {
            return false;
        };
        if token.len() != 32 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return false;
        }
        self.live_hls
            .write()
            .expect("live hls registry poisoned")
            .remove(token)
    }

    fn live_request(
        &self,
        url: &str,
        range: Option<&HeaderValue>,
    ) -> reqwest::RequestBuilder {
        let mut request = self
            .remote_client
            .get(url)
            .header("Referer", "https://live.bilibili.com/")
            .header("Origin", "https://live.bilibili.com");
        if let Some(range) = range {
            request = request.header(RANGE, range.clone());
        }
        request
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
            .route(
                "/live-hls/{token}/playlist.m3u8",
                get(serve_live_hls_playlist).options(cors_preflight),
            )
            .route(
                "/live-hls/{token}/seg/{seg_id}",
                get(serve_live_hls_segment).options(cors_preflight),
            )
            .with_state(self);
        axum::serve(listener, router).await?;
        Ok(())
    }
}

fn should_failover_status(status: reqwest::StatusCode) -> bool {
    status.is_redirection()
        || matches!(status.as_u16(), 403 | 404 | 410 | 412)
        || status.is_server_error()
}

fn should_failover_variant_status(status: reqwest::StatusCode) -> bool {
    status.as_u16() == 400 || should_failover_status(status)
}

/// Overseas Bilibili CDNs (e.g. Akamai `mirrorakam` returning 403 and
/// TencentEdgeOne `mirrorcosov` returning 567) reject requests that omit
/// `Range` or send open-ended/oversized ranges.
pub fn should_retry_bounded_range(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 403 | 412 | 567)
}

/// Returns true for CDN hosts known to require bounded `Range: bytes=start-end`
/// chunks (such as Akamai overseas Bilibili mirrors), avoiding a wasted 403 RTT.
pub fn host_prefers_bounded_range(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(|host| host.to_ascii_lowercase()))
        .is_some_and(|host| host.contains("akamaized.net") || host.contains("mirrorakam"))
}

fn is_seekable_media_content_type(content_type: &HeaderValue) -> bool {
    let Ok(ct) = content_type.to_str() else {
        return false;
    };
    let mime = ct.split(';').next().unwrap_or_default().trim();
    if mime.eq_ignore_ascii_case("video/x-flv") || mime.eq_ignore_ascii_case("video/mp2t") {
        return false;
    }
    mime.len() >= 6
        && (mime[..6].eq_ignore_ascii_case("video/")
            || mime[..6].eq_ignore_ascii_case("audio/"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ClientRange {
    start: u64,
    end: Option<u64>,
}

fn parse_client_byte_range(value: &HeaderValue) -> Option<ClientRange> {
    let text = value.to_str().ok()?.trim();
    let spec = text.strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start_str, end_str) = spec.split_once('-')?;
    if start_str.is_empty() {
        return None;
    }
    let start = start_str.parse::<u64>().ok()?;
    let end = if end_str.is_empty() {
        None
    } else {
        let parsed = end_str.parse::<u64>().ok()?;
        if parsed < start {
            return None;
        }
        Some(parsed)
    };
    Some(ClientRange { start, end })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentRangeInfo {
    pub start: u64,
    pub end: u64,
    pub total: Option<u64>,
}

pub fn parse_content_range_header(value: &str) -> Option<ContentRangeInfo> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (span, total_str) = rest.split_once('/')?;
    let (start_str, end_str) = span.split_once('-')?;
    let start = start_str.parse::<u64>().ok()?;
    let end = end_str.parse::<u64>().ok()?;
    if end < start {
        return None;
    }
    let total = if total_str == "*" {
        None
    } else {
        Some(total_str.parse::<u64>().ok()?)
    };
    Some(ContentRangeInfo { start, end, total })
}

fn parse_content_range_value(value: &HeaderValue) -> Option<ContentRangeInfo> {
    value.to_str().ok().and_then(parse_content_range_header)
}

fn content_range_empty_total(value: Option<&HeaderValue>) -> bool {
    value
        .and_then(|v| v.to_str().ok())
        .is_some_and(|text| text.trim() == "bytes */0")
}

fn range_exceeds_chunk(range: ClientRange, chunk_bytes: u64) -> bool {
    match range.end {
        None => true,
        Some(end) => end.saturating_sub(range.start).saturating_add(1) > chunk_bytes,
    }
}

fn bounded_range_header(start: u64, end_limit: Option<u64>, chunk_bytes: u64) -> HeaderValue {
    let step = chunk_bytes.max(1).saturating_sub(1);
    let mut end = start.saturating_add(step);
    if let Some(limit) = end_limit {
        end = end.min(limit);
    }
    HeaderValue::from_str(&format!("bytes={start}-{end}")).expect("valid bounded byte range")
}

fn full_range_header(range: ClientRange) -> HeaderValue {
    match range.end {
        Some(end) => {
            HeaderValue::from_str(&format!("bytes={}-{end}", range.start)).expect("valid range")
        }
        None => HeaderValue::from_str(&format!("bytes={}-", range.start)).expect("valid range"),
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

fn find_hls_uri_attr(line: &str) -> Option<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut search_from = 0;
    while let Some(rel) = line[search_from..].find("URI=") {
        let pos = search_from + rel;
        let boundary_ok = pos == 0
            || matches!(bytes[pos - 1], b':' | b',' | b' ' | b'\t');
        if boundary_ok {
            let val_start = pos + 4;
            let rest = &line[val_start..];
            if let Some(after_quote) = rest.strip_prefix('"') {
                let end_rel = after_quote.find('"')?;
                return Some((val_start + 1, val_start + 1 + end_rel));
            }
            if let Some(after_quote) = rest.strip_prefix('\'') {
                let end_rel = after_quote.find('\'')?;
                return Some((val_start + 1, val_start + 1 + end_rel));
            }
            let end_rel = rest.find(',').unwrap_or(rest.len());
            return Some((val_start, val_start + end_rel));
        }
        search_from = pos + 4;
    }
    None
}

fn rewrite_hls_attr_uri(
    line: &str,
    token: &str,
    base_url: &reqwest::Url,
    allowlist: &mut LiveSegmentAllowlist,
    allow_insecure: bool,
) -> Option<String> {
    let (uri_start, uri_end) = find_hls_uri_attr(line)?;
    let raw_uri = line[uri_start..uri_end].trim();
    if raw_uri.is_empty() {
        return None;
    }
    let resolved = base_url.join(raw_uri).ok()?;
    let permitted = permits_secure_media_url(&resolved)
        || (allow_insecure && matches!(resolved.scheme(), "http" | "https"));
    if !permitted {
        return None;
    }
    let seg_id = allowlist.register_or_refresh(resolved.to_string());
    let rewritten = format!(
        "{}/live-hls/{token}/seg/{seg_id}{}",
        &line[..uri_start],
        &line[uri_end..]
    );
    Some(rewritten)
}

fn rewrite_live_hls_playlist(
    body: &str,
    token: &str,
    base_url: &reqwest::Url,
    allowlist: &mut LiveSegmentAllowlist,
    allow_insecure: bool,
) -> String {
    let mut output = String::with_capacity(body.len() + 256);
    for raw_line in body.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            output.push('\n');
            continue;
        }
        if trimmed.starts_with("#EXT-X-MAP:") || trimmed.starts_with("#EXT-X-KEY:") {
            if find_hls_uri_attr(trimmed).is_some() {
                if let Some(rewritten) =
                    rewrite_hls_attr_uri(trimmed, token, base_url, allowlist, allow_insecure)
                {
                    output.push_str(&rewritten);
                    output.push('\n');
                }
            } else {
                output.push_str(trimmed);
                output.push('\n');
            }
            continue;
        }
        if trimmed.starts_with('#') {
            output.push_str(trimmed);
            output.push('\n');
            continue;
        }
        if let Ok(resolved) = base_url.join(trimmed) {
            let permitted = permits_secure_media_url(&resolved)
                || (allow_insecure && matches!(resolved.scheme(), "http" | "https"));
            if permitted {
                let seg_id = allowlist.register_or_refresh(resolved.to_string());
                output.push_str(&format!("/live-hls/{token}/seg/{seg_id}\n"));
            }
        }
    }
    output
}

enum UpstreamSend {
    Response(reqwest::Response),
    NetworkChanged,
    Failed,
}

async fn send_cancellable(
    request: reqwest::RequestBuilder,
    net_rx: &mut watch::Receiver<u64>,
) -> UpstreamSend {
    tokio::select! {
        biased;
        changed = net_rx.changed() => {
            if changed.is_ok() {
                UpstreamSend::NetworkChanged
            } else {
                UpstreamSend::Failed
            }
        }
        result = request.send() => match result {
            Ok(upstream) => UpstreamSend::Response(upstream),
            Err(_) => UpstreamSend::Failed,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn chunked_remote_body_stream(
    gateway: Arc<NativeMediaGateway>,
    urls: Vec<String>,
    active_index: Arc<AtomicUsize>,
    winning_idx: usize,
    cookie_header: Option<HeaderValue>,
    referer: Option<HeaderValue>,
    mut first_upstream: reqwest::Response,
    start: u64,
    first_end: u64,
    target_end: u64,
    chunk_bytes: u64,
    mut net_rx: watch::Receiver<u64>,
) -> Body {
    Body::from_stream(async_stream::stream! {
        let mut cursor = start;
        let expected_first_next = first_end.saturating_add(1);
        loop {
            tokio::select! {
                biased;
                changed = net_rx.changed() => {
                    if changed.is_ok() {
                        yield Err(std::io::Error::new(
                            std::io::ErrorKind::ConnectionReset,
                            "network changed",
                        ));
                        return;
                    }
                }
                chunk = first_upstream.chunk() => match chunk {
                    Ok(Some(bytes)) => {
                        let remaining = target_end.saturating_sub(cursor).saturating_add(1);
                        if remaining == 0 {
                            break;
                        }
                        if (bytes.len() as u64) > remaining {
                            let truncated = bytes.slice(..remaining as usize);
                            cursor = cursor.saturating_add(truncated.len() as u64);
                            yield Ok(truncated);
                            break;
                        }
                        cursor = cursor.saturating_add(bytes.len() as u64);
                        yield Ok(bytes);
                    }
                    Ok(None) => break,
                    Err(error) => {
                        yield Err(std::io::Error::other(error));
                        return;
                    }
                }
            }
        }
        if cursor < expected_first_next {
            yield Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "truncated initial upstream chunk",
            ));
            return;
        }

        let mut current_idx = winning_idx;
        let step = chunk_bytes.max(1).saturating_sub(1);
        while cursor <= target_end {
            let req_end = cursor.saturating_add(step).min(target_end);
            let range_val = HeaderValue::from_str(&format!("bytes={cursor}-{req_end}"))
                .expect("valid continuation byte range");
            let mut next_chunk: Option<(reqwest::Response, u64)> = None;
            for offset in 0..urls.len() {
                let idx = (current_idx + offset) % urls.len();
                let candidate_url = &urls[idx];
                let request = gateway.remote_request(
                    candidate_url,
                    cookie_header.as_ref(),
                    referer.as_ref(),
                    Some(&range_val),
                );
                match send_cancellable(request, &mut net_rx).await {
                    UpstreamSend::Response(resp) => {
                        if resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                            continue;
                        }
                        let Some(cr) = resp
                            .headers()
                            .get(CONTENT_RANGE)
                            .and_then(parse_content_range_value)
                        else {
                            continue;
                        };
                        if cr.start != cursor || cr.end < cursor {
                            continue;
                        }
                        current_idx = idx;
                        active_index.store(idx, Ordering::Relaxed);
                        next_chunk = Some((resp, cr.end.min(target_end)));
                        break;
                    }
                    UpstreamSend::NetworkChanged => {
                        yield Err(std::io::Error::new(
                            std::io::ErrorKind::ConnectionReset,
                            "network changed",
                        ));
                        return;
                    }
                    UpstreamSend::Failed => continue,
                }
            }
            let Some((mut upstream, chunk_end)) = next_chunk else {
                yield Err(std::io::Error::other("upstream bounded chunk fetch failed"));
                return;
            };
            let expected_next = chunk_end.saturating_add(1);
            loop {
                tokio::select! {
                    biased;
                    changed = net_rx.changed() => {
                        if changed.is_ok() {
                            yield Err(std::io::Error::new(
                                std::io::ErrorKind::ConnectionReset,
                                "network changed",
                            ));
                            return;
                        }
                    }
                    chunk = upstream.chunk() => match chunk {
                        Ok(Some(bytes)) => {
                            let remaining = expected_next.saturating_sub(cursor);
                            if remaining == 0 {
                                break;
                            }
                            if (bytes.len() as u64) > remaining {
                                let truncated = bytes.slice(..remaining as usize);
                                cursor = cursor.saturating_add(truncated.len() as u64);
                                yield Ok(truncated);
                                break;
                            }
                            cursor = cursor.saturating_add(bytes.len() as u64);
                            yield Ok(bytes);
                        }
                        Ok(None) => break,
                        Err(error) => {
                            yield Err(std::io::Error::other(error));
                            return;
                        }
                    }
                }
            }
            if cursor < expected_next {
                yield Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "truncated continuation upstream chunk",
                ));
                return;
            }
        }
    })
}

fn remote_body_stream(mut upstream: reqwest::Response, mut net_rx: watch::Receiver<u64>) -> Body {
    Body::from_stream(async_stream::stream! {
        loop {
            tokio::select! {
                biased;
                changed = net_rx.changed() => {
                    if changed.is_ok() {
                        yield Err(std::io::Error::new(
                            std::io::ErrorKind::ConnectionReset,
                            "network changed",
                        ));
                        break;
                    }
                }
                chunk = upstream.chunk() => match chunk {
                    Ok(Some(bytes)) => yield Ok(bytes),
                    Ok(None) => break,
                    Err(error) => {
                        yield Err(std::io::Error::other(error));
                        break;
                    }
                }
            }
        }
    })
}

async fn read_bounded_bytes(
    mut upstream: reqwest::Response,
    max_bytes: usize,
    net_rx: &mut watch::Receiver<u64>,
) -> Option<Vec<u8>> {
    if upstream
        .content_length()
        .is_some_and(|len| len as usize > max_bytes)
    {
        return None;
    }
    let mut buf = Vec::new();
    loop {
        let next = tokio::select! {
            biased;
            changed = net_rx.changed() => {
                if changed.is_ok() {
                    return None;
                }
                continue;
            }
            chunk = upstream.chunk() => chunk.ok()?,
        };
        let Some(chunk) = next else {
            break;
        };
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return None;
        }
        buf.extend_from_slice(&chunk);
    }
    Some(buf)
}

fn build_hls_playlist_response(rewritten: String) -> Response<Body> {
    let content_type = HeaderValue::from_static("application/vnd.apple.mpegurl");
    let bytes = rewritten.into_bytes();
    Response::builder()
        .status(StatusCode::OK)
        .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
        .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
        .header(reqwest::header::CACHE_CONTROL, "no-store")
        .header(CONTENT_TYPE, content_type)
        .header(CONTENT_LENGTH, bytes.len().to_string())
        .body(Body::from(bytes))
        .expect("valid hls playlist response")
}

enum LivePlaylistAttempt {
    Ok {
        attempt_id: usize,
        source_idx: usize,
        url: String,
        base_url: reqwest::Url,
        playlist_text: String,
    },
    HttpStatus {
        attempt_id: usize,
        url: String,
        status: StatusCode,
    },
    Failed {
        attempt_id: usize,
        url: String,
    },
}

enum LivePlaylistSelect {
    Ok {
        winning_idx: usize,
        base_url: reqwest::Url,
        playlist_text: String,
    },
    Status(StatusCode),
    NetworkChanged,
    Exhausted,
}

async fn select_live_hls_playlist(
    gateway: &Arc<NativeMediaGateway>,
    playlist_urls: &[String],
    start_idx: usize,
    net_rx: &mut watch::Receiver<u64>,
) -> LivePlaylistSelect {
    let now = Instant::now();
    let mut ordered: Vec<(usize, String)> = (0..playlist_urls.len())
        .map(|offset| {
            let idx = (start_idx + offset) % playlist_urls.len();
            (idx, playlist_urls[idx].clone())
        })
        .collect();
    if ordered.len() > 1 {
        let health = gateway.cdn_health.read().expect("cdn health lock poisoned");
        ordered.sort_by_key(|(_, url)| health.host_rank(url, now));
    }

    let hedge_delay = gateway.live_hls_hedge_delay;
    let mut in_flight: JoinSet<LivePlaylistAttempt> = JoinSet::new();
    let mut pending: HashMap<usize, (String, Instant)> = HashMap::new();
    let mut next_attempt_id = 0usize;
    let mut next_idx = 0usize;
    let mut last_launch = Instant::now();
    let mut fallback_status: Option<StatusCode> = None;

    let spawn_one = |in_flight: &mut JoinSet<LivePlaylistAttempt>,
                     pending: &mut HashMap<usize, (String, Instant)>,
                     next_attempt_id: &mut usize,
                     last_launch: &mut Instant,
                     source_idx: usize,
                     url: String| {
        let attempt_id = *next_attempt_id;
        *next_attempt_id = next_attempt_id.wrapping_add(1);
        let launched = Instant::now();
        *last_launch = launched;
        pending.insert(attempt_id, (url.clone(), launched));
        let gw = Arc::clone(gateway);
        let mut task_net_rx = gw.network_generation.subscribe();
        in_flight.spawn(async move {
            let upstream = match send_cancellable(gw.live_request(&url, None), &mut task_net_rx).await {
                UpstreamSend::Response(resp) => resp,
                UpstreamSend::NetworkChanged | UpstreamSend::Failed => {
                    return LivePlaylistAttempt::Failed { attempt_id, url };
                }
            };
            let status = upstream.status();
            if !status.is_success() {
                return LivePlaylistAttempt::HttpStatus {
                    attempt_id,
                    url,
                    status,
                };
            }
            let base_url = upstream.url().clone();
            let Some(raw_bytes) =
                read_bounded_bytes(upstream, LIVE_HLS_MAX_PLAYLIST_BYTES, &mut task_net_rx).await
            else {
                return LivePlaylistAttempt::Failed { attempt_id, url };
            };
            let Ok(playlist_text) = String::from_utf8(raw_bytes) else {
                return LivePlaylistAttempt::Failed { attempt_id, url };
            };
            LivePlaylistAttempt::Ok {
                attempt_id,
                source_idx,
                url,
                base_url,
                playlist_text,
            }
        });
    };

    if let Some((source_idx, url)) = ordered.first().cloned() {
        next_idx = 1;
        spawn_one(
            &mut in_flight,
            &mut pending,
            &mut next_attempt_id,
            &mut last_launch,
            source_idx,
            url,
        );
    }

    while next_idx < ordered.len() || !in_flight.is_empty() {
        let can_hedge = next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT;
        let deadline = tokio::time::Instant::from_std(last_launch + hedge_delay);
        tokio::select! {
            biased;
            changed = net_rx.changed() => {
                in_flight.abort_all();
                if changed.is_ok() {
                    return LivePlaylistSelect::NetworkChanged;
                }
                return LivePlaylistSelect::Exhausted;
            }
            Some(joined) = in_flight.join_next() => {
                match joined {
                    Ok(LivePlaylistAttempt::Ok {
                        attempt_id,
                        source_idx,
                        url,
                        base_url,
                        playlist_text,
                    }) => {
                        pending.remove(&attempt_id);
                        let now = Instant::now();
                        {
                            let mut health =
                                gateway.cdn_health.write().expect("cdn health lock poisoned");
                            health.record_success(&url, false, now);
                            for (loser_url, launched_at) in pending.values() {
                                if loser_url != &url
                                    && now.saturating_duration_since(*launched_at) >= hedge_delay
                                {
                                    health.record_slow(loser_url, now);
                                }
                            }
                        }
                        in_flight.abort_all();
                        return LivePlaylistSelect::Ok {
                            winning_idx: source_idx,
                            base_url,
                            playlist_text,
                        };
                    }
                    Ok(LivePlaylistAttempt::HttpStatus {
                        attempt_id,
                        url,
                        status,
                    }) => {
                        pending.remove(&attempt_id);
                        let has_more = next_idx < ordered.len() || !in_flight.is_empty();
                        if should_failover_status(status) && has_more {
                            gateway
                                .cdn_health
                                .write()
                                .expect("cdn health lock poisoned")
                                .record_failure(&url, Instant::now());
                            fallback_status = Some(status);
                            if next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT {
                                let (source_idx, next_url) = ordered[next_idx].clone();
                                next_idx += 1;
                                spawn_one(
                                    &mut in_flight,
                                    &mut pending,
                                    &mut next_attempt_id,
                                    &mut last_launch,
                                    source_idx,
                                    next_url,
                                );
                            }
                        } else if !should_failover_status(status) {
                            in_flight.abort_all();
                            return LivePlaylistSelect::Status(status);
                        } else {
                            gateway
                                .cdn_health
                                .write()
                                .expect("cdn health lock poisoned")
                                .record_failure(&url, Instant::now());
                            fallback_status = Some(status);
                        }
                    }
                    Ok(LivePlaylistAttempt::Failed { attempt_id, url }) => {
                        pending.remove(&attempt_id);
                        gateway
                            .cdn_health
                            .write()
                            .expect("cdn health lock poisoned")
                            .record_failure(&url, Instant::now());
                        if next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT {
                            let (source_idx, next_url) = ordered[next_idx].clone();
                            next_idx += 1;
                            spawn_one(
                                &mut in_flight,
                                &mut pending,
                                &mut next_attempt_id,
                                &mut last_launch,
                                source_idx,
                                next_url,
                            );
                        }
                    }
                    Err(_) => {}
                }
            }
            _ = tokio::time::sleep_until(deadline), if can_hedge => {
                let (source_idx, next_url) = ordered[next_idx].clone();
                next_idx += 1;
                spawn_one(
                    &mut in_flight,
                    &mut pending,
                    &mut next_attempt_id,
                    &mut last_launch,
                    source_idx,
                    next_url,
                );
            }
        }
    }

    match fallback_status {
        Some(status) => LivePlaylistSelect::Status(status),
        None => LivePlaylistSelect::Exhausted,
    }
}

async fn serve_live_hls_playlist(
    State(gateway): State<Arc<NativeMediaGateway>>,
    Path(token): Path<String>,
) -> Response<Body> {
    let session = gateway
        .live_hls
        .read()
        .expect("live hls registry poisoned")
        .sessions
        .get(&token)
        .cloned();
    let Some(session) = session else {
        return response(StatusCode::NOT_FOUND, Body::empty(), &[], None);
    };
    if session.playlist_urls.is_empty() {
        return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
    }
    let start_idx = session.active_index.load(Ordering::Relaxed) % session.playlist_urls.len();
    let mut net_rx = gateway.network_generation.subscribe();
    let mut retried_after_network_change = false;
    let (winning_idx, base_url, playlist_text) = loop {
        match select_live_hls_playlist(&gateway, &session.playlist_urls, start_idx, &mut net_rx)
            .await
        {
            LivePlaylistSelect::Ok {
                winning_idx,
                base_url,
                playlist_text,
            } => break (winning_idx, base_url, playlist_text),
            LivePlaylistSelect::NetworkChanged if !retried_after_network_change => {
                retried_after_network_change = true;
                continue;
            }
            LivePlaylistSelect::Status(status) => {
                return response(status, Body::empty(), &[], None);
            }
            LivePlaylistSelect::NetworkChanged | LivePlaylistSelect::Exhausted => {
                return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
            }
        }
    };
    session.active_index.store(winning_idx, Ordering::Relaxed);
    #[cfg(test)]
    let allow_insecure = session.allow_insecure_for_test;
    #[cfg(not(test))]
    let allow_insecure = false;
    let rewritten = {
        let mut allowlist = session.segments.write().expect("segment allowlist poisoned");
        rewrite_live_hls_playlist(&playlist_text, &token, &base_url, &mut allowlist, allow_insecure)
    };
    build_hls_playlist_response(rewritten)
}

async fn serve_live_hls_segment(
    State(gateway): State<Arc<NativeMediaGateway>>,
    Path((token, seg_id)): Path<(String, String)>,
    request_headers: HeaderMap,
) -> Response<Body> {
    let session = gateway
        .live_hls
        .read()
        .expect("live hls registry poisoned")
        .sessions
        .get(&token)
        .cloned();
    let Some(session) = session else {
        return response(StatusCode::NOT_FOUND, Body::empty(), &[], None);
    };
    let upstream_url = session
        .segments
        .read()
        .expect("segment allowlist poisoned")
        .lookup(&seg_id);
    let Some(upstream_url) = upstream_url else {
        return response(StatusCode::NOT_FOUND, Body::empty(), &[], None);
    };
    let mut net_rx = gateway.network_generation.subscribe();
    let upstream = match send_cancellable(
        gateway.live_request(&upstream_url, request_headers.get(RANGE)),
        &mut net_rx,
    )
    .await
    {
        UpstreamSend::Response(resp) => resp,
        UpstreamSend::NetworkChanged => match send_cancellable(
            gateway.live_request(&upstream_url, request_headers.get(RANGE)),
            &mut net_rx,
        )
        .await
        {
            UpstreamSend::Response(resp) => resp,
            UpstreamSend::NetworkChanged | UpstreamSend::Failed => {
                return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
            }
        },
        UpstreamSend::Failed => {
            return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
        }
    };
    let status = upstream.status();
    let headers = upstream.headers().clone();
    let path_is_m3u8 = reqwest::Url::parse(&upstream_url)
        .ok()
        .is_some_and(|u| u.path().to_ascii_lowercase().ends_with(".m3u8"))
        || upstream
            .url()
            .path()
            .to_ascii_lowercase()
            .ends_with(".m3u8");
    let ct_is_m3u8 = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| {
            let lower = ct.to_ascii_lowercase();
            lower.contains("mpegurl") || lower.contains("m3u")
        });
    if status.is_success() && (path_is_m3u8 || ct_is_m3u8) {
        let base_url = upstream.url().clone();
        let Some(raw_bytes) =
            read_bounded_bytes(upstream, LIVE_HLS_MAX_PLAYLIST_BYTES, &mut net_rx).await
        else {
            return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
        };
        if let Ok(playlist_text) = String::from_utf8(raw_bytes.clone()) {
            let trimmed = playlist_text.trim_start_matches('\u{feff}').trim_start();
            if trimmed.starts_with("#EXTM3U") {
                #[cfg(test)]
                let allow_insecure = session.allow_insecure_for_test;
                #[cfg(not(test))]
                let allow_insecure = false;
                let rewritten = {
                    let mut allowlist =
                        session.segments.write().expect("segment allowlist poisoned");
                    rewrite_live_hls_playlist(
                        &playlist_text,
                        &token,
                        &base_url,
                        &mut allowlist,
                        allow_insecure,
                    )
                };
                return build_hls_playlist_response(rewritten);
            }
        }
        let content_type = headers
            .get(CONTENT_TYPE)
            .cloned()
            .unwrap_or_else(|| HeaderValue::from_static("application/octet-stream"));
        return Response::builder()
            .status(status)
            .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
            .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
            .header(CONTENT_TYPE, content_type)
            .header(CONTENT_LENGTH, raw_bytes.len().to_string())
            .body(Body::from(raw_bytes))
            .expect("valid hls non-m3u8 buffered response");
    }
    let content_type = headers
        .get(CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("video/mp4"));
    let mut builder = Response::builder()
        .status(status)
        .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(
            ACCESS_CONTROL_EXPOSE_HEADERS,
            "Content-Range, Content-Length, Accept-Ranges",
        )
        .header(ACCESS_CONTROL_ALLOW_HEADERS, "Range")
        .header(ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
        .header(CONTENT_TYPE, content_type);
    if let Some(value) = headers.get(CONTENT_LENGTH) {
        builder = builder.header(CONTENT_LENGTH, value);
    }
    if let Some(value) = headers.get(CONTENT_RANGE) {
        builder = builder.header(CONTENT_RANGE, value);
    }
    builder
        .body(remote_body_stream(upstream, net_rx))
        .expect("valid hls segment response")
}

async fn cors_preflight() -> Response<Body> {
    response(StatusCode::NO_CONTENT, Body::empty(), &[], None)
}

#[derive(Default, Deserialize)]
struct MediaQuery {
    tier: Option<String>,
    fmt: Option<String>,
    anim: Option<u8>,
    #[serde(default)]
    variant_only: bool,
}

enum SeekableAttemptOutcome {
    Response {
        attempt_id: usize,
        source_idx: usize,
        url: String,
        resp: reqwest::Response,
        used_bounded: bool,
        is_bounded_retry: bool,
    },
    Failed {
        attempt_id: usize,
        url: String,
    },
}

enum SeekableSelect {
    Chosen(usize, reqwest::Response, bool),
    NetworkChanged,
    Exhausted,
}

#[allow(clippy::too_many_arguments)]
async fn select_seekable_upstream(
    gateway: &Arc<NativeMediaGateway>,
    candidates: &[(usize, String)],
    cookie_header: Option<&HeaderValue>,
    referer: Option<&HeaderValue>,
    req_range: ClientRange,
    chunk_bytes: u64,
    net_rx: &mut watch::Receiver<u64>,
) -> SeekableSelect {
    let now = Instant::now();
    let mut ordered = candidates.to_vec();
    if ordered.len() > 1 {
        let health = gateway.cdn_health.read().expect("cdn health lock poisoned");
        ordered.sort_by_key(|(_, url)| health.host_rank(url, now));
    }

    let can_bound = range_exceeds_chunk(req_range, chunk_bytes);
    let hedge_delay = gateway.media_hedge_delay;
    let mut in_flight: JoinSet<SeekableAttemptOutcome> = JoinSet::new();
    let mut pending: HashMap<usize, (String, Instant, bool)> = HashMap::new();
    let mut next_attempt_id = 0usize;
    let mut next_idx = 0usize;
    let mut last_launch = Instant::now();
    let mut fallback: Option<(usize, reqwest::Response, bool)> = None;

    let spawn_one = |in_flight: &mut JoinSet<SeekableAttemptOutcome>,
                     pending: &mut HashMap<usize, (String, Instant, bool)>,
                     next_attempt_id: &mut usize,
                     last_launch: &mut Instant,
                     source_idx: usize,
                     url: String,
                     force_bounded: bool,
                     is_bounded_retry: bool| {
        let attempt_id = *next_attempt_id;
        *next_attempt_id = next_attempt_id.wrapping_add(1);
        let launched = Instant::now();
        *last_launch = launched;
        let used_bounded = can_bound
            && (force_bounded
                || gateway
                    .cdn_health
                    .read()
                    .expect("cdn health lock poisoned")
                    .prefers_bounded(&url, launched));
        let range_hdr = if used_bounded {
            bounded_range_header(req_range.start, req_range.end, chunk_bytes)
        } else {
            full_range_header(req_range)
        };
        pending.insert(attempt_id, (url.clone(), launched, is_bounded_retry));
        let gw = Arc::clone(gateway);
        let cookie = cookie_header.cloned();
        let ref_hdr = referer.cloned();
        let mut task_net_rx = gw.network_generation.subscribe();
        in_flight.spawn(async move {
            let request = gw.remote_request(&url, cookie.as_ref(), ref_hdr.as_ref(), Some(&range_hdr));
            match send_cancellable(request, &mut task_net_rx).await {
                UpstreamSend::Response(resp) => SeekableAttemptOutcome::Response {
                    attempt_id,
                    source_idx,
                    url,
                    resp,
                    used_bounded,
                    is_bounded_retry,
                },
                UpstreamSend::NetworkChanged | UpstreamSend::Failed => {
                    SeekableAttemptOutcome::Failed { attempt_id, url }
                }
            }
        });
    };

    if let Some((source_idx, url)) = ordered.first().cloned() {
        next_idx = 1;
        spawn_one(
            &mut in_flight,
            &mut pending,
            &mut next_attempt_id,
            &mut last_launch,
            source_idx,
            url,
            false,
            false,
        );
    }

    while next_idx < ordered.len() || !in_flight.is_empty() {
        let can_hedge = next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT;
        let deadline = tokio::time::Instant::from_std(last_launch + hedge_delay);
        tokio::select! {
            biased;
            changed = net_rx.changed() => {
                in_flight.abort_all();
                if changed.is_ok() {
                    return SeekableSelect::NetworkChanged;
                }
                return SeekableSelect::Exhausted;
            }
            Some(joined) = in_flight.join_next() => {
                match joined {
                    Ok(SeekableAttemptOutcome::Response {
                        attempt_id,
                        source_idx,
                        url,
                        resp,
                        used_bounded,
                        is_bounded_retry,
                    }) => {
                        pending.remove(&attempt_id);
                        let status = resp.status();
                        if can_bound && !used_bounded && should_retry_bounded_range(status) {
                            spawn_one(
                                &mut in_flight,
                                &mut pending,
                                &mut next_attempt_id,
                                &mut last_launch,
                                source_idx,
                                url,
                                true,
                                true,
                            );
                            if next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT {
                                let (next_source_idx, next_url) = ordered[next_idx].clone();
                                next_idx += 1;
                                spawn_one(
                                    &mut in_flight,
                                    &mut pending,
                                    &mut next_attempt_id,
                                    &mut last_launch,
                                    next_source_idx,
                                    next_url,
                                    false,
                                    false,
                                );
                            }
                            continue;
                        }
                        let has_more = next_idx < ordered.len() || !in_flight.is_empty();
                        if should_failover_status(status) && has_more {
                            gateway
                                .cdn_health
                                .write()
                                .expect("cdn health lock poisoned")
                                .record_failure(&url, Instant::now());
                            fallback = Some((source_idx, resp, used_bounded));
                            if next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT {
                                let (next_source_idx, next_url) = ordered[next_idx].clone();
                                next_idx += 1;
                                spawn_one(
                                    &mut in_flight,
                                    &mut pending,
                                    &mut next_attempt_id,
                                    &mut last_launch,
                                    next_source_idx,
                                    next_url,
                                    false,
                                    false,
                                );
                            }
                            continue;
                        }
                        let now = Instant::now();
                        if status.is_success() {
                            let mut health =
                                gateway.cdn_health.write().expect("cdn health lock poisoned");
                            health.record_success(&url, is_bounded_retry, now);
                            for (loser_url, launched_at, loser_retry) in pending.values() {
                                if loser_url != &url
                                    && (*loser_retry
                                        || now.saturating_duration_since(*launched_at)
                                            >= hedge_delay)
                                {
                                    health.record_slow(loser_url, now);
                                }
                            }
                        } else if should_failover_status(status) {
                            gateway
                                .cdn_health
                                .write()
                                .expect("cdn health lock poisoned")
                                .record_failure(&url, now);
                        }
                        in_flight.abort_all();
                        return SeekableSelect::Chosen(source_idx, resp, used_bounded);
                    }
                    Ok(SeekableAttemptOutcome::Failed { attempt_id, url }) => {
                        pending.remove(&attempt_id);
                        gateway
                            .cdn_health
                            .write()
                            .expect("cdn health lock poisoned")
                            .record_failure(&url, Instant::now());
                        if next_idx < ordered.len() && in_flight.len() < MAX_HEDGED_INFLIGHT {
                            let (next_source_idx, next_url) = ordered[next_idx].clone();
                            next_idx += 1;
                            spawn_one(
                                &mut in_flight,
                                &mut pending,
                                &mut next_attempt_id,
                                &mut last_launch,
                                next_source_idx,
                                next_url,
                                false,
                                false,
                            );
                        }
                    }
                    Err(_) => {}
                }
            }
            _ = tokio::time::sleep_until(deadline), if can_hedge => {
                let (next_source_idx, next_url) = ordered[next_idx].clone();
                next_idx += 1;
                spawn_one(
                    &mut in_flight,
                    &mut pending,
                    &mut next_attempt_id,
                    &mut last_launch,
                    next_source_idx,
                    next_url,
                    false,
                    false,
                );
            }
        }
    }

    match fallback {
        Some((source_idx, resp, used_bounded)) => {
            SeekableSelect::Chosen(source_idx, resp, used_bounded)
        }
        None => SeekableSelect::Exhausted,
    }
}

async fn serve_media(
    State(gateway): State<Arc<NativeMediaGateway>>,
    Path(token): Path<String>,
    Query(query): Query<MediaQuery>,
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
        referer,
        headers,
    } = &entry.source
    {
        if urls.is_empty() {
            return response(StatusCode::BAD_GATEWAY, Body::empty(), &[], None);
        }
        let start_idx = active_index.load(Ordering::Relaxed) % urls.len();
        let variant_spec = request_headers
            .get(RANGE)
            .is_none()
            .then(|| {
                let tier = query.tier.as_deref().and_then(ImageTier::parse)?;
                (tier != ImageTier::Original).then(|| {
                    let fmt = query
                        .fmt
                        .as_deref()
                        .and_then(ImageFormatPref::parse)
                        .unwrap_or(ImageFormatPref::Webp);
                    let preserve_animation = query.anim.unwrap_or(0) != 0;
                    (tier, fmt, preserve_animation)
                })
            })
            .flatten();

        // Build ordered (source_idx, candidate_url, is_variant) attempt list.
        // Only fall back to the base URL if the client hasn't already tried it.
        let mut attempts: Vec<(usize, String, bool)> = Vec::with_capacity(urls.len() * 2);
        for offset in 0..urls.len() {
            let idx = (start_idx + offset) % urls.len();
            let base_url = &urls[idx];
            if let Some((tier, fmt, preserve_animation)) = variant_spec {
                let candidates = gateway
                    .image_resolver
                    .read()
                    .expect("image resolver lock poisoned")
                    .resolve_attempt(base_url, tier, fmt, preserve_animation, query.variant_only);
                for candidate in candidates {
                    let is_variant = candidate != *base_url;
                    attempts.push((idx, candidate, is_variant));
                }
            } else {
                attempts.push((idx, base_url.clone(), false));
            }
        }

        let raw_client_range = request_headers.get(RANGE);
        let seekable_media = headers.is_none()
            && variant_spec.is_none()
            && is_seekable_media_content_type(&entry.content_type);
        let effective_range = if seekable_media {
            match raw_client_range {
                None => Some(ClientRange {
                    start: 0,
                    end: None,
                }),
                Some(val) => parse_client_byte_range(val),
            }
        } else {
            None
        };
        let chunk_bytes = gateway.upstream_chunk_bytes.max(1);

        let mut net_rx = gateway.network_generation.subscribe();
        let mut chosen: Option<(usize, reqwest::Response, bool)> = None;
        let mut retried_after_network_change = false;
        if let Some(req_range) = effective_range {
            let seekable_candidates: Vec<(usize, String)> = attempts
                .iter()
                .map(|(source_idx, url, _)| (*source_idx, url.clone()))
                .collect();
            loop {
                match select_seekable_upstream(
                    &gateway,
                    &seekable_candidates,
                    cookie_header.as_ref(),
                    referer.as_ref(),
                    req_range,
                    chunk_bytes,
                    &mut net_rx,
                )
                .await
                {
                    SeekableSelect::Chosen(source_idx, resp, used_bounded) => {
                        chosen = Some((source_idx, resp, used_bounded));
                        break;
                    }
                    SeekableSelect::NetworkChanged if !retried_after_network_change => {
                        retried_after_network_change = true;
                        continue;
                    }
                    SeekableSelect::NetworkChanged | SeekableSelect::Exhausted => break,
                }
            }
        } else {
            'outer: loop {
                for (attempt_idx, (source_idx, candidate_url, is_variant)) in
                    attempts.iter().enumerate()
                {
                    let request = if let Some(headers) = headers {
                        let mut headers = headers.clone();
                        if let Some(range) = raw_client_range {
                            headers.insert(RANGE, range.clone());
                        }
                        gateway.remote_client.get(candidate_url).headers(headers)
                    } else {
                        gateway.remote_request(
                            candidate_url,
                            cookie_header.as_ref(),
                            referer.as_ref(),
                            raw_client_range,
                        )
                    };
                    let upstream = match send_cancellable(request, &mut net_rx).await {
                        UpstreamSend::Response(resp) => resp,
                        UpstreamSend::NetworkChanged if !retried_after_network_change => {
                            retried_after_network_change = true;
                            continue 'outer;
                        }
                        UpstreamSend::NetworkChanged | UpstreamSend::Failed => continue,
                    };
                    let status = upstream.status();
                    let has_more_candidates = attempt_idx + 1 < attempts.len();
                    let should_retry = if *is_variant {
                        should_failover_variant_status(status)
                    } else {
                        should_failover_status(status)
                    };
                    if should_retry && has_more_candidates {
                        continue;
                    }
                    chosen = Some((*source_idx, upstream, false));
                    break 'outer;
                }
                break;
            }
        }
        let Some((winning_idx, upstream, used_bounded)) = chosen else {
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

        // Handle 0-byte seekable file when gateway injected `Range: bytes=0-` for a non-Range client.
        if raw_client_range.is_none()
            && effective_range.is_some()
            && status == StatusCode::RANGE_NOT_SATISFIABLE
            && content_range_empty_total(headers.get(CONTENT_RANGE))
        {
            return response(StatusCode::OK, Body::empty(), &[], Some(effective_content_type));
        }

        let synthesized = if status == StatusCode::PARTIAL_CONTENT
            && let Some(req_range) = effective_range
            && let Some(cr) = headers.get(CONTENT_RANGE).and_then(parse_content_range_value)
            && cr.start == req_range.start
            && let Some(total) = cr.total
            && total > 0
            && req_range.start < total
        {
            let target_end = req_range.end.map_or(total - 1, |end| end.min(total - 1));
            let final_len = target_end.saturating_sub(req_range.start).saturating_add(1);
            let out_status = if raw_client_range.is_none() {
                StatusCode::OK
            } else {
                StatusCode::PARTIAL_CONTENT
            };
            let out_content_range = if raw_client_range.is_none() {
                None
            } else {
                Some(format!("bytes {}-{target_end}/{total}", req_range.start))
            };
            let needs_more_chunks = used_bounded && cr.end < target_end;
            Some((
                out_status,
                final_len,
                out_content_range,
                needs_more_chunks,
                cr.end.min(target_end),
                target_end,
                req_range.start,
            ))
        } else {
            None
        };

        let out_status = synthesized.as_ref().map_or(status, |s| s.0);
        let mut builder = Response::builder()
            .status(out_status)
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
        if let Some((_, final_len, out_content_range, needs_more_chunks, first_end, target_end, start)) =
            synthesized
        {
            builder = builder.header(CONTENT_LENGTH, final_len.to_string());
            if let Some(cr_header) = out_content_range {
                builder = builder.header(CONTENT_RANGE, cr_header);
            }
            let body = if needs_more_chunks {
                chunked_remote_body_stream(
                    Arc::clone(&gateway),
                    urls.clone(),
                    Arc::clone(active_index),
                    winning_idx,
                    cookie_header.clone(),
                    referer.clone(),
                    upstream,
                    start,
                    first_end,
                    target_end,
                    chunk_bytes,
                    net_rx,
                )
            } else {
                remote_body_stream(upstream, net_rx)
            };
            return builder.body(body).expect("valid proxy response");
        }
        if let Some(value) = headers.get(CONTENT_LENGTH) {
            builder = builder.header(CONTENT_LENGTH, value);
        }
        if let Some(value) = headers.get(CONTENT_RANGE) {
            builder = builder.header(CONTENT_RANGE, value);
        }
        return builder
            .body(remote_body_stream(upstream, net_rx))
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
                    referer: None,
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
                    referer: None,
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

    #[tokio::test]
    async fn live_hls_proxy_rewrites_playlist_blocks_ssrf_and_unregisters_cleanly() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        // Production register_live_hls MUST reject non-HTTPS / SSRF cleartext URLs
        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        assert!(
            gateway
                .register_live_hls(&["http://169.254.169.254/latest/meta-data".into()])
                .is_err()
        );

        // Local upstream mock serving HLS playlist + init.m4s + seg1.m4s
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = [0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                if path.ends_with("index.m3u8") {
                    let body = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MAP:URI=\"h0.m4s\"\n#EXTINF:2.0,\nseg1.m4s\n";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                } else if path.ends_with("h0.m4s") {
                    let _ = socket
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 4\r\nConnection: close\r\n\r\nINIT")
                        .await;
                } else if path.ends_with("seg1.m4s") {
                    let _ = socket
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 4\r\nConnection: close\r\n\r\nSEG1")
                        .await;
                } else {
                    let _ = socket
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .await;
                }
            }
        });

        let token = Uuid::new_v4().simple().to_string();
        gateway
            .live_hls
            .write()
            .unwrap()
            .insert(
                token.clone(),
                LiveHlsSession {
                    playlist_urls: vec![format!("http://{addr}/live/index.m3u8")],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    segments: Arc::new(RwLock::new(LiveSegmentAllowlist::default())),
                    allow_insecure_for_test: true,
                },
            );
        let playlist_url = format!("{}/live-hls/{token}/playlist.m3u8", gateway.origin());
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        let client = reqwest::Client::new();
        let pl_resp = client.get(&playlist_url).send().await.unwrap();
        assert_eq!(pl_resp.status(), reqwest::StatusCode::OK);
        let rewritten = pl_resp.text().await.unwrap();
        let map_line = rewritten
            .lines()
            .find(|l| l.starts_with("#EXT-X-MAP:URI=\""))
            .expect("rewritten EXT-X-MAP");
        let map_path = map_line
            .split("URI=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert!(map_path.starts_with(&format!("/live-hls/{token}/seg/")));
        let seg_path = rewritten
            .lines()
            .find(|l| l.starts_with(&format!("/live-hls/{token}/seg/")))
            .expect("rewritten segment URI");

        // Fetch allowlisted init & segment -> 200 OK + exact bytes
        let init_resp = client
            .get(format!("{}{map_path}", gateway.origin()))
            .send()
            .await
            .unwrap();
        assert_eq!(init_resp.status(), reqwest::StatusCode::OK);
        assert_eq!(init_resp.bytes().await.unwrap().as_ref(), b"INIT");

        let seg_resp = client
            .get(format!("{}{seg_path}", gateway.origin()))
            .send()
            .await
            .unwrap();
        assert_eq!(seg_resp.status(), reqwest::StatusCode::OK);
        assert_eq!(seg_resp.bytes().await.unwrap().as_ref(), b"SEG1");

        // Unknown/forged seg_id -> STRICT 404 (SSRF guard!)
        let forged = client
            .get(format!("{}/live-hls/{token}/seg/not-in-allowlist", gateway.origin()))
            .send()
            .await
            .unwrap();
        assert_eq!(forged.status(), reqwest::StatusCode::NOT_FOUND);

        // Production mode rewrite strictly drops non-HTTPS SSRF URIs!
        let mut prod_allowlist = LiveSegmentAllowlist::default();
        let base = reqwest::Url::parse("https://d1--cn-gotcha01.bilivideo.com/live/index.m3u8").unwrap();
        let prod_rewritten = rewrite_live_hls_playlist(
            "#EXTM3U\n#EXT-X-MAP:URI=\"http://169.254.169.254/meta\"\nhttp://127.0.0.1:8080/evil.ts\nhttps://d1--cn-gotcha01.bilivideo.com/live/ok.m4s\n",
            &token,
            &base,
            &mut prod_allowlist,
            false,
        );
        assert!(!prod_rewritten.contains("169.254.169.254"));
        assert!(!prod_rewritten.contains("127.0.0.1"));
        assert_eq!(prod_allowlist.by_id.len(), 1);

        // Unregister drops session immediately -> both playlist and segment return 404!
        assert!(gateway.unregister_live_hls(&playlist_url));
        assert_eq!(
            client.get(&playlist_url).send().await.unwrap().status(),
            reqwest::StatusCode::NOT_FOUND
        );
        assert_eq!(
            client
                .get(format!("{}{seg_path}", gateway.origin()))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn custom_pgc_referer_distinct_token_and_upstream_header() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        let pgc_ref = "https://www.bilibili.com/bangumi/play/ep216794";
        let default_token = gateway
            .register_remote_with_options(
                &["https://upos-sz-mirrorcos.bilivideo.com/pgc.m4s".into()],
                "video/mp4",
                None,
                None,
            )
            .unwrap();
        let pgc_token = gateway
            .register_remote_with_options(
                &["https://upos-sz-mirrorcos.bilivideo.com/pgc.m4s".into()],
                "video/mp4",
                None,
                Some(pgc_ref),
            )
            .unwrap();
        let pgc_token_again = gateway
            .register_remote_with_options(
                &["https://upos-sz-mirrorcos.bilivideo.com/pgc.m4s".into()],
                "video/mp4",
                None,
                Some(pgc_ref),
            )
            .unwrap();
        assert_ne!(default_token, pgc_token, "custom referer must not collide with default token");
        assert_eq!(pgc_token, pgc_token_again, "same url+referer should reuse token");

        let upstream_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let upstream_addr = upstream_listener.local_addr().unwrap();
        let seen_referer = Arc::new(std::sync::Mutex::new(String::new()));
        let seen_clone = seen_referer.clone();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = upstream_listener.accept().await {
                let mut buf = [0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                for line in req.lines() {
                    if let Some((k, v)) = line.split_once(':')
                        && k.trim().eq_ignore_ascii_case("referer")
                    {
                        *seen_clone.lock().unwrap() = v.trim().to_owned();
                    }
                }
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 4\r\nConnection: close\r\n\r\nPGC!",
                    )
                    .await;
            }
        });

        let media_url = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![format!("http://{upstream_addr}/ep216794.m4s")],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    referer: Some(HeaderValue::from_static(
                        "https://www.bilibili.com/bangumi/play/ep216794",
                    )),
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

        let resp = reqwest::Client::new().get(&media_url).send().await.unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        assert_eq!(resp.bytes().await.unwrap().as_ref(), b"PGC!");
        assert_eq!(seen_referer.lock().unwrap().as_str(), pgc_ref);
    }

    #[tokio::test]
    async fn live_hls_proxy_recursively_rewrites_nested_master_playlist_attr_quotes_and_caps_512kib() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        // 1. Verify URI attribute rewriting with double quotes, single quotes, unquoted, METHOD=NONE & SSRF block
        let mut unit_allowlist = LiveSegmentAllowlist::default();
        let base = reqwest::Url::parse("https://d1--cn-gotcha209.bilivideo.com/live-bvc/sub/index.m3u8").unwrap();
        let sample = concat!(
            "#EXTM3U\n",
            "#EXT-X-VERSION:7\n",
            "#EXT-X-MAP:URI='h1794810433.m4s'\n",
            "#EXT-X-KEY:METHOD=AES-128,URI=key.bin,IV=0x1\n",
            "#EXT-X-KEY:METHOD=NONE\n",
            "#EXT-X-MAP:URI=\"http://127.0.0.1/ssrf.m4s\"\n",
            "#EXTINF:1.0,\n",
            "529980219.m4s\n",
        );
        let rewritten_prod = rewrite_live_hls_playlist(sample, "tok1", &base, &mut unit_allowlist, false);
        assert!(rewritten_prod.contains("#EXT-X-MAP:URI='/live-hls/tok1/seg/"), "{rewritten_prod}");
        assert!(rewritten_prod.contains("#EXT-X-KEY:METHOD=AES-128,URI=/live-hls/tok1/seg/"), "{rewritten_prod}");
        assert!(rewritten_prod.contains("#EXT-X-KEY:METHOD=NONE"), "{rewritten_prod}");
        assert!(!rewritten_prod.contains("127.0.0.1"), "SSRF EXT-X-MAP must be stripped: {rewritten_prod}");

        // 2. Verify LiveSegmentAllowlist capacity is 128
        let mut cap_allowlist = LiveSegmentAllowlist::default();
        let first_id = cap_allowlist.register_or_refresh("https://cdn.bilivideo.com/seg0.m4s".into());
        for i in 1..128 {
            cap_allowlist.register_or_refresh(format!("https://cdn.bilivideo.com/seg{i}.m4s"));
        }
        assert!(cap_allowlist.lookup(&first_id).is_some(), "128th entry should not evict 1st");
        cap_allowlist.register_or_refresh("https://cdn.bilivideo.com/seg128.m4s".into());
        assert!(cap_allowlist.lookup(&first_id).is_none(), "129th entry should evict oldest");

        // 3. End-to-end nested Master -> Child Media Playlist + init/key/segment + >512KiB guard
        let upstream = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = upstream.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let req_path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let (ct, body): (&str, Vec<u8>) = match req_path {
                        "/master/index.m3u8" => (
                            "application/vnd.apple.mpegurl",
                            format!(
                                "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-STREAM-INF:BANDWIDTH=8000000\nhttp://{addr}/nested/child.m3u8\nhttp://{addr}/nested/oversized.m3u8\n"
                            )
                            .into_bytes(),
                        ),
                        "/nested/child.m3u8" => (
                            "application/vnd.apple.mpegurl",
                            concat!(
                                "#EXTM3U\n",
                                "#EXT-X-VERSION:7\n",
                                "#EXT-X-MAP:URI=\"h1794810433.m4s\"\n",
                                "#EXT-X-KEY:METHOD=AES-128,URI='aes.key'\n",
                                "#EXTINF:1.0,\n",
                                "529980219.m4s\n",
                            )
                            .as_bytes()
                            .to_vec(),
                        ),
                        "/nested/oversized.m3u8" => {
                            let mut big = b"#EXTM3U\n".to_vec();
                            big.resize(LIVE_HLS_MAX_PLAYLIST_BYTES + 1024, b'A');
                            ("application/vnd.apple.mpegurl", big)
                        }
                        "/nested/h1794810433.m4s" => ("video/mp4", b"INIT-FTYP-MOOV".to_vec()),
                        "/nested/aes.key" => ("application/octet-stream", b"KEY16BYTES123456".to_vec()),
                        "/nested/529980219.m4s" => ("video/mp4", b"MOOF-MDAT-SEG".to_vec()),
                        _ => ("text/plain", b"NOT_FOUND".to_vec()),
                    };
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                });
            }
        });

        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        let token = Uuid::new_v4().simple().to_string();
        gateway
            .live_hls
            .write()
            .unwrap()
            .insert(
                token.clone(),
                LiveHlsSession {
                    playlist_urls: vec![format!("http://{addr}/master/index.m3u8")],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    segments: Arc::new(RwLock::new(LiveSegmentAllowlist::default())),
                    allow_insecure_for_test: true,
                },
            );
        let master_url = format!("{}/live-hls/{token}/playlist.m3u8", gateway.origin());
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        let client = reqwest::Client::new();
        let master_body = client.get(&master_url).send().await.unwrap().text().await.unwrap();
        let child_paths: Vec<&str> = master_body
            .lines()
            .filter(|l| l.starts_with("/live-hls/"))
            .collect();
        assert_eq!(child_paths.len(), 2, "master should expose child & oversized m3u8: {master_body}");

        // Child playlist must be recursively rewritten so init, key, and m4s all route through /live-hls/{token}/seg/...
        let child_resp = client
            .get(format!("{}{}", gateway.origin(), child_paths[0]))
            .send()
            .await
            .unwrap();
        assert_eq!(child_resp.status(), reqwest::StatusCode::OK);
        assert!(child_resp
            .headers()
            .get(CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("mpegurl"));
        let child_body = child_resp.text().await.unwrap();
        assert!(!child_body.contains("h1794810433.m4s"), "child init must be rewritten: {child_body}");
        assert!(!child_body.contains("aes.key"), "child key must be rewritten: {child_body}");
        assert!(!child_body.contains("529980219.m4s"), "child seg must be rewritten: {child_body}");

        let init_path = child_body
            .lines()
            .find_map(|l| l.strip_prefix("#EXT-X-MAP:URI=\"").and_then(|s| s.strip_suffix('"')))
            .expect("rewritten EXT-X-MAP path");
        let key_path = child_body
            .lines()
            .find_map(|l| l.split("URI='").nth(1).and_then(|s| s.strip_suffix('\'')))
            .expect("rewritten EXT-X-KEY path");
        let seg_path = child_body
            .lines()
            .find(|l| l.starts_with("/live-hls/"))
            .expect("rewritten media segment path");

        let init_bytes = client.get(format!("{}{init_path}", gateway.origin())).send().await.unwrap().bytes().await.unwrap();
        assert_eq!(init_bytes.as_ref(), b"INIT-FTYP-MOOV");
        let key_bytes = client.get(format!("{}{key_path}", gateway.origin())).send().await.unwrap().bytes().await.unwrap();
        assert_eq!(key_bytes.as_ref(), b"KEY16BYTES123456");
        let seg_bytes = client.get(format!("{}{seg_path}", gateway.origin())).send().await.unwrap().bytes().await.unwrap();
        assert_eq!(seg_bytes.as_ref(), b"MOOF-MDAT-SEG");

        // Oversized child playlist (> 512 KiB) must be rejected with 502 Bad Gateway
        let oversized_resp = client
            .get(format!("{}{}", gateway.origin(), child_paths[1]))
            .send()
            .await
            .unwrap();
        assert_eq!(oversized_resp.status(), reqwest::StatusCode::BAD_GATEWAY);
    }

    #[tokio::test]
    async fn reset_network_connections_aborts_stalled_remote_stream_and_retries_stalled_send() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::sync::Notify;

        // Case 1: upstream stalls before sending response headers; network reset
        // aborts the stalled attempt immediately and retries on a fresh socket.
        let send_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let send_addr = send_listener.local_addr().unwrap();
        let first_connected = Arc::new(Notify::new());
        let first_connected_srv = Arc::clone(&first_connected);
        let hold_first = Arc::new(Notify::new());
        let hold_first_srv = Arc::clone(&hold_first);
        tokio::spawn(async move {
            if let Ok((mut s1, _)) = send_listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s1.read(&mut buf).await;
                first_connected_srv.notify_one();
                tokio::spawn(async move {
                    hold_first_srv.notified().await;
                    drop(s1);
                });
            }
            if let Ok((mut s2, _)) = send_listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s2.read(&mut buf).await;
                let _ = s2
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nrecovered")
                    .await;
            }
        });

        // Case 2: upstream sends headers + partial body then hangs; network reset
        // immediately terminates the proxied body stream instead of waiting for read timeout.
        let body_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let body_addr = body_listener.local_addr().unwrap();
        let body_started = Arc::new(Notify::new());
        let body_started_srv = Arc::clone(&body_started);
        let hold_body = Arc::new(Notify::new());
        let hold_body_srv = Arc::clone(&hold_body);
        tokio::spawn(async move {
            if let Ok((mut s, _)) = body_listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\npart")
                    .await;
                body_started_srv.notify_one();
                hold_body_srv.notified().await;
                drop(s);
            }
        });

        let gateway = Arc::new(NativeMediaGateway::bind_local().await.unwrap());
        let send_url = gateway
            .register_remote_headers(
                &format!("http://{send_addr}/media.bin"),
                "application/octet-stream",
                HeaderMap::new(),
            )
            .unwrap();
        let body_url = gateway
            .register_remote_headers(
                &format!("http://{body_addr}/stream.mp4"),
                "video/mp4",
                HeaderMap::new(),
            )
            .unwrap();
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        // Exercise Case 1: stalled send() recovers seamlessly after reset_network_connections().
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let req_fut = tokio::spawn({
            let client = client.clone();
            async move { client.get(&send_url).send().await.unwrap().text().await.unwrap() }
        });
        tokio::time::timeout(Duration::from_secs(2), first_connected.notified())
            .await
            .expect("first upstream connection arrived");
        gateway.reset_network_connections();
        let text = tokio::time::timeout(Duration::from_secs(2), req_fut)
            .await
            .expect("retry after network reset must finish promptly")
            .unwrap();
        assert_eq!(text, "recovered");
        hold_first.notify_one();

        // Exercise Case 2: stalled streaming body terminates promptly after reset_network_connections().
        let mut resp = client.get(&body_url).send().await.unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        tokio::time::timeout(Duration::from_secs(2), body_started.notified())
            .await
            .expect("streaming upstream sent initial chunk");
        let first_chunk = tokio::time::timeout(Duration::from_secs(2), resp.chunk())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(first_chunk.as_ref(), b"part");

        gateway.reset_network_connections();
        let next = tokio::time::timeout(Duration::from_secs(2), resp.chunk())
            .await
            .expect("stalled body must cancel immediately on network change");
        assert!(next.is_err(), "expected reset error on cancelled stream, got {next:?}");
        hold_body.notify_one();
    }

    #[tokio::test]
    async fn overseas_cdn_edgeone_567_and_akamai_403_bounded_chunking_and_302_failover() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let payload: Vec<u8> = (0u8..100u8).collect();
        let total = payload.len() as u64;

        // 1. TencentEdgeOne-style server: returns 567 when Range is omitted, 206 for open-ended Range.
        let edgeone_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let edgeone_addr = edgeone_listener.local_addr().unwrap();
        let edgeone_payload = payload.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = edgeone_listener.accept().await {
                let data = edgeone_payload.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let range = req.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
                    });
                    if let Some(r) = range
                        && let Some((start, end)) = parse_byte_range(&r, data.len() as u64)
                    {
                        let slice = &data[start as usize..=end as usize];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len(),
                            slice.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(slice).await;
                    } else {
                        let _ = socket
                            .write_all(b"HTTP/1.1 567 Unknown\r\nContent-Length: 3\r\nConnection: close\r\n\r\nwaf")
                            .await;
                    }
                });
            }
        });

        // 2. Akamai-style server: returns 403 on missing Range, open-ended Range, OR Range span > 16 bytes.
        let akamai_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let akamai_addr = akamai_listener.local_addr().unwrap();
        let akamai_payload = payload.clone();
        let akamai_requests = Arc::new(AtomicUsize::new(0));
        let akamai_requests_srv = Arc::clone(&akamai_requests);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = akamai_listener.accept().await {
                let data = akamai_payload.clone();
                let hits = Arc::clone(&akamai_requests_srv);
                tokio::spawn(async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 2048];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let range = req.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
                    });
                    let bounded_ok = range.as_deref().and_then(|r| {
                        let spec = r.strip_prefix("bytes=")?;
                        let (s, e) = spec.split_once('-')?;
                        if s.is_empty() || e.is_empty() {
                            return None;
                        }
                        let start: u64 = s.parse().ok()?;
                        let end: u64 = e.parse().ok()?;
                        if end < start || end - start + 1 > 16 {
                            return None;
                        }
                        Some((start, end.min(data.len() as u64 - 1)))
                    });
                    if let Some((start, end)) = bounded_ok {
                        let slice = &data[start as usize..=end as usize];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len(),
                            slice.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(slice).await;
                    } else {
                        let _ = socket
                            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 6\r\nConnection: close\r\n\r\ndeny43")
                            .await;
                    }
                });
            }
        });

        // 3. 302 redirect to http:// server -> should fail over cleanly to healthy mirror.
        let redir_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let redir_addr = redir_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = redir_listener.accept().await {
                let mut buf = [0u8; 2048];
                let _ = socket.read(&mut buf).await;
                let _ = socket
                    .write_all(b"HTTP/1.1 302 Found\r\nLocation: http://insecure.example/v.m4s\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await;
            }
        });

        let mut gateway_inner = NativeMediaGateway::bind_local().await.unwrap();
        gateway_inner.upstream_chunk_bytes = 16;
        let gateway = Arc::new(gateway_inner);

        let edgeone_url = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![format!("http://{edgeone_addr}/video.m4s")],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    referer: None,
                    headers: None,
                },
                "video/mp4",
                None,
            )
            .unwrap();
        let akamai_url = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![format!("http://{akamai_addr}/video.m4s")],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    referer: None,
                    headers: None,
                },
                "video/mp4",
                None,
            )
            .unwrap();
        let redir_failover_url = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![
                        format!("http://{redir_addr}/v.m4s"),
                        format!("http://{edgeone_addr}/video.m4s"),
                    ],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    referer: None,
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

        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        // Case A: EdgeOne with no client Range -> gateway sends Range: bytes=0-, returns 200 OK with full payload.
        let r_eo = client.get(&edgeone_url).send().await.unwrap();
        assert_eq!(r_eo.status(), reqwest::StatusCode::OK);
        assert_eq!(r_eo.headers()[CONTENT_LENGTH], total.to_string().as_str());
        assert!(r_eo.headers().get(CONTENT_RANGE).is_none());
        assert_eq!(r_eo.bytes().await.unwrap().as_ref(), payload.as_slice());

        // Case B: Akamai with no client Range -> retries bounded 16-byte chunks, returns 200 OK + full stitched payload.
        let r_ak_full = client.get(&akamai_url).send().await.unwrap();
        assert_eq!(r_ak_full.status(), reqwest::StatusCode::OK);
        assert_eq!(
            r_ak_full.headers()[CONTENT_LENGTH],
            total.to_string().as_str()
        );
        assert!(r_ak_full.headers().get(CONTENT_RANGE).is_none());
        assert_eq!(r_ak_full.bytes().await.unwrap().as_ref(), payload.as_slice());
        assert!(
            akamai_requests.load(Ordering::SeqCst) >= 7,
            "expected multi-chunk stitching across 100 bytes in 16-byte chunks"
        );

        // Case C: Akamai with open-ended seek Range: bytes=25- -> returns 206 bytes 25-99/100 + stitched tail.
        let r_ak_seek = client
            .get(&akamai_url)
            .header(RANGE, "bytes=25-")
            .send()
            .await
            .unwrap();
        assert_eq!(r_ak_seek.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(r_ak_seek.headers()[CONTENT_RANGE], "bytes 25-99/100");
        assert_eq!(r_ak_seek.headers()[CONTENT_LENGTH], "75");
        assert_eq!(r_ak_seek.bytes().await.unwrap().as_ref(), &payload[25..]);

        // Case D: Akamai with oversized bounded Range: bytes=10-50 -> stitched exact slice 10..=50.
        let r_ak_slice = client
            .get(&akamai_url)
            .header(RANGE, "bytes=10-50")
            .send()
            .await
            .unwrap();
        assert_eq!(r_ak_slice.status(), reqwest::StatusCode::PARTIAL_CONTENT);
        assert_eq!(r_ak_slice.headers()[CONTENT_RANGE], "bytes 10-50/100");
        assert_eq!(r_ak_slice.headers()[CONTENT_LENGTH], "41");
        assert_eq!(r_ak_slice.bytes().await.unwrap().as_ref(), &payload[10..=50]);

        // Case E: 302 redirect to http:// fails over cleanly to backup mirror.
        let r_redir = client.get(&redir_failover_url).send().await.unwrap();
        assert_eq!(r_redir.status(), reqwest::StatusCode::OK);
        assert_eq!(r_redir.bytes().await.unwrap().as_ref(), payload.as_slice());
    }

    #[tokio::test]
    async fn hedged_race_beats_stalled_cdn_demotes_slow_host_and_resets_on_network_change() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let payload = b"fast-backup-video-bytes".to_vec();
        let slow_hits = Arc::new(AtomicUsize::new(0));
        let slow_hits_srv = Arc::clone(&slow_hits);
        let slow_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let slow_addr = slow_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = slow_listener.accept().await {
                let hits = Arc::clone(&slow_hits_srv);
                tokio::spawn(async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    tokio::time::sleep(Duration::from_millis(2_500)).await;
                    let _ = socket
                        .write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes 0-3/4\r\nContent-Length: 4\r\nConnection: close\r\n\r\nslow")
                        .await;
                });
            }
        });

        let fast_hits = Arc::new(AtomicUsize::new(0));
        let fast_hits_srv = Arc::clone(&fast_hits);
        let fast_payload = payload.clone();
        let fast_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let fast_addr = fast_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = fast_listener.accept().await {
                let hits = Arc::clone(&fast_hits_srv);
                let data = fast_payload.clone();
                tokio::spawn(async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len() - 1,
                        data.len(),
                        data.len()
                    );
                    let _ = socket.write_all(hdr.as_bytes()).await;
                    let _ = socket.write_all(&data).await;
                });
            }
        });

        let mut gw = NativeMediaGateway::bind_local().await.unwrap();
        gw.media_hedge_delay = Duration::from_millis(40);
        let gateway = Arc::new(gw);

        let url_a = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![
                        format!("http://{slow_addr}/a.m4s"),
                        format!("http://{fast_addr}/a.m4s"),
                    ],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    referer: None,
                    headers: None,
                },
                "video/mp4",
                None,
            )
            .unwrap();
        // A second distinct registration pointing at the same slow+fast hosts verifies cross-video host health!
        let url_b = gateway
            .register_source(
                MediaSource::Remote {
                    urls: vec![
                        format!("http://{slow_addr}/b.m4s"),
                        format!("http://{fast_addr}/b.m4s"),
                    ],
                    active_index: Arc::new(AtomicUsize::new(0)),
                    cookie_header: None,
                    referer: None,
                    headers: None,
                },
                "video/mp4",
                None,
            )
            .unwrap();

        let server = Arc::clone(&gateway);
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        // Request 1: hedged backup wins well before the 600ms stall on slow_addr.
        let t0 = Instant::now();
        let resp1 = client.get(&url_a).send().await.unwrap();
        assert_eq!(resp1.status(), reqwest::StatusCode::OK);
        assert_eq!(resp1.bytes().await.unwrap().as_ref(), payload.as_slice());
        assert!(
            t0.elapsed() < Duration::from_millis(1_500),
            "hedged race should beat 2500ms stall, took {:?}",
            t0.elapsed()
        );
        assert_eq!(slow_hits.load(Ordering::SeqCst), 1);
        assert_eq!(fast_hits.load(Ordering::SeqCst), 1);

        // Request 2 (different video token, same hosts): slow_addr is soft-demoted, so fast_addr goes first with 0 slow hits!
        let t1 = Instant::now();
        let resp2 = client.get(&url_b).send().await.unwrap();
        assert_eq!(resp2.status(), reqwest::StatusCode::OK);
        assert_eq!(resp2.bytes().await.unwrap().as_ref(), payload.as_slice());
        assert!(t1.elapsed() < Duration::from_millis(1_000));
        assert_eq!(
            slow_hits.load(Ordering::SeqCst),
            1,
            "demoted slow host should be skipped on subsequent videos"
        );
        assert_eq!(fast_hits.load(Ordering::SeqCst), 2);

        // Network reset clears learned host health.
        gateway.reset_network_connections();
        let rank = gateway
            .cdn_health
            .read()
            .unwrap()
            .host_rank(&format!("http://{slow_addr}/b.m4s"), Instant::now());
        assert_eq!(rank, 0);
    }

    #[tokio::test]
    async fn live_hls_playlist_hedged_race_beats_stalled_primary_line() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let slow_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let slow_addr = slow_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = slow_listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    tokio::time::sleep(Duration::from_millis(2_500)).await;
                    let _ = socket
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: 7\r\nConnection: close\r\n\r\n#EXTM3U")
                        .await;
                });
            }
        });

        let fast_listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let fast_addr = fast_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = fast_listener.accept().await {
                tokio::spawn(async move {
                    let mut buf = [0u8; 1024];
                    let _ = socket.read(&mut buf).await;
                    let body = "#EXTM3U\n#EXT-X-VERSION:7\n#EXTINF:1.0,\nseg0.m4s\n";
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(hdr.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                });
            }
        });

        let mut gw = NativeMediaGateway::bind_local().await.unwrap();
        gw.live_hls_hedge_delay = Duration::from_millis(40);
        let gateway = Arc::new(gw);
        let token = Uuid::new_v4().simple().to_string();
        gateway.live_hls.write().unwrap().insert(
            token.clone(),
            LiveHlsSession {
                playlist_urls: vec![
                    format!("http://{slow_addr}/live/index.m3u8"),
                    format!("http://{fast_addr}/live/index.m3u8"),
                ],
                active_index: Arc::new(AtomicUsize::new(0)),
                segments: Arc::new(RwLock::new(LiveSegmentAllowlist::default())),
                allow_insecure_for_test: true,
            },
        );
        let playlist_url = format!("{}/live-hls/{token}/playlist.m3u8", gateway.origin);
        let server = Arc::clone(&gateway);
        tokio::spawn(async move {
            let _ = server.serve().await;
        });

        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let t0 = Instant::now();
        let resp = client.get(&playlist_url).send().await.unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::OK);
        let body = resp.text().await.unwrap();
        assert!(body.contains("/live-hls/"), "expected rewritten segment URI: {body}");
        assert!(
            t0.elapsed() < Duration::from_millis(1_500),
            "hedged live playlist should beat 2500ms stall, took {:?}",
            t0.elapsed()
        );
        // Active index switched to backup index 1!
        let active = gateway
            .live_hls
            .read()
            .unwrap()
            .sessions
            .get(&token)
            .unwrap()
            .active_index
            .load(Ordering::Relaxed);
        assert_eq!(active, 1);
    }
}
