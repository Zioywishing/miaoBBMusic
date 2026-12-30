use crate::offline_downloads::{OfflineDownloadManager, OfflineDownloadRecord, offline_entry_id};
use crate::source::{BilibiliSource, LoginState, SourceAdapter, SourceError, SourceUser};
use miaobb_contracts::generated::{HybridErrorDto, HybridRequestEnvelope, HybridResponseEnvelope};
use miaobb_native_core::domain::catalog::{
    CommentItem, DanmakuSendRequest, DynamicFeedItem, DynamicOriginItem, LiveRoomSummary,
    MessageItem, MessagesPage, SubtitleCue, VideoChapter, VideoDetail, VideoSummary,
};
use miaobb_native_core::infrastructure::{
    bilibili::{BilibiliError, normalize_image_url, normalize_subtitle_fetch_url},
    cache::NativeFileCache,
    image_cache::ImageDiskCache,
    media_gateway::NativeMediaGateway,
    storage::sqlite::{
        AppSettings, AudioSceneSaveInput, LibraryImportMode, LocalLyricsSaveInput, SavedQueueState,
        SqliteUserDataStore, StorageError, StoredFavoriteVideo, StoredLoopBookmark,
        StoredWatchHistoryItem,
    },
};
use qrcode::{QrCode, render::svg};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use thiserror::Error;
use uuid::Uuid;
fn lock_runtime_directory(file: &std::fs::File) -> Result<(), HostError> {
    // Rust 1.91's std file locks explicitly exclude Android. Bionic supports
    // flock, with the same open-file lifetime semantics used on Linux.
    #[cfg(target_os = "android")]
    let result = {
        use std::os::fd::AsRawFd;
        // SAFETY: the live File owns this descriptor for the entire call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    };
    #[cfg(not(target_os = "android"))]
    let result = file.try_lock().map_err(std::io::Error::from);
    result.map_err(|error| {
        HostError::Storage(if error.kind() == std::io::ErrorKind::WouldBlock {
            "DATA_DIRECTORY_IN_USE".into()
        } else {
            format!("DATA_DIRECTORY_LOCK_FAILED: {error}")
        })
    })
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HostConfig {
    pub platform: String,
    pub data_dir: PathBuf,
    #[serde(default)]
    pub source_mode: Option<String>,
}
#[derive(Debug, Error)]
pub enum HostError {
    #[error("invalid hybrid request: {0}")]
    InvalidRequest(#[from] serde_json::Error),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("native storage failed: {0}")]
    Storage(String),
    #[error("native media failed: {0}")]
    Media(String),
    #[error("favorite operation failed: {0}")]
    Favorite(String),
    #[error("a QR login has not been started")]
    LoginNotStarted,
    #[error("video not loaded")]
    VideoNotLoaded,
    #[error("comment not found")]
    CommentNotFound,
    #[error("原动态或评论区已不存在")]
    CommentAreaNotFound,
    #[error("该内容已关闭评论区")]
    CommentsDisabled,
    #[error("method not found")]
    MethodNotFound,
    #[error("task still running")]
    TaskRunning,
    #[error("invalid payload")]
    InvalidPayload,
    #[error("{0}")]
    InvalidInput(String),
    #[error("invalid backup format: {0}")]
    InvalidBackupFormat(String),
}
struct NativeSource {
    urls: Vec<String>,
}
struct HostState {
    auth: Option<SourceUser>,
    qr_key: Option<String>,
    revision: u64,
    videos: HashMap<String, VideoDetail>,
    video_summaries: HashMap<String, VideoSummary>,
    video_aids: HashMap<String, u64>,
    cover_urls: HashMap<String, String>,
    cloud_folder_meta: HashMap<u64, (String, bool)>,
    subtitle_cache: HashMap<String, Vec<SubtitleCue>>,
    subtitle_cache_order: VecDeque<String>,
    conditions: Value,
}
pub struct NativeHost {
    session_health: crate::session_health::SessionHealth,
    native_sources: Mutex<HashMap<String, NativeSource>>,
    live_sources: Mutex<HashMap<String, Vec<String>>>,
    config: HostConfig,
    source: Arc<dyn SourceAdapter>,
    store: Arc<Mutex<SqliteUserDataStore>>,
    downloads: OfflineDownloadManager,
    cache: Arc<NativeFileCache>,
    image_cache: Arc<ImageDiskCache>,
    gateway: Arc<NativeMediaGateway>,
    state: Arc<Mutex<HostState>>,
    _directory_lock: std::fs::File,
}
impl NativeHost {
    pub async fn new(config: HostConfig) -> Result<Arc<Self>, HostError> {
        std::fs::create_dir_all(&config.data_dir).map_err(|e| HostError::Storage(e.to_string()))?;
        let store = SqliteUserDataStore::open(&config.data_dir.join("user-data.sqlite3"))
            .map_err(|e| HostError::Storage(e.to_string()))?;
        let session = store
            .load_session()
            .map_err(|e| HostError::Storage(e.to_string()))?;
        let source: Arc<dyn SourceAdapter> = match config.source_mode.as_deref() {
            #[cfg(feature = "test-fixtures")]
            Some("fixture") => crate::fixture::source_at(&config.data_dir),
            None | Some("bilibili") => Arc::new(BilibiliSource::new(session.as_deref())?),
            _ => return Err(HostError::InvalidPayload),
        };
        Self::with_parts(config, store, source).await
    }
    pub async fn with_parts(
        config: HostConfig,
        store: SqliteUserDataStore,
        source: Arc<dyn SourceAdapter>,
    ) -> Result<Arc<Self>, HostError> {
        std::fs::create_dir_all(&config.data_dir).map_err(|e| HostError::Storage(e.to_string()))?;
        let directory_lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(config.data_dir.join(".runtime.lock"))
            .map_err(|e| HostError::Storage(e.to_string()))?;
        lock_runtime_directory(&directory_lock)?;
        let cache = Arc::new(
            NativeFileCache::new(&config.data_dir.join("cache"))
                .map_err(|e| HostError::Storage(e.to_string()))?,
        );
        let image_cache = Arc::new(
            ImageDiskCache::new(&config.data_dir.join("cache").join("images-v1"))
                .map_err(|e| HostError::Storage(e.to_string()))?,
        );
        let gateway = Arc::new(
            NativeMediaGateway::bind_local()
                .await
                .map_err(|e| HostError::Media(e.to_string()))?,
        );
        let server = gateway.clone();
        tokio::spawn(async move {
            let _ = server.serve().await;
        });
        let downloads = OfflineDownloadManager::new(&config.data_dir)
            .map_err(|e| HostError::Storage(e.to_string()))?;
        let _ = downloads.recover_on_startup(&store);
        let auth = source.current_user().await.unwrap_or(None).map(|mut user| {
            user.avatar_url = gateway
                .register_remote(&user.avatar_url, "image/jpeg", source.session().as_deref())
                .unwrap_or_default();
            user
        });
        let default_unmetered = config.platform != "android";
        let host = Arc::new(Self {
            session_health: Default::default(),
            native_sources: Mutex::new(HashMap::new()),
            live_sources: Mutex::new(HashMap::new()),
            config,
            source,
            store: Arc::new(Mutex::new(store)),
            downloads,
            cache,
            image_cache,
            gateway,
            state: Arc::new(Mutex::new(HostState {
                auth,
                qr_key: None,
                revision: 1,
                videos: HashMap::new(),
                video_summaries: HashMap::new(),
                video_aids: HashMap::new(),
                cover_urls: HashMap::new(),
                cloud_folder_meta: HashMap::new(),
                subtitle_cache: HashMap::new(),
                subtitle_cache_order: VecDeque::new(),
                conditions: json!({"charging":false,"unmetered":default_unmetered,"idle":false}),
            })),
            _directory_lock: directory_lock,
        });
        Ok(host)
    }

    pub fn canonical_media_url(&self, resource_url: &str) -> Option<String> {
        self.gateway.remote_url_for(resource_url)
    }

    pub fn image_disk_cache(&self) -> Arc<ImageDiskCache> {
        Arc::clone(&self.image_cache)
    }

    pub fn load_recent_thumbhashes(&self, limit: usize) -> HashMap<String, Vec<u8>> {
        self.store
            .lock()
            .ok()
            .and_then(|store| store.load_recent_thumbhashes(limit).ok())
            .unwrap_or_default()
    }

    pub fn save_thumbhash(&self, url_hash: &str, thumbhash: &[u8]) {
        if let Ok(store) = self.store.lock() {
            let _ = store.save_thumbhash(url_hash, thumbhash);
        }
    }
    pub fn update_platform_state(&self, value: Value) {
        if value.is_object() {
            let mut state = self.state.lock().unwrap();
            if state.conditions == value {
                return;
            }
            state.conditions = value;
        }
    }
    pub fn set_platform_conditions(&self, charging: bool, unmetered: bool, idle: bool) {
        self.update_platform_state(json!({"charging":charging,"unmetered":unmetered,"idle":idle}));
    }
    /// Returns whether the current network is unmetered (Wi-Fi / broadband / desktop default).
    /// Metered Wi-Fi (such as mobile hotspots) and cellular networks return `false`.
    pub fn is_unmetered(&self) -> bool {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.conditions["unmetered"].as_bool())
            .unwrap_or(self.config.platform != "android")
    }
    /// Updates the unmetered/metered network flag without evicting active HTTP
    /// connection pools (used for initial boot sync and metered-flag-only updates).
    pub fn sync_network_conditions(&self, unmetered: bool) {
        if let Ok(mut state) = self.state.lock()
            && let Some(map) = state.conditions.as_object_mut()
        {
            map.insert("unmetered".into(), json!(unmetered));
        }
    }
    /// Evicts stale pooled HTTP sockets across Bilibili API, local media
    /// gateway, and offline downloads after a network transition (e.g. Wi-Fi <-> cellular).
    pub fn on_network_changed(&self, unmetered: Option<bool>) {
        if let Some(unmetered) = unmetered {
            self.sync_network_conditions(unmetered);
        }
        self.source.reset_network_connections();
        self.gateway.reset_network_connections();
        self.downloads.reset_network_connections();
    }
    /// Resolves the default video quality `qn` from stored settings and the
    /// current network type (Wi-Fi/unmetered vs cellular/metered).
    pub fn default_video_quality(&self) -> u32 {
        let settings = self
            .store
            .lock()
            .ok()
            .and_then(|store| store.load_settings().ok())
            .map(|s| settings_dto(&s))
            .unwrap_or_default();
        video_quality_for_settings(&settings, self.is_unmetered())
    }
    pub async fn handle_envelope_json(&self, request_json: &str) -> String {
        let parsed = serde_json::from_str::<HybridRequestEnvelope>(request_json);
        let request = match parsed {
            Ok(request) => request,
            Err(error) => {
                return serde_json::to_string(&HybridResponseEnvelope {
                    request_id: String::new(),
                    result_json: None,
                    error: Some(error_dto(&HostError::InvalidRequest(error))),
                    protocol_version: 1,
                })
                .expect("response envelope serialization");
            }
        };
        let payload = serde_json::from_str::<Value>(&request.payload_json)
            .map_err(HostError::InvalidRequest)
            .and_then(|payload| {
                if matches!(request.protocol_version, 1 | 2) {
                    Ok(payload)
                } else {
                    Err(HostError::InvalidPayload)
                }
            });
        let result = match payload {
            Ok(payload) => self.dispatch(&request.method, payload).await,
            Err(error) => Err(error),
        };
        let response = match result {
            Ok(result) => HybridResponseEnvelope {
                request_id: request.request_id,
                result_json: Some(result.to_string()),
                error: None,
                protocol_version: if request.protocol_version == 2 { 2 } else { 1 },
            },
            Err(error) => HybridResponseEnvelope {
                request_id: request.request_id,
                result_json: None,
                error: Some(error_dto(&error)),
                protocol_version: if request.protocol_version == 2 { 2 } else { 1 },
            },
        };
        serde_json::to_string(&response).expect("response envelope serialization")
    }

    pub(crate) async fn prepare_source(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = payload["videoId"]
            .as_str()
            .ok_or(HostError::InvalidPayload)?;
        let part_id = payload["partId"]
            .as_str()
            .ok_or(HostError::InvalidPayload)?;
        // Seamless offline playback: serve verified local files with 0 network calls!
        let completed_offline = {
            let store = self.store.lock().expect("store lock poisoned");
            self.downloads.lookup_completed(&store, video_id, part_id)
        };
        if let Some(offline) = completed_offline {
            let audio_mime = if offline.record.audio_mime.trim().is_empty() {
                "audio/mp4"
            } else {
                offline.record.audio_mime.as_str()
            };
            let audio_url = self
                .gateway
                .register(&offline.audio_path, audio_mime)
                .map_err(|e| HostError::Media(e.to_string()))?;
            let id = uuid::Uuid::new_v4().to_string();
            let selection = miaobb_contracts::generated::MediaQualitySelection {
                video_quality: offline.record.quality,
                audio_quality: offline.record.audio_quality.unwrap_or(30280),
                video_qualities: vec![offline.record.quality],
                audio_qualities: vec![offline.record.audio_quality.unwrap_or(30280)],
            };
            if offline.record.mode == "video"
                && let Some(ref video_path) = offline.video_path
            {
                let video_mime = if offline.record.video_mime.trim().is_empty() {
                    "video/mp4"
                } else {
                    offline.record.video_mime.as_str()
                };
                let video_url = match self.gateway.register(video_path, video_mime) {
                    Ok(url) => url,
                    Err(error) => {
                        self.gateway.unregister(&audio_url);
                        return Err(HostError::Media(error.to_string()));
                    }
                };
                self.native_sources
                    .lock()
                    .expect("sources lock poisoned")
                    .insert(
                        id.clone(),
                        NativeSource {
                            urls: vec![video_url.clone(), audio_url.clone()],
                        },
                    );
                return Ok(json!({
                    "sourceId": id,
                    "videoUrl": video_url,
                    "audioUrl": audio_url,
                    "durationMs": offline.record.duration_ms,
                    "offline": true,
                    "audioOnly": false,
                    "contentIdentity": {
                        "upstream": Value::Null,
                        "provider": "offline",
                        "videoId": video_id,
                        "partId": part_id,
                        "selection": selection,
                    },
                    "selection": selection,
                    "streamInfo": Value::Null,
                    "isPreview": false,
                }));
            }
            self.native_sources
                .lock()
                .expect("sources lock poisoned")
                .insert(
                    id.clone(),
                    NativeSource {
                        urls: vec![audio_url.clone()],
                    },
                );
            return Ok(json!({
                "sourceId": id,
                "videoUrl": "",
                "audioUrl": audio_url,
                "durationMs": offline.record.duration_ms,
                "offline": true,
                "audioOnly": true,
                "contentIdentity": {
                    "upstream": Value::Null,
                    "provider": "offline",
                    "videoId": video_id,
                    "partId": part_id,
                    "selection": selection,
                },
                "selection": selection,
                "streamInfo": Value::Null,
                "isPreview": false,
            }));
        }
        let quality = payload["quality"]
            .as_u64()
            .filter(|&v| v > 0)
            .map(|v| v as u32)
            .unwrap_or_else(|| self.default_video_quality());
        let audio_quality = payload["audioQuality"].as_u64().map(|v| v as u32);
        let allow_flac = payload["allowFlac"].as_bool().unwrap_or(true);
        let allow_hevc = payload
            .get("allowHevc")
            .or_else(|| payload.get("allow_hevc"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let ep_id = optional_u64_field(payload, "epId")
            .or_else(|| optional_u64_field(payload, "ep_id"))
            .filter(|&v| v > 0);
        let streams = self
            .source
            .playback_sources_for_request(
                video_id,
                part_id,
                quality,
                audio_quality,
                allow_flac,
                allow_hevc,
                ep_id,
            )
            .await?;
        let cached = self
            .state
            .lock()
            .expect("state lock poisoned")
            .videos
            .get(video_id)
            .cloned();
        let detail = match cached {
            Some(detail) => detail,
            None => self.source.detail(video_id).await?,
        };
        let duration = detail
            .parts
            .iter()
            .find(|p| p.cid.to_string() == part_id)
            .map(|p| p.duration_ms)
            .unwrap_or(detail.summary.duration_ms);
        let register = |stream: crate::source::PlayableStream| {
            match stream.bytes {
                Some(bytes) => self.gateway.register_bytes(bytes, &stream.content_type),
                None => {
                    let mut urls = Vec::with_capacity(1 + stream.backup_urls.len());
                    urls.push(stream.url);
                    urls.extend(stream.backup_urls);
                    self.gateway.register_remote_with_options(
                        &urls,
                        &stream.content_type,
                        stream.cookie_header.as_deref(),
                        stream.referer.as_deref(),
                    )
                }
            }
            .map_err(|e| HostError::Media(e.to_string()))
        };
        let descriptor = |stream: &crate::source::PlayableStream| json!({"path":reqwest::Url::parse(&stream.url).ok().map(|url|url.path().to_owned()),"codecIdentity":"source-path","verification":"unverified"});
        let upstream = json!({"video":descriptor(&streams.video),"audio":streams.audio.as_ref().map(&descriptor)});

        let video = register(streams.video)?;
        let audio = match streams.audio {
            Some(stream) => match register(stream) {
                Ok(url) => url,
                Err(error) => {
                    self.gateway.unregister(&video);
                    return Err(error);
                }
            },
            None => video.clone(),
        };
        let id = uuid::Uuid::new_v4().to_string();
        self.native_sources
            .lock()
            .expect("sources lock poisoned")
            .insert(
                id.clone(),
                NativeSource {
                    urls: if audio == video {
                        vec![video.clone()]
                    } else {
                        vec![video.clone(), audio.clone()]
                    },
                },
            );
        Ok(
            json!({"sourceId":id,"videoUrl":video,"audioUrl":audio,"durationMs":duration,"offline":false,"audioOnly":false,"isPreview":streams.is_preview,"contentIdentity":{"upstream":upstream,"provider":self.config.source_mode.as_deref().unwrap_or("bilibili"),"videoId":video_id,"partId":part_id,"selection":streams.selection},"selection":streams.selection,"streamInfo":streams.stream_info}),
        )
    }

    pub(crate) fn release_source(&self, id: &str) {
        if let Some(source) = self.native_sources.lock().unwrap().remove(id) {
            for url in source.urls {
                self.gateway.unregister(&url);
            }
        }
    }

    /// A stable identifier for the current session's auth rejection, if any.
    /// The consumer decides whether it had an authenticated user to notify.
    pub fn session_rejection(&self) -> Option<u64> {
        self.session_health.rejection()
    }

    pub async fn dispatch(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        let session = self.session_health.revision();
        let result = self.dispatch_inner(method, payload).await;
        if let Err(error) = &result {
            self.session_health.observe(session, error);
        }
        result
    }
    async fn dispatch_inner(&self, method: &str, payload: Value) -> Result<Value, HostError> {
        match method {
            "app.getRawSnapshot" => self.raw_snapshot(),
            "app.getStoredState" => {
                let key = payload["key"].as_str().ok_or(HostError::InvalidPayload)?;
                Ok(
                    json!({"key":key,"value":self.store.lock().unwrap().read_state(key).map_err(|e|HostError::Storage(e.to_string()))?}),
                )
            }
            "system.getEnvironment" => Ok(
                json!({"platform":self.config.platform,"dataDirectory":self.config.data_dir,"conditions":self.state.lock().unwrap().conditions}),
            ),
            "media.resolve" => self.prepare_source(&payload).await,
            "media.getSourceIdentity" => {
                let id = payload["sourceId"]
                    .as_str()
                    .ok_or(HostError::InvalidPayload)?;
                let sources = self.native_sources.lock().unwrap();
                let source = sources.get(id).ok_or(HostError::InvalidPayload)?;
                Ok(
                    json!({"resources":source.urls.iter().map(|url|json!({"url":url,"identity":self.gateway.resource_identity(url)})).collect::<Vec<_>>()}),
                )
            }
            "media.release" => {
                let id = payload["sourceId"]
                    .as_str()
                    .ok_or(HostError::InvalidPayload)?;
                self.release_source(id);
                Ok(json!({"released":true}))
            }
            "accounts.getCredentials" => Ok(json!({
                "provider": "bilibili",
                "session": self.store.lock().expect("store lock poisoned").load_session().map_err(|e|HostError::Storage(e.to_string()))?,
            })),
            "system.handshake" => Ok(json!({
                "selectedProtocolVersion": 1,
                "platform": self.config.platform,
                "capabilities": [
                    "auth", "search", "favorites", "settings",
                    "feed", "comments", "danmaku", "space", "history",
                    "cloud-favorites", "danmaku-send", "search-users", "subtitles", "bookmarks", "following", "watch-later", "cloud-history", "seasons", "charts", "library-portability", "hires-dash", "queue-persistence", "audio-scenes", "local-lyrics", "video-chapters", "diagnostics", "videoshot", "video-tags", "space-collections", "space-dynamics", "rich-dynamics", "messages-inbox", "content-blocklist", "rankings-14", "live-rooms", "cloud-heartbeat", "offline-downloads", "pgc-playback", "cloud-favorites-crud", "player-gestures", "pgc-search", "short-link-resolve", "pgc-follow-list", "dynamic-comments", "cloud-history-full", "live-search", "live-areas", "space-relations", "message-focus", "space-favorites", "cloud-favorites-subscribe", "search-tids", "weekly-issues", "live-multi-line", "live-room-following", "dynamic-rich-cards", "dynamic-article-detail", "comment-terminal-errors", "pgc-offline-download", "live-nested-hls-proxy", "live-multi-format-lines", "live-quality-pref", "cloud-favorites-organize", "watch-later-clear-all", "cloud-video-progress", "pgc-follow-status", "relation-tags", "comment-mentions", "message-quick-reply", "pgc-timeline", "video-ai-summary", "comment-emote-panel", "cloud-favorites-sort", "search-pubtime-range", "following-live-portal", "space-coins-likes", "video-staff", "pgc-multi-seasons", "live-sub-areas", "search-users-filter"
                ],
            })),
            "app.getBootstrapSnapshot" => self.bootstrap(),
            "app.getCoreSnapshot" => self.core_snapshot(),
            "storage.getUsage" => self.storage_usage(),
            "auth.startQrLogin" => self.start_login().await,
            "auth.pollQrLogin" => self.poll_login().await,
            "auth.logout" => self.logout(),
            "search.videos" => self.search(&payload).await,
            "search.users" => self.search_users(&payload).await,
            "search.pgc" => self.search_pgc(&payload).await,
            "search.live" => self.search_live(&payload).await,
            "link.resolveShort" => self.resolve_short_link(&payload).await,
            "search.hot" => self.search_hot().await,
            "search.suggest" => self.search_suggest(&payload).await,
            "search.history.list" => self.search_history_list(),
            "search.history.add" => self.search_history_add(&payload),
            "search.history.remove" => self.search_history_remove(&payload),
            "search.history.clear" => self.search_history_clear(),
            "feed.recommended" | "feed.home" => self.feed_recommended(&payload).await,
            "feed.ranking" => self.feed_ranking(&payload).await,
            "feed.weeklyIssues" => self.feed_weekly_issues().await,
            "live.areas" => self.live_areas().await,
            "live.popular" => self.live_popular(&payload).await,
            "live.followed" => self.live_followed(&payload).await,
            "live.roomDetail" => self.live_room_detail(&payload).await,
            "live.playInfo" => self.live_play_info(&payload).await,
            "live.releasePlay" => self.live_release_play(&payload),
            "live.danmuInfo" => self.live_danmu_info(&payload).await,
            "live.sendDanmaku" => self.live_send_danmaku(&payload).await,
            "history.reportProgress" => self.history_report_progress(&payload).await,
            "downloads.list" => self.downloads_list(),
            "downloads.start" => self.downloads_start(&payload).await,
            "downloads.pause" => self.downloads_pause(&payload).await,
            "downloads.resume" => self.downloads_resume(&payload),
            "downloads.cancel" => self.downloads_cancel(&payload).await,
            "downloads.remove" => self.downloads_remove(&payload).await,
            "downloads.clearAll" => self.downloads_clear_all().await,
            "downloads.setQuota" => self.downloads_set_quota(&payload),
            "video.getDetail" => self.detail(&payload).await,
            "video.relation" => self.video_relation(&payload).await,
            "video.related" => self.video_related(&payload).await,
            "video.interact" => self.video_interact(&payload).await,
            "video.chapters" => self.video_chapters(&payload).await,
            "video.cloudProgress" => self.video_cloud_progress(&payload).await,
            "video.aiSummary" => self.video_ai_summary(&payload).await,
            "video.videoshot" => self.video_videoshot(&payload).await,
            "video.tags" => self.video_tags(&payload).await,
            "comments.list" => self.comments_list(&payload).await,
            "comments.replies" => self.comments_replies(&payload).await,
            "comments.post" => self.comments_post(&payload).await,
            "comments.like" => self.comments_like(&payload).await,
            "space.profile" => self.space_profile(&payload).await,
            "space.videos" => self.space_videos(&payload).await,
            "space.collections" => self.space_collections(&payload).await,
            "space.collectionArchives" => self.space_collection_archives(&payload).await,
            "space.dynamics" => self.space_dynamics(&payload).await,
            "space.followings" | "space.searchFollowings" => self.space_followings(&payload).await,
            "space.followers" => self.space_followers(&payload).await,
            "space.relations" => self.space_relations(&payload).await,
            "space.favorites" => self.space_favorites(&payload).await,
            "space.coinedVideos" => self.space_coined_videos(&payload).await,
            "space.likedVideos" => self.space_liked_videos(&payload).await,
            "danmaku.list" => self.danmaku_list(&payload).await,
            "danmaku.send" | "danmaku.post" => self.danmaku_send(&payload).await,
            "pgc.follow" => self.pgc_follow(&payload).await,
            "pgc.followList" => self.pgc_follow_list(&payload).await,
            "pgc.followStatusUpdate" | "pgc.updateFollowStatus" => {
                self.pgc_follow_status_update(&payload).await
            }
            "pgc.timeline" => self.pgc_timeline(&payload).await,
            "relation.tags" => self.relation_tags().await,
            "relation.tagMembers" => self.relation_tag_members(&payload).await,
            "relation.userTags" => self.relation_user_tags(&payload).await,
            "relation.setUserTags" => self.relation_set_user_tags(&payload).await,
            "relation.createTag" => self.relation_create_tag(&payload).await,
            "relation.renameTag" => self.relation_rename_tag(&payload).await,
            "relation.deleteTag" => self.relation_delete_tag(&payload).await,
            "cloudFavorites.folders" | "fav.cloud.folders" => {
                self.cloud_favorites_folders(&payload).await
            }
            "cloudFavorites.resources" | "fav.cloud.resources" => {
                self.cloud_favorites_resources(&payload).await
            }
            "cloudFavorites.deal" | "fav.cloud.deal" => self.cloud_favorites_deal(&payload).await,
            "cloudFavorites.create" | "fav.cloud.create" => {
                self.cloud_favorites_create(&payload).await
            }
            "cloudFavorites.edit" | "fav.cloud.edit" => self.cloud_favorites_edit(&payload).await,
            "cloudFavorites.delete" | "fav.cloud.delete" => {
                self.cloud_favorites_delete(&payload).await
            }
            "cloudFavorites.subscribe" | "fav.cloud.subscribe" => {
                self.cloud_favorites_subscribe(&payload).await
            }
            "cloudFavorites.unsubscribe" | "fav.cloud.unsubscribe" => {
                self.cloud_favorites_unsubscribe(&payload).await
            }
            "cloudFavorites.cleanInvalid" | "fav.cloud.cleanInvalid" => {
                self.cloud_favorites_clean_invalid(&payload).await
            }
            "cloudFavorites.moveResources" | "fav.cloud.moveResources" => {
                self.cloud_favorites_move_resources(&payload).await
            }
            "cloudFavorites.copyResources" | "fav.cloud.copyResources" => {
                self.cloud_favorites_copy_resources(&payload).await
            }
            "subtitles.list" | "subtitle.tracks" => self.subtitles_list(&payload).await,
            "subtitles.fetch" | "subtitle.fetch" => self.subtitles_fetch(&payload).await,
            "subtitles.local.get" => self.subtitles_local_get(&payload),
            "subtitles.local.save" => self.subtitles_local_save(&payload),
            "subtitles.local.remove" => self.subtitles_local_remove(&payload),
            "bookmarks.list" => self.bookmarks_list(&payload),
            "bookmarks.save" => self.bookmarks_save(&payload),
            "bookmarks.remove" | "bookmarks.delete" => self.bookmarks_remove(&payload),
            "comments.delete" => self.comments_delete(&payload).await,
            "comments.emotePanel" => self.comments_emote_panel(&payload).await,
            "following.feed" | "feed.following" => self.following_feed(&payload).await,
            "following.portal" | "feed.followingUps" => self.following_portal().await,
            "dynamic.like" => self.dynamic_like(&payload).await,
            "dynamic.detail" => self.dynamic_detail(&payload).await,
            "messages.unread" => self.messages_unread().await,
            "messages.reply" => self.messages_reply(&payload).await,
            "messages.at" => self.messages_at(&payload).await,
            "messages.like" => self.messages_like(&payload).await,
            "messages.system" => self.messages_system(&payload).await,
            "messages.readSystem" => self.messages_read_system(&payload).await,
            "blocklist.get" => self.blocklist_get(),
            "blocklist.addKeyword" => self.blocklist_add_keyword(&payload),
            "blocklist.removeKeyword" => self.blocklist_remove_keyword(&payload),
            "blocklist.addUp" => self.blocklist_add_up(&payload),
            "blocklist.removeUp" => self.blocklist_remove_up(&payload),
            "watchLater.list" | "toview.list" => self.watch_later_list().await,
            "watchLater.add" | "toview.add" => self.watch_later_add(&payload).await,
            "watchLater.remove" | "toview.remove" => self.watch_later_remove(&payload).await,
            "watchLater.clearViewed" | "toview.clearWatched" => {
                self.watch_later_clear_viewed().await
            }
            "watchLater.clearAll" | "toview.clearAll" => self.watch_later_clear_all().await,
            "history.cloudList" | "history.cloud.list" => self.history_cloud_list(&payload).await,
            "history.cloudSearch" | "history.cloud.search" => {
                self.history_cloud_search(&payload).await
            }
            "history.cloudRemove" | "history.cloud.remove" => {
                self.history_cloud_remove(&payload).await
            }
            "history.cloudClear" | "history.cloud.clear" => self.history_cloud_clear().await,
            "history.cloudShadowGet" | "history.cloud.shadowGet" => {
                self.history_cloud_shadow_get().await
            }
            "history.cloudShadowSet" | "history.cloud.shadowSet" => {
                self.history_cloud_shadow_set(&payload).await
            }
            "history.list" => self.history_list(),
            "history.upsert" => self.history_upsert(&payload),
            "history.remove" => self.history_remove(&payload),
            "history.clear" => self.history_clear(),
            "favorite.createFolder" => self.create_folder(&payload),
            "favorite.addVideo" => self.favorite_video(&payload, true).await,
            "favorite.removeVideo" => self.favorite_video(&payload, false).await,
            "favorite.renameNode" => self.rename_folder(&payload),
            "favorite.deleteNode" => self.delete_folder(&payload),
            "library.exportJson" => self.library_export_json(),
            "library.exportM3u8" => self.library_export_m3u8(&payload),
            "library.importJson" => self.library_import_json(&payload),
            "queue.getSaved" => self.queue_get_saved(),
            "queue.save" => self.queue_save(&payload),
            "queue.clearSaved" => self.queue_clear_saved(),
            "audioScenes.list" => self.audio_scenes_list(),
            "audioScenes.save" => self.audio_scenes_save(&payload),
            "audioScenes.remove" => self.audio_scenes_remove(&payload),
            "diagnostics.summary" => self.diagnostics_summary().await,
            "settings.update" => self.update_settings(&payload),
            "cache.clear" => self.clear_cache(),
            _ => Err(HostError::MethodNotFound),
        }
    }

    fn raw_snapshot(&self) -> Result<Value, HostError> {
        let stored = self
            .store
            .lock()
            .unwrap()
            .read_all_state()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let state = self.state.lock().unwrap();
        let cached=state.videos.iter().map(|(id,detail)|json!({"id":id,"summary":{"videoId":detail.summary.bvid,"title":detail.summary.title,"creator":detail.summary.creator,"durationMs":detail.summary.duration_ms,"playCount":detail.summary.play_count,"coverUrl":detail.summary.cover_url},"description":detail.description,"parts":detail.parts.iter().map(|part|json!({"id":part.cid,"page":part.page,"title":part.title,"durationMs":part.duration_ms})).collect::<Vec<_>>()})).collect::<Vec<_>>();
        Ok(
            json!({"stored":stored,"environment":{"platform":self.config.platform,"dataDirectory":self.config.data_dir},"volatile":{"conditions":state.conditions,"qrLoginKey":state.qr_key,"cachedVideos":cached}}),
        )
    }
    fn bootstrap(&self) -> Result<Value, HostError> {
        let mut snapshot = self.core_snapshot()?;
        snapshot["storage"] = self.storage_usage()?;
        Ok(snapshot)
    }
    fn core_snapshot(&self) -> Result<Value, HostError> {
        let store = self.store.lock().expect("storage lock poisoned");
        let favorites = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let settings = store
            .load_settings()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let favorite_videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?
            .iter()
            .map(|video| self.favorite_video_dto(video))
            .collect::<Result<Vec<_>, _>>()?;
        let state = self.state.lock().expect("state lock poisoned");
        Ok(json!({
            "platform": self.config.platform,
            "auth": auth_dto(state.auth.as_ref(), state.qr_key.is_some()),
            "favorites": favorite_dto(favorites.root()),
            "favoriteVideos": favorite_videos,
            "settings": settings_dto(&settings),
            "player": Value::Null,
            "revision": state.revision.to_string(),
        }))
    }

    fn storage_usage(&self) -> Result<Value, HostError> {
        let bytes = self
            .cache
            .size_bytes()
            .map_err(|e| HostError::Storage(e.to_string()))?
            .saturating_add(self.image_cache.size_bytes().unwrap_or(0));
        Ok(json!({"mediaCacheBytes":bytes,"totalBytes":bytes}))
    }
    async fn start_login(&self) -> Result<Value, HostError> {
        let login = self.source.start_login().await?;
        let code = QrCode::new(login.url.as_bytes())
            .map_err(|error| HostError::Media(error.to_string()))?;
        let svg = code.render::<svg::Color>().min_dimensions(320, 320).build();
        let url = self
            .gateway
            .register_bytes(svg.into_bytes(), "image/svg+xml")
            .map_err(|error| HostError::Media(error.to_string()))?;
        let mut state = self.state.lock().expect("state lock poisoned");
        state.qr_key = Some(login.key);
        bump(&mut state);
        Ok(json!({ "qrResourceId": url, "expiresAtMs": now_ms() + 180_000 }))
    }

    async fn poll_login(&self) -> Result<Value, HostError> {
        let key = self
            .state
            .lock()
            .expect("state lock poisoned")
            .qr_key
            .clone()
            .ok_or(HostError::LoginNotStarted)?;
        let login = self.source.poll_login(&key).await?;
        match login {
            LoginState::Waiting | LoginState::Scanned => Ok(auth_dto(None, true)),
            LoginState::Expired => {
                let mut state = self.state.lock().unwrap();
                state.qr_key = None;
                bump(&mut state);
                Ok(json!({"status":"expired","user":null}))
            }
            LoginState::Authenticated(mut user) => {
                user.avatar_url = self.proxy_image(&user.avatar_url);
                if let Some(session) = self.source.session() {
                    self.store
                        .lock()
                        .unwrap()
                        .save_session(&session)
                        .map_err(|error| HostError::Storage(error.to_string()))?;
                }
                let mut state = self.state.lock().unwrap();
                state.auth = Some(user);
                self.session_health.replaced();
                state.qr_key = None;
                bump(&mut state);
                Ok(auth_dto(state.auth.as_ref(), false))
            }
        }
    }

    fn logout(&self) -> Result<Value, HostError> {
        self.source.logout();
        self.store
            .lock()
            .expect("storage lock poisoned")
            .clear_session()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut state = self.state.lock().expect("state lock poisoned");
        state.auth = None;
        self.session_health.replaced();
        state.qr_key = None;
        bump(&mut state);
        Ok(auth_dto(None, false))
    }

    fn proxy_image(&self, url: &str) -> String {
        let normalized = normalize_image_url(url.to_owned());
        if normalized.is_empty() {
            return String::new();
        }
        self.gateway
            .register_remote(&normalized, "image/jpeg", self.source.session().as_deref())
            .unwrap_or_default()
    }

    fn proxy_opt_image(&self, url: Option<&str>) -> Option<String> {
        url.map(|u| self.proxy_image(u)).filter(|u| !u.is_empty())
    }

    fn remember_summaries(&self, items: &[VideoSummary]) {
        let mut state = self.state.lock().expect("state lock poisoned");
        if state.video_summaries.len() > 2048 {
            state.video_summaries.clear();
        }
        if state.video_aids.len() > 2048 {
            state.video_aids.clear();
        }
        if state.cover_urls.len() > 2048 {
            state.cover_urls.clear();
        }
        for item in items {
            if !item.bvid.is_empty() {
                state
                    .video_summaries
                    .insert(item.bvid.clone(), item.clone());
            }
            if let Some(aid) = item.aid {
                state.video_aids.insert(item.bvid.clone(), aid);
            }
            if !item.cover_url.is_empty() {
                state
                    .cover_urls
                    .insert(item.bvid.clone(), item.cover_url.clone());
            }
        }
    }

    fn remember_detail(&self, video_id: &str, detail: VideoDetail) {
        let mut state = self.state.lock().expect("state lock poisoned");
        if state.video_summaries.len() > 2048 {
            state.video_summaries.clear();
        }
        state
            .video_summaries
            .insert(video_id.to_owned(), detail.summary.clone());
        if !detail.summary.bvid.is_empty() {
            state
                .video_summaries
                .insert(detail.summary.bvid.clone(), detail.summary.clone());
        }
        if let Some(aid) = detail.aid.or(detail.summary.aid) {
            state.video_aids.insert(video_id.to_owned(), aid);
            state.video_aids.insert(detail.summary.bvid.clone(), aid);
        }
        if !detail.summary.cover_url.is_empty() {
            state
                .cover_urls
                .insert(video_id.to_owned(), detail.summary.cover_url.clone());
            state.cover_urls.insert(
                detail.summary.bvid.clone(),
                detail.summary.cover_url.clone(),
            );
        }
        if let Some(season) = detail.season.as_ref() {
            for section in &season.sections {
                for ep in &section.episodes {
                    if !ep.bvid.is_empty() {
                        if ep.aid > 0 {
                            state.video_aids.insert(ep.bvid.clone(), ep.aid);
                        }
                        if !ep.cover_url.is_empty() {
                            state
                                .cover_urls
                                .insert(ep.bvid.clone(), ep.cover_url.clone());
                        }
                    }
                }
            }
        }
        if !detail.summary.bvid.is_empty() && detail.summary.bvid != video_id {
            state
                .videos
                .insert(detail.summary.bvid.clone(), detail.clone());
        }
        state.videos.insert(video_id.to_owned(), detail);
    }

    async fn resolve_aid(&self, payload: &Value) -> Result<u64, HostError> {
        if let Some(aid) = optional_u64_field(payload, "aid").filter(|&value| value > 0) {
            return Ok(aid);
        }
        let video_id = payload
            .get("videoId")
            .or_else(|| payload.get("bvid"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or(HostError::InvalidPayload)?;
        {
            let state = self.state.lock().expect("state lock poisoned");
            if let Some(aid) = state
                .videos
                .get(video_id)
                .and_then(|detail| detail.aid.or(detail.summary.aid))
                .or_else(|| state.video_aids.get(video_id).copied())
                && aid > 0
            {
                return Ok(aid);
            }
        }
        let detail = self.source.detail(video_id).await?;
        let aid = detail.aid.or(detail.summary.aid);
        self.remember_detail(video_id, detail);
        aid.filter(|&value| value > 0)
            .ok_or(HostError::VideoNotLoaded)
    }

    async fn search(&self, payload: &Value) -> Result<Value, HostError> {
        let query = string_field(payload, "query")?;
        if query.trim().is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let cursor = payload.get("cursor").and_then(Value::as_str).unwrap_or("");
        let page = if !cursor.is_empty() {
            cursor_page(cursor)
        } else {
            optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32
        };
        let order = payload
            .get("order")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let duration = optional_u64_field(payload, "duration")
            .filter(|&value| value <= 4)
            .map(|value| value as u8);
        let tid = optional_u64_field(payload, "tid").and_then(|value| u32::try_from(value).ok());
        let pubtime_range = payload
            .get("pubtimeRange")
            .or_else(|| payload.get("pubtime_range"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let result = self
            .source
            .search_filtered_with_pubtime(query, page, order, duration, tid, pubtime_range)
            .await?;
        self.remember_summaries(&result.items);
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        let next = if result.has_more {
            format!("page-{}", page + 1)
        } else {
            String::new()
        };
        Ok(json!({ "items": items, "nextCursor": next, "total": result.total }))
    }

    async fn search_users(&self, payload: &Value) -> Result<Value, HostError> {
        let query = string_field(payload, "query")?;
        if query.trim().is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let cursor = payload.get("cursor").and_then(Value::as_str).unwrap_or("");
        let page = if !cursor.is_empty() {
            cursor_page(cursor)
        } else {
            optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32
        };
        let order = payload
            .get("order")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let user_type = optional_u64_field(payload, "userType")
            .or_else(|| optional_u64_field(payload, "user_type"))
            .filter(|&value| value <= 3)
            .map(|value| value as u8);
        let result = self
            .source
            .search_users_filtered(query, page, order, user_type)
            .await?;
        let items: Vec<Value> = result
            .items
            .into_iter()
            .map(|user| {
                let avatar = self.proxy_image(&user.avatar_url);
                json!({
                    "mid": user.mid,
                    "name": user.name,
                    "avatarResourceId": avatar,
                    "sign": user.sign,
                    "fans": user.fans,
                    "videos": user.videos,
                    "level": user.level,
                    "officialDesc": user.official_desc,
                    "isLive": user.is_live,
                    "isFollowing": user.is_following,
                })
            })
            .collect();
        let next_cursor = if result.has_more {
            format!("page-{}", result.page + 1)
        } else {
            String::new()
        };
        Ok(json!({
            "items": items,
            "page": result.page,
            "total": result.total,
            "nextCursor": next_cursor,
            "hasMore": result.has_more,
        }))
    }

    async fn resolve_cloud_mid(&self, payload: &Value) -> Result<String, HostError> {
        if let Some(mid) = optional_string_or_u64(payload, "mid") {
            return Ok(mid);
        }
        if let Some(auth_mid) = self
            .state
            .lock()
            .expect("state lock poisoned")
            .auth
            .as_ref()
            .map(|user| user.id.clone())
            .filter(|id| !id.trim().is_empty())
        {
            return Ok(auth_mid);
        }
        if self.source.session().is_some() {
            if let Some(mut user) = self.source.current_user().await? {
                let mid = user.id.clone();
                user.avatar_url = self.proxy_image(&user.avatar_url);
                self.state.lock().expect("state lock poisoned").auth = Some(user);
                if !mid.trim().is_empty() {
                    return Ok(mid);
                }
            }
        }
        Err(HostError::Source(SourceError::NotAuthenticated))
    }

    fn cloud_folder_dto(
        &self,
        folder: miaobb_native_core::domain::catalog::CloudFavoriteFolder,
    ) -> Value {
        let cover = self.proxy_opt_image(folder.cover_url.as_deref());
        json!({
            "id": folder.id,
            "fid": folder.fid,
            "mid": folder.mid,
            "title": folder.title,
            "intro": folder.intro,
            "coverResourceId": cover,
            "mediaCount": folder.media_count,
            "attr": folder.attr,
            "isPrivate": folder.is_private,
            "isDefault": folder.is_default,
            "favState": folder.fav_state,
            "ownership": folder.ownership,
            "ownerName": folder.owner_name,
        })
    }

    async fn pgc_follow(&self, payload: &Value) -> Result<Value, HostError> {
        let season_id = optional_u64_field(payload, "seasonId")
            .or_else(|| optional_u64_field(payload, "season_id"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let follow = payload
            .get("follow")
            .and_then(Value::as_bool)
            .ok_or(HostError::InvalidPayload)?;
        let following = self.source.pgc_follow(season_id, follow).await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            for detail in state.videos.values_mut() {
                if let Some(pgc) = detail.pgc.as_mut()
                    && pgc.season_id == season_id
                {
                    pgc.following = following;
                    if !following {
                        pgc.follow_status = None;
                    } else if pgc.follow_status.is_none() {
                        pgc.follow_status = Some(2);
                    }
                    if let Some(relation) = detail.relation.as_mut() {
                        relation.following = following;
                    }
                }
            }
        }
        Ok(json!({
            "seasonId": season_id,
            "following": following,
        }))
    }

    async fn pgc_follow_list(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = self.resolve_cloud_mid(payload).await?;
        let follow_type = optional_u64_field(payload, "followType")
            .or_else(|| optional_u64_field(payload, "type"))
            .unwrap_or(1);
        if !matches!(follow_type, 1 | 2) {
            return Err(HostError::InvalidInput(
                "followType 仅支持 1（追番）或 2（追剧）".into(),
            ));
        }
        let follow_status = optional_u64_field(payload, "followStatus")
            .or_else(|| optional_u64_field(payload, "follow_status"))
            .unwrap_or(0);
        if !matches!(follow_status, 0..=3) {
            return Err(HostError::InvalidInput(
                "followStatus 仅支持 0（全部）、1（想看）、2（在看）或 3（看过）".into(),
            ));
        }
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(15)
            .clamp(1, 30) as u32;
        let result = self
            .source
            .pgc_follow_list_filtered(
                &mid,
                follow_type as u8,
                follow_status as u8,
                page,
                page_size,
            )
            .await?;
        let items: Vec<Value> = result
            .items
            .into_iter()
            .map(|item| {
                let cover = self.proxy_image(&item.cover_url);
                json!({
                    "seasonId": item.season_id,
                    "mediaId": item.media_id,
                    "title": item.title,
                    "coverResourceId": cover,
                    "seasonType": item.season_type,
                    "seasonTypeName": item.season_type_name,
                    "areas": item.areas,
                    "badge": item.badge,
                    "isFinish": item.is_finish,
                    "totalCount": item.total_count,
                    "indexShow": item.index_show,
                    "progress": item.progress,
                    "firstEpId": item.first_ep_id,
                    "followStatus": item.follow_status,
                })
            })
            .collect();
        Ok(json!({
            "followType": result.follow_type,
            "followStatus": result.follow_status,
            "items": items,
            "page": result.page,
            "pageSize": result.page_size,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    async fn pgc_follow_status_update(&self, payload: &Value) -> Result<Value, HostError> {
        let season_id = optional_u64_field(payload, "seasonId")
            .or_else(|| optional_u64_field(payload, "season_id"))
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let status = optional_u64_field(payload, "status").ok_or(HostError::InvalidPayload)?;
        if !matches!(status, 1 | 2 | 3) {
            return Err(HostError::InvalidInput(
                "追番状态仅支持 1（想看）、2（在看）或 3（看过）".into(),
            ));
        }
        let updated = self
            .source
            .pgc_follow_status_update(season_id, status as u8)
            .await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            for detail in state.videos.values_mut() {
                if let Some(pgc) = detail.pgc.as_mut()
                    && pgc.season_id == season_id
                {
                    pgc.following = true;
                    pgc.follow_status = Some(updated);
                }
            }
        }
        Ok(json!({
            "seasonId": season_id,
            "status": updated,
        }))
    }

    async fn pgc_timeline(&self, payload: &Value) -> Result<Value, HostError> {
        let timeline_type = optional_u64_field(payload, "timelineType")
            .or_else(|| optional_u64_field(payload, "types"))
            .or_else(|| optional_u64_field(payload, "type"))
            .unwrap_or(1);
        if !matches!(timeline_type, 1 | 4) {
            return Err(HostError::InvalidInput(
                "timelineType 仅支持 1（番剧）或 4（国创）".into(),
            ));
        }
        let before = optional_u64_field(payload, "before").unwrap_or(6).min(6) as u8;
        let after = optional_u64_field(payload, "after").unwrap_or(6).min(6) as u8;
        let force_refresh = payload
            .get("forceRefresh")
            .or_else(|| payload.get("force_refresh"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let result = self
            .source
            .pgc_timeline(timeline_type as u8, before, after, force_refresh)
            .await?;
        let days: Vec<Value> = result
            .days
            .into_iter()
            .map(|day| {
                let episodes: Vec<Value> = day
                    .episodes
                    .into_iter()
                    .map(|ep| {
                        let cover = self.proxy_image(&ep.cover_url);
                        json!({
                            "seasonId": ep.season_id,
                            "epId": ep.ep_id,
                            "title": ep.title,
                            "coverUrl": cover,
                            "coverResourceId": cover,
                            "pubTime": ep.pub_time,
                            "pubTs": ep.pub_ts,
                            "pubIndex": ep.pub_index,
                            "published": ep.published,
                            "delayed": ep.delayed,
                            "delayIndex": ep.delay_index,
                            "delayReason": ep.delay_reason,
                            "follows": ep.follows,
                        })
                    })
                    .collect();
                json!({
                    "date": day.date,
                    "dateTs": day.date_ts,
                    "dayOfWeek": day.day_of_week,
                    "isToday": day.is_today,
                    "episodes": episodes,
                })
            })
            .collect();
        Ok(json!({
            "timelineType": result.timeline_type,
            "days": days,
        }))
    }

    async fn relation_tags(&self) -> Result<Value, HostError> {
        let items = self.source.relation_tags().await?;
        Ok(json!({ "items": items }))
    }

    async fn relation_tag_members(&self, payload: &Value) -> Result<Value, HostError> {
        let tag_id = optional_i64_field(payload, "tagId")
            .or_else(|| optional_i64_field(payload, "tag_id"))
            .ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 50) as u32;
        let result = self
            .source
            .relation_tag_members(tag_id, page, page_size)
            .await?;
        Ok(self.space_relations_page_dto(result))
    }

    async fn relation_user_tags(&self, payload: &Value) -> Result<Value, HostError> {
        let fid = optional_string_or_u64(payload, "fid")
            .or_else(|| optional_string_or_u64(payload, "mid"))
            .ok_or(HostError::InvalidPayload)?;
        let tag_ids = self.source.relation_user_tags(&fid).await?;
        Ok(json!({
            "fid": fid,
            "tagIds": tag_ids,
        }))
    }

    async fn relation_set_user_tags(&self, payload: &Value) -> Result<Value, HostError> {
        let fid = optional_string_or_u64(payload, "fid")
            .or_else(|| optional_string_or_u64(payload, "mid"))
            .ok_or(HostError::InvalidPayload)?;
        let raw_tags = payload
            .get("tagIds")
            .or_else(|| payload.get("tag_ids"))
            .and_then(Value::as_array)
            .ok_or(HostError::InvalidPayload)?;
        let mut tag_ids: Vec<i64> = Vec::new();
        for entry in raw_tags {
            if let Some(id) = entry
                .as_i64()
                .or_else(|| entry.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
                && !tag_ids.contains(&id)
            {
                tag_ids.push(id);
            }
        }
        let applied = self.source.relation_set_user_tags(&fid, &tag_ids).await?;
        Ok(json!({
            "fid": fid,
            "tagIds": applied,
        }))
    }

    async fn relation_create_tag(&self, payload: &Value) -> Result<Value, HostError> {
        let name = payload
            .get("name")
            .or_else(|| payload.get("tag"))
            .and_then(Value::as_str)
            .map(str::trim)
            .ok_or(HostError::InvalidPayload)?;
        let len = name.chars().count();
        if len == 0 || len > 16 {
            return Err(HostError::InvalidInput(
                "分组名称需为 1 至 16 个字符".into(),
            ));
        }
        let tag = self.source.relation_create_tag(name).await?;
        Ok(json!(tag))
    }

    async fn relation_rename_tag(&self, payload: &Value) -> Result<Value, HostError> {
        let tag_id = optional_i64_field(payload, "tagId")
            .or_else(|| optional_i64_field(payload, "tag_id"))
            .ok_or(HostError::InvalidPayload)?;
        if tag_id <= 0 {
            return Err(HostError::InvalidInput("系统分组不可重命名".into()));
        }
        let name = payload
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .ok_or(HostError::InvalidPayload)?;
        let len = name.chars().count();
        if len == 0 || len > 16 {
            return Err(HostError::InvalidInput(
                "分组名称需为 1 至 16 个字符".into(),
            ));
        }
        self.source.relation_rename_tag(tag_id, name).await?;
        Ok(json!({ "updated": true }))
    }

    async fn relation_delete_tag(&self, payload: &Value) -> Result<Value, HostError> {
        let tag_id = optional_i64_field(payload, "tagId")
            .or_else(|| optional_i64_field(payload, "tag_id"))
            .ok_or(HostError::InvalidPayload)?;
        if tag_id <= 0 {
            return Err(HostError::InvalidInput("系统分组不可删除".into()));
        }
        self.source.relation_delete_tag(tag_id).await?;
        Ok(json!({ "deleted": true }))
    }

    async fn search_pgc(&self, payload: &Value) -> Result<Value, HostError> {
        let keyword = payload
            .get("keyword")
            .or_else(|| payload.get("query"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let raw_type = payload
            .get("searchType")
            .or_else(|| payload.get("search_type"))
            .and_then(Value::as_str)
            .unwrap_or("media_bangumi")
            .trim();
        let search_type = match raw_type {
            "media_bangumi" | "bangumi" => "media_bangumi",
            "media_ft" | "ft" => "media_ft",
            _ => {
                return Err(HostError::InvalidInput(
                    "searchType 仅支持 media_bangumi 或 media_ft".into(),
                ));
            }
        };
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let result = self.source.search_pgc(keyword, search_type, page).await?;
        let items: Vec<Value> = result
            .items
            .into_iter()
            .map(|item| {
                let cover = self.proxy_image(&item.cover_url);
                json!({
                    "seasonId": item.season_id,
                    "mediaId": item.media_id,
                    "title": item.title,
                    "orgTitle": item.org_title,
                    "coverResourceId": cover,
                    "seasonType": item.season_type,
                    "seasonTypeName": item.season_type_name,
                    "areas": item.areas,
                    "styles": item.styles,
                    "pubtime": item.pubtime,
                    "indexShow": item.index_show,
                    "epCount": item.ep_count,
                    "score": item.score,
                    "scoreUsers": item.score_users,
                    "desc": item.desc,
                    "badge": item.badge,
                })
            })
            .collect();
        Ok(json!({
            "searchType": result.search_type,
            "items": items,
            "page": result.page,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    async fn resolve_short_link(&self, payload: &Value) -> Result<Value, HostError> {
        let url = string_field(payload, "url")?.trim();
        let resolved = self.source.resolve_short_link(url).await?;
        serde_json::to_value(resolved).map_err(HostError::InvalidRequest)
    }

    async fn cloud_favorites_folders(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = self.resolve_cloud_mid(payload).await?;
        let rid = if let Some(explicit) = optional_u64_field(payload, "rid")
            .or_else(|| optional_u64_field(payload, "aid"))
            .filter(|&value| value > 0)
        {
            Some(explicit)
        } else if payload
            .get("videoId")
            .or_else(|| payload.get("bvid"))
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|id| !id.is_empty())
        {
            Some(self.resolve_aid(payload).await?)
        } else {
            None
        };
        let folders = self.source.cloud_favorite_folders(&mid, rid).await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            if state.cloud_folder_meta.len() > 512 {
                state.cloud_folder_meta.clear();
            }
            for folder in &folders {
                state
                    .cloud_folder_meta
                    .insert(folder.id, (folder.ownership.clone(), folder.is_default));
            }
        }
        let dtos: Vec<Value> = folders
            .into_iter()
            .map(|folder| self.cloud_folder_dto(folder))
            .collect();
        Ok(json!({ "mid": mid, "folders": dtos }))
    }

    async fn cloud_favorites_create(&self, payload: &Value) -> Result<Value, HostError> {
        let title = string_field(payload, "title")?.trim();
        let intro = payload.get("intro").and_then(Value::as_str);
        validate_cloud_folder_input(title, intro)?;
        let is_private = payload
            .get("isPrivate")
            .or_else(|| payload.get("is_private"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let folder = self
            .source
            .cloud_favorite_create(title, intro, is_private)
            .await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            state
                .cloud_folder_meta
                .insert(folder.id, (folder.ownership.clone(), folder.is_default));
            bump(&mut state);
        }
        Ok(json!({ "folder": self.cloud_folder_dto(folder) }))
    }

    async fn cloud_favorites_edit(&self, payload: &Value) -> Result<Value, HostError> {
        let folder_id = optional_u64_field(payload, "folderId")
            .or_else(|| optional_u64_field(payload, "mediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let payload_ownership = payload.get("ownership").and_then(Value::as_str);
        let cached_meta = self
            .state
            .lock()
            .expect("state lock poisoned")
            .cloud_folder_meta
            .get(&folder_id)
            .cloned();
        if payload_ownership == Some("collected")
            || cached_meta
                .as_ref()
                .is_some_and(|(ownership, _)| ownership == "collected")
        {
            return Err(HostError::InvalidInput(
                "订阅的他人收藏夹仅支持只读浏览".into(),
            ));
        }
        let title = string_field(payload, "title")?.trim();
        let intro = payload.get("intro").and_then(Value::as_str);
        validate_cloud_folder_input(title, intro)?;
        let is_private = payload
            .get("isPrivate")
            .or_else(|| payload.get("is_private"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut folder = self
            .source
            .cloud_favorite_edit(folder_id, title, intro, is_private)
            .await?;
        let known_default = payload
            .get("isDefault")
            .or_else(|| payload.get("is_default"))
            .and_then(Value::as_bool)
            .or_else(|| cached_meta.map(|(_, is_def)| is_def));
        if let Some(is_def) = known_default {
            folder.is_default = is_def;
        }
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            state
                .cloud_folder_meta
                .insert(folder.id, (folder.ownership.clone(), folder.is_default));
            bump(&mut state);
        }
        Ok(json!({ "folder": self.cloud_folder_dto(folder) }))
    }

    async fn cloud_favorites_delete(&self, payload: &Value) -> Result<Value, HostError> {
        let folder_id = optional_u64_field(payload, "folderId")
            .or_else(|| optional_u64_field(payload, "mediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let payload_ownership = payload.get("ownership").and_then(Value::as_str);
        let payload_is_default = payload
            .get("isDefault")
            .or_else(|| payload.get("is_default"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let cached_meta = self
            .state
            .lock()
            .expect("state lock poisoned")
            .cloud_folder_meta
            .get(&folder_id)
            .cloned();
        if payload_ownership == Some("collected")
            || cached_meta
                .as_ref()
                .is_some_and(|(ownership, _)| ownership == "collected")
        {
            return Err(HostError::InvalidInput(
                "订阅的他人收藏夹仅支持只读浏览".into(),
            ));
        }
        if payload_is_default || cached_meta.as_ref().is_some_and(|(_, is_def)| *is_def) {
            return Err(HostError::InvalidInput("默认收藏夹不可删除".into()));
        }
        self.source.cloud_favorite_delete(folder_id).await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            state.cloud_folder_meta.remove(&folder_id);
            bump(&mut state);
        }
        Ok(json!({
            "deleted": true,
            "folderId": folder_id,
        }))
    }

    async fn cloud_favorites_resources(&self, payload: &Value) -> Result<Value, HostError> {
        let folder_id = optional_u64_field(payload, "folderId")
            .or_else(|| optional_u64_field(payload, "mediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 20) as u32;
        let keyword = payload.get("keyword").and_then(Value::as_str);
        let order = payload
            .get("order")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let result = self
            .source
            .cloud_favorite_resources_with_order(folder_id, page, page_size, keyword, order)
            .await?;
        let valid_summaries: Vec<VideoSummary> = result
            .items
            .iter()
            .filter(|item| !item.invalid && !item.summary.bvid.is_empty())
            .map(|item| item.summary.clone())
            .collect();
        self.remember_summaries(&valid_summaries);
        let cover = self.proxy_opt_image(result.cover_url.as_deref());
        let items = result
            .items
            .iter()
            .map(|item| {
                let mut dto = self.video_summary_dto(&item.summary)?;
                let obj = dto.as_object_mut().expect("summary is an object");
                obj.insert("invalid".into(), json!(item.invalid));
                obj.insert("favTime".into(), json!(item.fav_time));
                Ok(dto)
            })
            .collect::<Result<Vec<Value>, HostError>>()?;
        Ok(json!({
            "folderId": result.folder_id,
            "title": result.title,
            "intro": result.intro,
            "coverResourceId": cover,
            "mediaCount": result.media_count,
            "isSubscribed": result.is_subscribed,
            "items": items,
            "page": result.page,
            "pageSize": result.page_size,
            "hasMore": result.has_more,
        }))
    }

    async fn cloud_favorites_subscribe(&self, payload: &Value) -> Result<Value, HostError> {
        let folder_id = optional_u64_field(payload, "folderId")
            .or_else(|| optional_u64_field(payload, "mediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        self.source.cloud_favorite_subscribe(folder_id).await?;
        Ok(json!({ "subscribed": true }))
    }

    async fn cloud_favorites_unsubscribe(&self, payload: &Value) -> Result<Value, HostError> {
        let folder_id = optional_u64_field(payload, "folderId")
            .or_else(|| optional_u64_field(payload, "mediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        self.source.cloud_favorite_unsubscribe(folder_id).await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            state.cloud_folder_meta.remove(&folder_id);
        }
        Ok(json!({ "unsubscribed": true }))
    }

    fn ensure_not_collected_folder(&self, folder_id: u64, msg: &str) -> Result<(), HostError> {
        let is_collected = self
            .state
            .lock()
            .expect("state lock poisoned")
            .cloud_folder_meta
            .get(&folder_id)
            .is_some_and(|(ownership, _)| ownership == "collected");
        if is_collected {
            return Err(HostError::InvalidInput(msg.to_owned()));
        }
        Ok(())
    }

    async fn cloud_favorites_clean_invalid(&self, payload: &Value) -> Result<Value, HostError> {
        let folder_id = optional_u64_field(payload, "folderId")
            .or_else(|| optional_u64_field(payload, "mediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        self.ensure_not_collected_folder(folder_id, "订阅的他人收藏夹不支持清理失效视频")?;
        self.source.cloud_favorite_clean_invalid(folder_id).await?;
        Ok(json!({ "cleaned": true }))
    }

    fn parse_transfer_args(&self, payload: &Value) -> Result<(u64, u64, Vec<u64>), HostError> {
        let src_folder_id = optional_u64_field(payload, "srcFolderId")
            .or_else(|| optional_u64_field(payload, "srcMediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let target_folder_id = optional_u64_field(payload, "targetFolderId")
            .or_else(|| optional_u64_field(payload, "tarMediaId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        if src_folder_id == target_folder_id {
            return Err(HostError::InvalidInput(
                "源收藏夹与目标收藏夹不能相同".into(),
            ));
        }
        self.ensure_not_collected_folder(src_folder_id, "订阅的他人收藏夹仅支持只读浏览")?;
        self.ensure_not_collected_folder(target_folder_id, "不能将视频写入订阅的他人收藏夹")?;
        let raw_aids = payload
            .get("aids")
            .and_then(Value::as_array)
            .ok_or(HostError::InvalidPayload)?;
        let mut seen = HashSet::new();
        let mut aids = Vec::new();
        for entry in raw_aids {
            let aid = entry
                .as_u64()
                .or_else(|| entry.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                .unwrap_or(0);
            if aid > 0 && seen.insert(aid) {
                aids.push(aid);
            }
        }
        if aids.is_empty() || aids.len() > 50 {
            return Err(HostError::InvalidInput("请选择 1 至 50 个有效视频".into()));
        }
        Ok((src_folder_id, target_folder_id, aids))
    }

    async fn cloud_favorites_move_resources(&self, payload: &Value) -> Result<Value, HostError> {
        let (src_folder_id, target_folder_id, aids) = self.parse_transfer_args(payload)?;
        self.source
            .cloud_favorite_move_resources(src_folder_id, target_folder_id, &aids)
            .await?;
        Ok(json!({ "moved": true }))
    }

    async fn cloud_favorites_copy_resources(&self, payload: &Value) -> Result<Value, HostError> {
        let (src_folder_id, target_folder_id, aids) = self.parse_transfer_args(payload)?;
        self.source
            .cloud_favorite_copy_resources(src_folder_id, target_folder_id, &aids)
            .await?;
        Ok(json!({ "copied": true }))
    }

    async fn space_favorites(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 20) as u32;
        let result = self
            .source
            .space_favorite_folders(&mid, page, page_size)
            .await?;
        let items: Vec<Value> = result
            .items
            .into_iter()
            .map(|folder| self.cloud_folder_dto(folder))
            .collect();
        Ok(json!({
            "items": items,
            "page": result.page,
            "total": result.total,
            "hasMore": result.has_more,
            "privacyHidden": result.privacy_hidden,
        }))
    }

    async fn space_coined_videos(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let result = self.source.space_coined_videos(&mid).await?;
        self.remember_summaries(&result.items);
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({
            "mid": result.mid,
            "items": items,
            "privacyHidden": result.privacy_hidden,
        }))
    }

    async fn space_liked_videos(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let result = self.source.space_liked_videos(&mid).await?;
        self.remember_summaries(&result.items);
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({
            "mid": result.mid,
            "items": items,
            "privacyHidden": result.privacy_hidden,
        }))
    }

    async fn cloud_favorites_deal(&self, payload: &Value) -> Result<Value, HostError> {
        let aid = if let Some(rid) = optional_u64_field(payload, "rid").filter(|&v| v > 0) {
            rid
        } else {
            self.resolve_aid(payload).await?
        };
        let add_ids = parse_u64_array(payload, "addFolderIds");
        let del_ids = parse_u64_array(payload, "delFolderIds");
        let result = self
            .source
            .cloud_favorite_deal(aid, &add_ids, &del_ids)
            .await?;
        if let Some(vid) = payload
            .get("videoId")
            .or_else(|| payload.get("bvid"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            if let Some(detail) = state.videos.get_mut(vid) {
                let relation = detail.relation.get_or_insert_with(Default::default);
                if result.favorited {
                    relation.favorited = true;
                }
            }
        }
        Ok(json!({
            "aid": result.aid,
            "addedFolderIds": result.added_folder_ids,
            "removedFolderIds": result.removed_folder_ids,
            "favorited": result.favorited,
            "prompt": result.prompt,
        }))
    }

    async fn danmaku_send(&self, payload: &Value) -> Result<Value, HostError> {
        let cid = optional_u64_field(payload, "cid")
            .or_else(|| optional_u64_field(payload, "partId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let raw_text = string_field(payload, "text")?;
        let trimmed = raw_text.trim();
        let char_len = trimmed.chars().count();
        if char_len == 0 || char_len > 100 {
            return Err(HostError::Source(SourceError::Bilibili(
                BilibiliError::Api {
                    code: 36701,
                    message: "弹幕长度必须在 1 到 100 字之间".into(),
                },
            )));
        }
        let time_ms = optional_u64_or_f64_field(payload, "timeMs").unwrap_or(0);
        let color = parse_danmaku_color(payload.get("color"));
        let mode = optional_u64_field(payload, "mode")
            .map(|value| value as u8)
            .filter(|mode| matches!(mode, 1 | 4 | 5))
            .unwrap_or(1);
        let font_size = optional_u64_field(payload, "fontSize")
            .filter(|&value| value > 0)
            .map(|value| value as u16)
            .unwrap_or(25);
        let bvid = payload
            .get("bvid")
            .or_else(|| payload.get("videoId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let request = DanmakuSendRequest {
            cid,
            bvid,
            text: trimmed.to_owned(),
            time_ms,
            color,
            mode,
            font_size,
        };
        let result = self.source.send_danmaku(&request).await?;
        Ok(json!({
            "cid": result.cid,
            "dmid": result.dmid,
            "item": {
                "id": result.item.id,
                "timeMs": result.item.time_ms,
                "mode": result.item.mode,
                "fontSize": result.item.font_size,
                "color": result.item.color,
                "timestamp": result.item.timestamp,
                "text": result.item.text,
            }
        }))
    }

    fn resolve_player_v2_target<'a>(
        &self,
        payload: &'a Value,
    ) -> Result<(Option<&'a str>, Option<u64>, u64), HostError> {
        let cid = optional_u64_field(payload, "cid")
            .or_else(|| optional_u64_field(payload, "partId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let bvid = payload
            .get("bvid")
            .or_else(|| payload.get("videoId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut aid = optional_u64_field(payload, "aid").filter(|&value| value > 0);
        if aid.is_none()
            && let Some(vid) = bvid
        {
            let state = self.state.lock().expect("state lock poisoned");
            aid = state
                .videos
                .get(vid)
                .and_then(|detail| detail.aid.or(detail.summary.aid))
                .or_else(|| state.video_aids.get(vid).copied());
        }
        if bvid.is_none() && aid.is_none() {
            return Err(HostError::InvalidPayload);
        }
        Ok((bvid, aid, cid))
    }

    fn chapter_dto(&self, chapter: &VideoChapter) -> Value {
        let mut obj = serde_json::Map::new();
        obj.insert("title".into(), json!(chapter.title));
        obj.insert("fromMs".into(), json!(chapter.from_ms));
        obj.insert("toMs".into(), json!(chapter.to_ms));
        if let Some(img_url) = self.proxy_opt_image(chapter.img_url.as_deref()) {
            obj.insert("imgUrl".into(), json!(img_url));
        }
        Value::Object(obj)
    }

    async fn subtitles_list(&self, payload: &Value) -> Result<Value, HostError> {
        let (bvid, aid, cid) = self.resolve_player_v2_target(payload)?;
        let page = self.source.subtitle_tracks(bvid, aid, cid).await?;
        let tracks: Vec<Value> = page
            .tracks
            .into_iter()
            .map(|track| {
                json!({
                    "id": track.id,
                    "lan": track.lan,
                    "lanDoc": track.lan_doc,
                    "isAi": track.is_ai,
                    "subtitleUrl": track.subtitle_url,
                    "url": track.subtitle_url,
                    "aiType": track.ai_type,
                    "aiStatus": track.ai_status,
                })
            })
            .collect();
        let chapters: Vec<Value> = page
            .chapters
            .iter()
            .map(|ch| self.chapter_dto(ch))
            .collect();
        Ok(json!({
            "bvid": page.bvid,
            "cid": page.cid,
            "needLogin": page.need_login,
            "tracks": tracks,
            "chapters": chapters,
        }))
    }

    async fn video_chapters(&self, payload: &Value) -> Result<Value, HostError> {
        let (bvid, aid, cid) = self.resolve_player_v2_target(payload)?;
        let page = self.source.video_chapters(bvid, aid, cid).await?;
        let chapters: Vec<Value> = page
            .chapters
            .iter()
            .map(|ch| self.chapter_dto(ch))
            .collect();
        Ok(json!({
            "cid": page.cid,
            "chapters": chapters,
        }))
    }

    async fn video_cloud_progress(&self, payload: &Value) -> Result<Value, HostError> {
        let bvid = payload
            .get("bvid")
            .or_else(|| payload.get("videoId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut aid = optional_u64_field(payload, "aid").filter(|&value| value > 0);
        let mut cid = optional_u64_field(payload, "cid")
            .or_else(|| optional_u64_field(payload, "partId"))
            .filter(|&value| value > 0);
        if let Some(vid) = bvid
            && (aid.is_none() || cid.is_none())
        {
            let state = self.state.lock().expect("state lock poisoned");
            if aid.is_none() {
                aid = state
                    .videos
                    .get(vid)
                    .and_then(|detail| detail.aid.or(detail.summary.aid))
                    .or_else(|| state.video_aids.get(vid).copied());
            }
            if cid.is_none() {
                cid = state
                    .videos
                    .get(vid)
                    .and_then(|detail| detail.parts.first())
                    .map(|part| part.cid)
                    .filter(|&value| value > 0);
            }
        }
        let Some(cid) = cid else {
            return Ok(json!({ "progress": Value::Null }));
        };
        if bvid.is_none() && aid.is_none() {
            return Err(HostError::InvalidPayload);
        }
        let progress = self.source.video_cloud_progress(bvid, aid, cid).await?;
        Ok(json!({ "progress": progress }))
    }

    async fn video_ai_summary(&self, payload: &Value) -> Result<Value, HostError> {
        let bvid = payload
            .get("bvid")
            .or_else(|| payload.get("videoId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or(HostError::InvalidPayload)?;
        let mut cid = optional_u64_field(payload, "cid")
            .or_else(|| optional_u64_field(payload, "partId"))
            .filter(|&value| value > 0);
        let mut up_mid = optional_string_or_u64(payload, "upMid")
            .or_else(|| optional_string_or_u64(payload, "up_mid"));
        if cid.is_none() || up_mid.is_none() {
            let state = self.state.lock().expect("state lock poisoned");
            if let Some(detail) = state.videos.get(bvid) {
                if cid.is_none() {
                    cid = detail
                        .parts
                        .first()
                        .map(|part| part.cid)
                        .filter(|&value| value > 0);
                }
                if up_mid.is_none() {
                    up_mid = detail
                        .author_id
                        .clone()
                        .or_else(|| detail.summary.author_id.clone());
                }
            }
        }
        let cid = cid.ok_or(HostError::InvalidPayload)?;
        let summary = self
            .source
            .video_ai_summary(bvid, cid, up_mid.as_deref())
            .await?;
        serde_json::to_value(summary)
            .map_err(|err| HostError::InvalidInput(format!("AI 总结序列化失败: {err}")))
    }

    async fn video_videoshot(&self, payload: &Value) -> Result<Value, HostError> {
        let (bvid, aid, cid) = self.resolve_player_v2_target(payload)?;
        let mut shot = self.source.video_videoshot(bvid, aid, cid).await?;
        if shot.available {
            shot.images = shot
                .images
                .into_iter()
                .map(|url| self.proxy_image(&url))
                .filter(|url| !url.is_empty())
                .collect();
            if shot.images.is_empty() {
                shot.available = false;
            }
        } else {
            shot.images.clear();
        }
        Ok(json!(shot))
    }

    async fn video_tags(&self, payload: &Value) -> Result<Value, HostError> {
        let bvid = payload
            .get("bvid")
            .or_else(|| payload.get("videoId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut aid = optional_u64_field(payload, "aid").filter(|&value| value > 0);
        if aid.is_none()
            && let Some(vid) = bvid
        {
            let state = self.state.lock().expect("state lock poisoned");
            aid = state
                .videos
                .get(vid)
                .and_then(|detail| detail.aid.or(detail.summary.aid))
                .or_else(|| state.video_aids.get(vid).copied());
        }
        if bvid.is_none() && aid.is_none() {
            return Err(HostError::InvalidPayload);
        }
        let tags = self.source.video_tags(bvid, aid).await?;
        Ok(json!({ "tags": tags }))
    }

    fn subtitles_local_get(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let part_id = optional_string_or_u64(payload, "partId");
        let item = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_local_lyrics(video_id, part_id.as_deref())
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "item": item }))
    }

    // Caller keeps the same storage guard until the mutation finishes. Omitted
    // versions retain the original unconditional import and removal semantics.
    fn lyrics_version_matches(
        store: &SqliteUserDataStore,
        payload: &Value,
        video_id: &str,
        part_id: Option<&str>,
    ) -> Result<bool, HostError> {
        let expected = match payload.get("expectedVersion") {
            None => return Ok(true),
            Some(Value::Null) => None,
            Some(value) => Some(value.as_u64().ok_or(HostError::InvalidPayload)?),
        };
        // Reject keys that storage would normalise to a different scope.
        if video_id.contains('\0')
            || part_id.is_some_and(|part| part.contains('\0') || part.chars().count() > 64)
        {
            return Err(HostError::InvalidPayload);
        }
        let actual = store
            .load_local_lyrics(video_id, part_id)
            .map_err(|error| HostError::Storage(error.to_string()))?
            .map(|item| item.updated_at);
        Ok(expected == actual)
    }

    fn subtitles_local_save(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim().to_owned();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let part_id = optional_string_or_u64(payload, "partId");
        let label = payload
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let format = string_field(payload, "format")?.to_owned();
        let cues =
            parse_local_lyrics_cue_array(payload.get("cues").ok_or(HostError::InvalidPayload)?)?;
        let secondary_cues = match payload.get("secondaryCues") {
            None | Some(Value::Null) => Vec::new(),
            Some(value) => parse_local_lyrics_cue_array(value)?,
        };
        let store = self.store.lock().expect("storage lock poisoned");
        if !Self::lyrics_version_matches(&store, payload, &video_id, part_id.as_deref())? {
            return Ok(json!({ "conflict": true }));
        }
        let saved = store
            .save_local_lyrics(LocalLyricsSaveInput {
                video_id,
                part_id,
                label,
                format,
                cues,
                secondary_cues,
            })
            .map_err(|error| match error {
                StorageError::InvalidInput(msg) | StorageError::LimitExceeded(msg) => {
                    HostError::InvalidInput(msg)
                }
                other => HostError::Storage(other.to_string()),
            })?;
        Ok(json!({ "item": saved }))
    }

    fn subtitles_local_remove(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let part_id = optional_string_or_u64(payload, "partId");
        let store = self.store.lock().expect("storage lock poisoned");
        if !Self::lyrics_version_matches(&store, payload, video_id, part_id.as_deref())? {
            return Ok(json!({ "conflict": true }));
        }
        let removed = store
            .remove_local_lyrics(video_id, part_id.as_deref())
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "removed": removed }))
    }

    async fn subtitles_fetch(&self, payload: &Value) -> Result<Value, HostError> {
        const MAX_SUBTITLE_CACHE_ENTRIES: usize = 32;
        let raw_url = string_field(payload, "url")?;
        let normalized_url = normalize_subtitle_fetch_url(raw_url);
        if normalized_url.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        if let Some(cached) = self
            .state
            .lock()
            .expect("state lock poisoned")
            .subtitle_cache
            .get(&normalized_url)
            .cloned()
        {
            return Ok(subtitle_fetch_dto(&normalized_url, &cached));
        }
        let cues = self.source.fetch_subtitle_cues(&normalized_url).await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            if !state.subtitle_cache.contains_key(&normalized_url) {
                while state.subtitle_cache.len() >= MAX_SUBTITLE_CACHE_ENTRIES {
                    let Some(oldest) = state.subtitle_cache_order.pop_front() else {
                        break;
                    };
                    state.subtitle_cache.remove(&oldest);
                }
                state.subtitle_cache_order.push_back(normalized_url.clone());
            }
            state
                .subtitle_cache
                .insert(normalized_url.clone(), cues.clone());
        }
        Ok(subtitle_fetch_dto(&normalized_url, &cues))
    }

    fn bookmarks_list(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let part_id = optional_string_or_u64(payload, "partId");
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_loop_bookmarks(video_id, part_id.as_deref())
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({
            "videoId": video_id,
            "items": items.iter().map(bookmark_dto).collect::<Vec<_>>(),
        }))
    }

    fn bookmarks_save(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim().to_owned();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let start_ms =
            optional_u64_or_f64_field(payload, "startMs").ok_or(HostError::InvalidPayload)?;
        let end_ms =
            optional_u64_or_f64_field(payload, "endMs").ok_or(HostError::InvalidPayload)?;
        if start_ms >= end_ms || end_ms.saturating_sub(start_ms) < 100 {
            return Err(HostError::InvalidPayload);
        }
        let part_id = optional_string_or_u64(payload, "partId");
        let label = payload
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let id = payload
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().simple().to_string());
        let created_at = optional_u64_field(payload, "createdAt")
            .filter(|&value| value > 0)
            .unwrap_or_else(now_ms);
        let entry = StoredLoopBookmark {
            id,
            video_id,
            part_id,
            label,
            start_ms,
            end_ms,
            created_at,
        };
        let (saved, items) = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .save_loop_bookmark(entry)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({
            "item": bookmark_dto(&saved),
            "items": items.iter().map(bookmark_dto).collect::<Vec<_>>(),
        }))
    }

    fn bookmarks_remove(&self, payload: &Value) -> Result<Value, HostError> {
        let id = string_field(payload, "id")?.trim();
        if id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let video_id = payload
            .get("videoId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let part_id = optional_string_or_u64(payload, "partId");
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .remove_loop_bookmark(video_id, part_id.as_deref(), id)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({
            "removedId": id,
            "items": items.iter().map(bookmark_dto).collect::<Vec<_>>(),
        }))
    }

    async fn resolve_comment_target(&self, payload: &Value) -> Result<(u64, u32), HostError> {
        let reply_type = optional_u64_field(payload, "replyType")
            .or_else(|| optional_u64_field(payload, "type"))
            .unwrap_or(1);
        if !(1..=64).contains(&reply_type) {
            return Err(HostError::InvalidInput(format!(
                "无效的评论区类型 replyType: {reply_type}"
            )));
        }
        let reply_type = reply_type as u32;
        if let Some(raw_oid_str) = payload.get("oidStr").and_then(Value::as_str) {
            let trimmed = raw_oid_str.trim();
            if !trimmed.is_empty() {
                let parsed = trimmed
                    .parse::<u64>()
                    .ok()
                    .filter(|&v| v > 0)
                    .ok_or_else(|| HostError::InvalidInput("无效的评论对象 oidStr".into()))?;
                return Ok((parsed, reply_type));
            }
        }
        if let Some(oid) = optional_u64_field(payload, "oid").filter(|&v| v > 0) {
            return Ok((oid, reply_type));
        }
        if reply_type == 1 {
            let aid = self.resolve_aid(payload).await?;
            return Ok((aid, 1));
        }
        Err(HostError::InvalidPayload)
    }

    async fn comments_delete(&self, payload: &Value) -> Result<Value, HostError> {
        let (oid, reply_type) = self.resolve_comment_target(payload).await?;
        let rpid = optional_u64_field(payload, "rpid")
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        self.source
            .delete_comment_typed(oid, reply_type, rpid)
            .await?;
        Ok(json!({
            "aid": oid,
            "oidStr": oid.to_string(),
            "replyType": reply_type,
            "rpid": rpid,
            "deleted": true,
        }))
    }

    async fn comments_emote_panel(&self, payload: &Value) -> Result<Value, HostError> {
        let business = payload
            .get("business")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("reply");
        if !matches!(business, "reply" | "dynamic") {
            return Err(HostError::InvalidInput(
                "表情面板 business 仅支持 reply 或 dynamic".into(),
            ));
        }
        // NOTE: Emote URLs are already normalized to HTTPS and intentionally NOT registered
        // into NativeMediaGateway so heavy emote accounts never evict video covers/avatars.
        let panel = self.source.comments_emote_panel(business).await?;
        serde_json::to_value(panel)
            .map_err(|err| HostError::InvalidInput(format!("表情面板序列化失败: {err}")))
    }

    async fn following_feed(&self, payload: &Value) -> Result<Value, HostError> {
        let offset = payload
            .get("offset")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let host_mid = optional_string_or_u64(payload, "hostMid");
        let feed_type = payload
            .get("feedType")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(ft) = feed_type {
            let page = self
                .source
                .following_dynamic_feed(ft, offset, host_mid.as_deref())
                .await?;
            self.remember_dynamic_summaries(&page.items);
            let dynamics = page
                .items
                .iter()
                .map(|item| self.dynamic_item_dto(item))
                .collect::<Result<Vec<Value>, HostError>>()?;
            let items = page
                .items
                .iter()
                .filter_map(|item| {
                    let summary = item.video.as_ref()?;
                    let mut dto = self.video_summary_dto(summary).ok()?;
                    let obj = dto.as_object_mut().expect("summary is an object");
                    obj.insert("dynamicId".into(), json!(item.id));
                    obj.insert("pubTs".into(), json!(item.pub_ts));
                    obj.insert("pubTimeLabel".into(), json!(item.pub_time_label));
                    Some(dto)
                })
                .collect::<Vec<Value>>();
            return Ok(json!({
                "items": items,
                "dynamics": dynamics,
                "offset": page.offset,
                "hasMore": page.has_more,
            }));
        }
        let page = self
            .source
            .following_feed(offset, host_mid.as_deref())
            .await?;
        let summaries: Vec<VideoSummary> =
            page.items.iter().map(|item| item.summary.clone()).collect();
        self.remember_summaries(&summaries);
        let items = page
            .items
            .iter()
            .map(|item| {
                let mut dto = self.video_summary_dto(&item.summary)?;
                let obj = dto.as_object_mut().expect("summary is an object");
                obj.insert("dynamicId".into(), json!(item.dynamic_id));
                obj.insert("pubTs".into(), json!(item.pub_ts));
                obj.insert("pubTimeLabel".into(), json!(item.pub_time_label));
                Ok(dto)
            })
            .collect::<Result<Vec<Value>, HostError>>()?;
        let dynamics = page
            .items
            .iter()
            .map(|entry| {
                let synth = DynamicFeedItem {
                    id: entry.dynamic_id.clone(),
                    kind: "av".into(),
                    author_mid: entry.summary.author_id.clone().unwrap_or_default(),
                    author_name: entry.summary.creator.clone(),
                    author_avatar_url: entry.summary.author_avatar.clone().unwrap_or_default(),
                    pub_ts: entry.pub_ts,
                    pub_time_label: entry.pub_time_label.clone(),
                    text: String::new(),
                    emotes: Vec::new(),
                    title: None,
                    video: Some(entry.summary.clone()),
                    images: Vec::new(),
                    live: None,
                    pgc: None,
                    has_full_article: false,
                    forward_count: 0,
                    comment_count: 0,
                    like_count: 0,
                    liked: false,
                    orig: None,
                    comment_id_str: entry.summary.aid.filter(|&a| a > 0).map(|a| a.to_string()),
                    comment_type: entry.summary.aid.filter(|&a| a > 0).map(|_| 1),
                };
                self.dynamic_item_dto(&synth)
            })
            .collect::<Result<Vec<Value>, HostError>>()?;
        Ok(json!({
            "items": items,
            "dynamics": dynamics,
            "offset": page.offset,
            "hasMore": page.has_more,
        }))
    }

    async fn dynamic_like(&self, payload: &Value) -> Result<Value, HostError> {
        let dynamic_id =
            optional_string_or_u64(payload, "dynamicId").ok_or(HostError::InvalidPayload)?;
        let like = payload
            .get("like")
            .and_then(Value::as_bool)
            .ok_or(HostError::InvalidPayload)?;
        self.source.dynamic_like(&dynamic_id, like).await?;
        Ok(json!({
            "dynamicId": dynamic_id,
            "liked": like,
        }))
    }

    async fn messages_unread(&self) -> Result<Value, HostError> {
        let unread = self.source.messages_unread().await?;
        Ok(json!(unread))
    }

    async fn messages_reply(&self, payload: &Value) -> Result<Value, HostError> {
        let cursor_id = optional_u64_field(payload, "cursorId");
        let cursor_time = optional_u64_field(payload, "cursorTime");
        let page = self.source.messages_reply(cursor_id, cursor_time).await?;
        Ok(self.messages_page_dto(&page))
    }

    async fn messages_at(&self, payload: &Value) -> Result<Value, HostError> {
        let cursor_id = optional_u64_field(payload, "cursorId");
        let cursor_time = optional_u64_field(payload, "cursorTime");
        let page = self.source.messages_at(cursor_id, cursor_time).await?;
        Ok(self.messages_page_dto(&page))
    }

    async fn messages_like(&self, payload: &Value) -> Result<Value, HostError> {
        let cursor_id = optional_u64_field(payload, "cursorId");
        let cursor_time = optional_u64_field(payload, "cursorTime");
        let page = self.source.messages_like(cursor_id, cursor_time).await?;
        Ok(self.messages_page_dto(&page))
    }

    async fn messages_system(&self, payload: &Value) -> Result<Value, HostError> {
        let cursor = optional_u64_field(payload, "cursor")
            .or_else(|| optional_u64_field(payload, "cursorId"));
        let page = self.source.messages_system(cursor).await?;
        let mut dto = self.messages_page_dto(&page);
        if cursor.is_none() {
            dto["readCursor"] = json!(page.read_cursor.map(|v| v.to_string()));
        }
        Ok(dto)
    }

    async fn messages_read_system(&self, payload: &Value) -> Result<Value, HostError> {
        let cursor = optional_u64_field(payload, "cursor")
            .filter(|c| *c > 0)
            .ok_or(HostError::InvalidPayload)?;
        let user = optional_string_or_u64(payload, "userId").ok_or(HostError::InvalidPayload)?;
        if !self
            .state
            .lock()
            .expect("state lock poisoned")
            .auth
            .as_ref()
            .is_some_and(|u| u.id == user)
        {
            return Err(SourceError::NotAuthenticated.into());
        }
        self.source.messages_read_system(cursor).await?;
        Ok(json!({}))
    }

    fn messages_page_dto(&self, page: &MessagesPage) -> Value {
        let items: Vec<Value> = page
            .items
            .iter()
            .map(|item| self.message_item_dto(item))
            .collect();
        json!({
            "items": items,
            "cursorId": page.cursor_id,
            "cursorTime": page.cursor_time,
            "hasMore": page.has_more,
        })
    }

    fn message_item_dto(&self, item: &MessageItem) -> Value {
        let avatar = self.proxy_opt_image(item.actor_avatar_url.as_deref());
        let target = item.target.as_ref().map(|t| {
            let cover = self.proxy_opt_image(t.cover_url.as_deref());
            json!({
                "kind": t.kind,
                "bvid": t.bvid,
                "aid": t.aid,
                "oidStr": t.oid_str,
                "dynamicId": t.dynamic_id,
                "replyType": t.reply_type,
                "rpid": t.rpid,
                "rootRpid": t.root_rpid,
                "title": t.title,
                "coverUrl": cover,
                "coverResourceId": cover,
                "uri": t.uri,
                "liked": t.liked,
            })
        });
        json!({
            "id": item.id,
            "kind": item.kind,
            "actorMid": item.actor_mid,
            "actorName": item.actor_name,
            "actorAvatarUrl": avatar,
            "actorAvatarResourceId": avatar,
            "extraActorsCount": item.extra_actors_count,
            "title": item.title,
            "content": item.content,
            "sourceExcerpt": item.source_excerpt,
            "time": item.time,
            "target": target,
        })
    }

    fn load_blocklist(&self, store: &SqliteUserDataStore) -> Result<ContentBlocklist, HostError> {
        let raw = store
            .read_state(CONTENT_BLOCKLIST_STATE_KEY)
            .map_err(|e| HostError::Storage(e.to_string()))?;
        let Some(val) = raw else {
            return Ok(ContentBlocklist::default());
        };
        Ok(serde_json::from_value::<ContentBlocklist>(val).unwrap_or_default())
    }

    fn save_blocklist(
        &self,
        store: &SqliteUserDataStore,
        blocklist: &ContentBlocklist,
    ) -> Result<(), HostError> {
        let val = serde_json::to_value(blocklist).map_err(|e| HostError::Storage(e.to_string()))?;
        store
            .write_state(CONTENT_BLOCKLIST_STATE_KEY, &val)
            .map_err(|e| HostError::Storage(e.to_string()))
    }

    fn blocklist_get(&self) -> Result<Value, HostError> {
        let store = self.store.lock().expect("storage lock poisoned");
        let list = self.load_blocklist(&store)?;
        Ok(json!(list))
    }

    fn blocklist_add_keyword(&self, payload: &Value) -> Result<Value, HostError> {
        let raw_pattern = string_field(payload, "pattern")?;
        let is_regex = payload
            .get("isRegex")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let pattern = validate_blocklist_pattern(raw_pattern, is_regex)?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut list = self.load_blocklist(&store)?;
        let lower = pattern.to_lowercase();
        if list
            .keywords
            .iter()
            .any(|rule| rule.is_regex == is_regex && rule.pattern.to_lowercase() == lower)
        {
            return Ok(json!(list));
        }
        if list.keywords.len() >= MAX_BLOCKED_KEYWORDS {
            return Err(HostError::InvalidInput(format!(
                "blocked keywords limit reached (max {MAX_BLOCKED_KEYWORDS})"
            )));
        }
        list.keywords.insert(
            0,
            BlockedKeywordRule {
                id: Uuid::new_v4().to_string(),
                pattern,
                is_regex,
                created_at: current_unix_secs(),
            },
        );
        self.save_blocklist(&store, &list)?;
        self.next_revision();
        Ok(json!(list))
    }

    fn blocklist_remove_keyword(&self, payload: &Value) -> Result<Value, HostError> {
        let id = string_field(payload, "id")?.trim();
        if id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let store = self.store.lock().expect("storage lock poisoned");
        let mut list = self.load_blocklist(&store)?;
        let before = list.keywords.len();
        list.keywords.retain(|rule| rule.id != id);
        if list.keywords.len() != before {
            self.save_blocklist(&store, &list)?;
            self.next_revision();
        }
        Ok(json!(list))
    }

    fn blocklist_add_up(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let name = payload
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| v.chars().take(MAX_KEYWORD_LEN).collect::<String>())
            .unwrap_or_else(|| format!("UP {mid}"));
        let store = self.store.lock().expect("storage lock poisoned");
        let mut list = self.load_blocklist(&store)?;
        if let Some(existing) = list.ups.iter_mut().find(|u| u.mid == mid) {
            if existing.name != name {
                existing.name = name;
                self.save_blocklist(&store, &list)?;
                self.next_revision();
            }
            return Ok(json!(list));
        }
        if list.ups.len() >= MAX_BLOCKED_UPS {
            return Err(HostError::InvalidInput(format!(
                "blocked creators limit reached (max {MAX_BLOCKED_UPS})"
            )));
        }
        list.ups.insert(
            0,
            BlockedUpRule {
                mid,
                name,
                created_at: current_unix_secs(),
            },
        );
        self.save_blocklist(&store, &list)?;
        self.next_revision();
        Ok(json!(list))
    }

    fn blocklist_remove_up(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut list = self.load_blocklist(&store)?;
        let before = list.ups.len();
        list.ups.retain(|u| u.mid != mid);
        if list.ups.len() != before {
            self.save_blocklist(&store, &list)?;
            self.next_revision();
        }
        Ok(json!(list))
    }

    async fn following_portal(&self) -> Result<Value, HostError> {
        let portal = self.source.following_portal_full().await?;
        let items: Vec<Value> = portal
            .ups
            .into_iter()
            .map(|up| {
                let avatar = self.proxy_image(&up.avatar_url);
                json!({
                    "mid": up.mid,
                    "name": up.name,
                    "avatarResourceId": avatar,
                    "hasUpdate": up.has_update,
                })
            })
            .collect();
        let live_users: Vec<Value> = portal
            .live_users
            .into_iter()
            .map(|user| {
                let avatar = self.proxy_image(&user.avatar_url);
                json!({
                    "mid": user.mid,
                    "name": user.name,
                    "avatarResourceId": avatar,
                    "avatarUrl": avatar,
                    "roomId": user.room_id,
                    "title": user.title,
                })
            })
            .collect();
        Ok(json!({
            "items": items,
            "liveUsers": live_users,
        }))
    }

    async fn watch_later_list(&self) -> Result<Value, HostError> {
        let page = self.source.watch_later_list().await?;
        let valid_summaries: Vec<VideoSummary> = page
            .items
            .iter()
            .filter(|item| !item.invalid && !item.summary.bvid.is_empty())
            .map(|item| item.summary.clone())
            .collect();
        self.remember_summaries(&valid_summaries);
        let items = page
            .items
            .iter()
            .map(|item| {
                let mut dto = self.video_summary_dto(&item.summary)?;
                let obj = dto.as_object_mut().expect("summary is an object");
                obj.insert("partId".into(), json!(item.part_id));
                obj.insert("progressMs".into(), json!(item.progress_ms));
                obj.insert("progressPercent".into(), json!(item.progress_percent));
                obj.insert("watched".into(), json!(item.watched));
                obj.insert("addAt".into(), json!(item.add_at));
                obj.insert("invalid".into(), json!(item.invalid));
                Ok(dto)
            })
            .collect::<Result<Vec<Value>, HostError>>()?;
        Ok(json!({
            "total": page.total,
            "items": items,
        }))
    }

    async fn watch_later_add(&self, payload: &Value) -> Result<Value, HostError> {
        let bvid = payload
            .get("bvid")
            .or_else(|| payload.get("videoId"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let aid = optional_u64_field(payload, "aid").filter(|&value| value > 0);
        if bvid.is_none() && aid.is_none() {
            return Err(HostError::InvalidPayload);
        }
        self.source.watch_later_add(bvid, aid).await?;
        Ok(json!({ "added": true }))
    }

    async fn watch_later_remove(&self, payload: &Value) -> Result<Value, HostError> {
        let aid = self.resolve_aid(payload).await?;
        self.source.watch_later_remove(aid).await?;
        Ok(json!({ "removed": true }))
    }

    async fn watch_later_clear_viewed(&self) -> Result<Value, HostError> {
        self.source.watch_later_clear_viewed().await?;
        Ok(json!({ "cleared": true }))
    }

    async fn watch_later_clear_all(&self) -> Result<Value, HostError> {
        self.source.watch_later_clear_all().await?;
        Ok(json!({ "cleared": true }))
    }

    fn cloud_history_item_dto(
        &self,
        item: &miaobb_native_core::domain::catalog::CloudHistoryItem,
    ) -> Value {
        let cover = self.proxy_image(&item.cover_url);
        let business = if item.business.trim().is_empty() {
            "archive"
        } else {
            item.business.as_str()
        };
        let kid = if item.kid.trim().is_empty() {
            if business == "live" {
                format!("live_{}", item.room_id.unwrap_or(0))
            } else {
                format!("{business}_{}", item.aid)
            }
        } else {
            item.kid.clone()
        };
        json!({
            "videoId": item.video_id,
            "aid": item.aid,
            "business": business,
            "kid": kid,
            "partId": item.part_id,
            "title": item.title,
            "authorName": item.author_name,
            "authorId": item.author_id,
            "coverResourceId": cover,
            "durationMs": item.duration_ms,
            "positionMs": item.position_ms,
            "progressPercent": item.progress_percent,
            "finished": item.finished,
            "watchedAt": item.watched_at,
            "epId": item.ep_id,
            "seasonId": item.season_id,
            "roomId": item.room_id,
            "liveStatus": item.live_status,
            "badge": item.badge,
            "showTitle": item.show_title,
        })
    }

    fn cache_cloud_history_items(
        &self,
        items: &[miaobb_native_core::domain::catalog::CloudHistoryItem],
    ) {
        let mut state = self.state.lock().expect("state lock poisoned");
        if state.video_aids.len() > 2048 {
            state.video_aids.clear();
        }
        if state.cover_urls.len() > 2048 {
            state.cover_urls.clear();
        }
        for item in items {
            if !item.video_id.is_empty() {
                if item.aid > 0 {
                    state.video_aids.insert(item.video_id.clone(), item.aid);
                }
                if !item.cover_url.is_empty() {
                    state
                        .cover_urls
                        .insert(item.video_id.clone(), item.cover_url.clone());
                }
            }
        }
    }

    async fn history_cloud_list(&self, payload: &Value) -> Result<Value, HostError> {
        let history_type = payload
            .get("type")
            .or_else(|| payload.get("business"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("all");
        let max = optional_u64_field(payload, "max").filter(|&value| value > 0);
        let view_at = optional_u64_field(payload, "viewAt").filter(|&value| value > 0);
        let cursor_business = payload
            .get("cursorBusiness")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 30) as u32;
        let page = self
            .source
            .cloud_history_list_filtered(history_type, max, view_at, cursor_business, page_size)
            .await?;
        self.cache_cloud_history_items(&page.items);
        let items: Vec<Value> = page
            .items
            .iter()
            .map(|item| self.cloud_history_item_dto(item))
            .collect();
        Ok(json!({
            "items": items,
            "max": page.max,
            "viewAt": page.view_at,
            "cursorBusiness": page.cursor_business,
            "hasMore": page.has_more,
        }))
    }

    async fn history_cloud_search(&self, payload: &Value) -> Result<Value, HostError> {
        let keyword = payload
            .get("keyword")
            .or_else(|| payload.get("query"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if keyword.is_empty() {
            return Err(HostError::InvalidInput("搜索关键词不能为空".into()));
        }
        let business = payload
            .get("business")
            .or_else(|| payload.get("type"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("all");
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 30) as u32;
        let result = self
            .source
            .cloud_history_search(keyword, business, page, page_size)
            .await?;
        self.cache_cloud_history_items(&result.items);
        let items: Vec<Value> = result
            .items
            .iter()
            .map(|item| self.cloud_history_item_dto(item))
            .collect();
        Ok(json!({
            "keyword": result.keyword,
            "business": result.business,
            "items": items,
            "page": result.page,
            "hasMore": result.has_more,
        }))
    }

    async fn history_cloud_remove(&self, payload: &Value) -> Result<Value, HostError> {
        if let Some(kid) = payload
            .get("kid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.source.cloud_history_remove_kid(kid).await?;
            return Ok(json!({ "removed": true }));
        }
        let aid = self.resolve_aid(payload).await?;
        self.source.cloud_history_remove(aid).await?;
        Ok(json!({ "removed": true }))
    }

    async fn history_cloud_clear(&self) -> Result<Value, HostError> {
        self.source.cloud_history_clear().await?;
        Ok(json!({ "cleared": true }))
    }

    async fn history_cloud_shadow_get(&self) -> Result<Value, HostError> {
        let paused = self.source.cloud_history_shadow_get().await?;
        Ok(json!({ "paused": paused }))
    }

    async fn history_cloud_shadow_set(&self, payload: &Value) -> Result<Value, HostError> {
        let paused = payload
            .get("paused")
            .or_else(|| payload.get("switch"))
            .and_then(Value::as_bool)
            .ok_or(HostError::InvalidPayload)?;
        let result = self.source.cloud_history_shadow_set(paused).await?;
        Ok(json!({ "paused": result }))
    }

    async fn search_live(&self, payload: &Value) -> Result<Value, HostError> {
        let keyword = payload
            .get("keyword")
            .or_else(|| payload.get("query"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let result = self.source.search_live_rooms(keyword, page).await?;
        let items: Vec<Value> = result
            .items
            .into_iter()
            .map(|room| {
                let avatar = self.proxy_image(&room.avatar_url);
                let cover = self.proxy_image(&room.cover_url);
                json!({
                    "roomId": room.room_id,
                    "uid": room.uid,
                    "title": room.title,
                    "uname": room.uname,
                    "avatarUrl": avatar,
                    "avatarResourceId": avatar,
                    "coverUrl": cover,
                    "coverResourceId": cover,
                    "online": room.online,
                    "cateName": room.cate_name,
                    "liveStatus": room.live_status,
                })
            })
            .collect();
        Ok(json!({
            "items": items,
            "page": result.page,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    fn space_relations_page_dto(
        &self,
        page: miaobb_native_core::domain::catalog::SpaceRelationsPage,
    ) -> Value {
        let items: Vec<Value> = page
            .items
            .into_iter()
            .map(|user| {
                let avatar = self.proxy_image(&user.avatar_url);
                json!({
                    "mid": user.mid,
                    "name": user.name,
                    "avatarResourceId": avatar,
                    "avatarUrl": avatar,
                    "sign": user.sign,
                    "following": user.following,
                    "mutual": user.mutual,
                    "mtime": user.mtime,
                })
            })
            .collect();
        json!({
            "items": items,
            "page": page.page,
            "total": page.total,
            "hasMore": page.has_more,
            "privacyHidden": page.privacy_hidden,
            "limitedByPrivacy": page.limited_by_privacy,
        })
    }

    async fn space_followings(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 50) as u32;
        let keyword = payload
            .get("keyword")
            .or_else(|| payload.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let result = self
            .source
            .space_followings(&mid, page, page_size, keyword)
            .await?;
        Ok(self.space_relations_page_dto(result))
    }

    async fn space_followers(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 50) as u32;
        let result = self.source.space_followers(&mid, page, page_size).await?;
        Ok(self.space_relations_page_dto(result))
    }

    async fn space_relations(&self, payload: &Value) -> Result<Value, HostError> {
        let kind = payload
            .get("kind")
            .or_else(|| payload.get("tab"))
            .and_then(Value::as_str)
            .unwrap_or("followings");
        if kind == "followers" {
            self.space_followers(payload).await
        } else {
            self.space_followings(payload).await
        }
    }

    async fn search_hot(&self) -> Result<Value, HostError> {
        let items = self.source.search_hot().await?;
        let dtos: Vec<Value> = items
            .into_iter()
            .map(|item| {
                let icon = self.proxy_opt_image(item.icon.as_deref());
                json!({
                    "keyword": item.keyword,
                    "showName": item.show_name,
                    "iconResourceId": icon,
                    "position": item.position,
                })
            })
            .collect();
        Ok(json!({ "items": dtos }))
    }

    async fn search_suggest(&self, payload: &Value) -> Result<Value, HostError> {
        let term = payload
            .get("term")
            .or_else(|| payload.get("query"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let items = self.source.search_suggest(term).await?;
        Ok(json!({ "term": term, "items": items }))
    }

    fn search_history_list(&self) -> Result<Value, HostError> {
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_search_history()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "items": items }))
    }

    fn search_history_add(&self, payload: &Value) -> Result<Value, HostError> {
        let keyword = payload
            .get("keyword")
            .or_else(|| payload.get("query"))
            .and_then(Value::as_str)
            .ok_or(HostError::InvalidPayload)?;
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .add_search_history(keyword)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "items": items }))
    }

    fn search_history_remove(&self, payload: &Value) -> Result<Value, HostError> {
        let keyword = string_field(payload, "keyword")?;
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .remove_search_history(keyword)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "items": items }))
    }

    fn search_history_clear(&self) -> Result<Value, HostError> {
        self.store
            .lock()
            .expect("storage lock poisoned")
            .clear_search_history()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "items": [] }))
    }

    async fn feed_recommended(&self, payload: &Value) -> Result<Value, HostError> {
        let category = payload
            .get("category")
            .and_then(Value::as_str)
            .filter(|c| !c.trim().is_empty())
            .unwrap_or("rcmd");
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let fresh_idx = optional_u64_field(payload, "freshIdx")
            .unwrap_or(u64::from(page))
            .max(1) as u32;
        let feed = self
            .source
            .recommended_feed(category, page, fresh_idx)
            .await?;
        self.remember_summaries(&feed.items);
        let items = feed
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        let mut dto = json!({
            "category": feed.category,
            "items": items,
            "page": feed.page,
            "freshIdx": feed.fresh_idx,
            "hasMore": feed.has_more,
        });
        if let Some(chart_label) = feed.chart_label {
            dto["chartLabel"] = json!(chart_label);
        }
        Ok(dto)
    }

    async fn video_related(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = payload
            .get("videoId")
            .or_else(|| payload.get("bvid"))
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty())
            .ok_or(HostError::InvalidPayload)?;
        let related = self.source.related_videos(video_id).await?;
        self.remember_summaries(&related);
        let items = related
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({ "videoId": video_id, "items": items }))
    }

    async fn comments_list(&self, payload: &Value) -> Result<Value, HostError> {
        let (oid, reply_type) = self.resolve_comment_target(payload).await?;
        let sort = payload.get("sort").and_then(Value::as_str).unwrap_or("hot");
        let next = optional_u64_field(payload, "next").unwrap_or(0);
        let offset = payload.get("offset").and_then(Value::as_str);
        let seek_rpid = optional_u64_field(payload, "seekRpid").filter(|&v| v > 0);
        let page = self
            .source
            .comments_main_typed_with_seek(oid, reply_type, sort, next, offset, seek_rpid)
            .await
            .map_err(|err| match err {
                SourceError::Bilibili(BilibiliError::Api {
                    code: -404 | 12022, ..
                }) => HostError::CommentAreaNotFound,
                SourceError::Bilibili(BilibiliError::Api {
                    code: 12002 | 12051 | 12052,
                    ..
                }) => HostError::CommentsDisabled,
                SourceError::Bilibili(BilibiliError::Api { ref message, .. })
                    if message.contains("啥都木有") =>
                {
                    HostError::CommentAreaNotFound
                }
                other => HostError::Source(other),
            })?;
        let oid_str = if page.oid_str.is_empty() {
            oid.to_string()
        } else {
            page.oid_str.clone()
        };
        Ok(json!({
            "aid": page.aid,
            "oidStr": oid_str,
            "replyType": if page.reply_type == 0 { reply_type } else { page.reply_type },
            "total": page.total,
            "next": page.next,
            "nextOffset": page.next_offset,
            "isEnd": page.is_end,
            "pinned": page.pinned.as_ref().map(|item| self.comment_item_dto(item)),
            "items": page.items.iter().map(|item| self.comment_item_dto(item)).collect::<Vec<_>>(),
        }))
    }

    async fn comments_replies(&self, payload: &Value) -> Result<Value, HostError> {
        let (oid, reply_type) = self.resolve_comment_target(payload).await?;
        let root = optional_u64_field(payload, "root")
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(10)
            .clamp(1, 50) as u32;
        let result = self
            .source
            .comments_replies_typed(oid, reply_type, root, page, page_size)
            .await
            .map_err(|err| match err {
                SourceError::Bilibili(BilibiliError::Api {
                    code: -404 | 12006 | 12022,
                    ..
                }) => HostError::CommentNotFound,
                other => HostError::Source(other),
            })?;
        Ok(json!({
            "aid": result.aid,
            "oidStr": oid.to_string(),
            "replyType": reply_type,
            "root": result.root.as_ref().map(|item| self.comment_item_dto(item)),
            "items": result.items.iter().map(|item| self.comment_item_dto(item)).collect::<Vec<_>>(),
            "page": result.page,
            "pageSize": result.page_size,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    async fn comments_post(&self, payload: &Value) -> Result<Value, HostError> {
        let (oid, reply_type) = self.resolve_comment_target(payload).await?;
        let message = string_field(payload, "message")?;
        if message.trim().is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let root = optional_u64_field(payload, "root");
        let parent = optional_u64_field(payload, "parent");
        let comment = self
            .source
            .post_comment_typed(oid, reply_type, message, root, parent)
            .await?;
        Ok(json!({
            "comment": self.comment_item_dto(&comment),
            "oidStr": oid.to_string(),
            "replyType": reply_type,
        }))
    }

    async fn comments_like(&self, payload: &Value) -> Result<Value, HostError> {
        let (oid, reply_type) = self.resolve_comment_target(payload).await?;
        let rpid = optional_u64_field(payload, "rpid")
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let liked = payload
            .get("liked")
            .and_then(Value::as_bool)
            .ok_or(HostError::InvalidPayload)?;
        self.source
            .like_comment_typed(oid, reply_type, rpid, liked)
            .await?;
        Ok(json!({
            "rpid": rpid,
            "liked": liked,
            "oidStr": oid.to_string(),
            "replyType": reply_type,
        }))
    }

    async fn video_interact(&self, payload: &Value) -> Result<Value, HostError> {
        let action = string_field(payload, "action")?;
        let video_id = payload
            .get("videoId")
            .or_else(|| payload.get("bvid"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let multiply = optional_u64_field(payload, "multiply").unwrap_or(1) as u8;
        let select_like = payload
            .get("selectLike")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let mut target_mid = optional_string_or_u64(payload, "targetMid");
        if matches!(action, "follow" | "unfollow") && target_mid.is_none() {
            if let Some(vid) = video_id {
                let cached_mid = self
                    .state
                    .lock()
                    .expect("state lock poisoned")
                    .videos
                    .get(vid)
                    .and_then(|detail| {
                        detail
                            .author_id
                            .clone()
                            .or(detail.summary.author_id.clone())
                    });
                target_mid = match cached_mid {
                    Some(mid) => Some(mid),
                    None => {
                        let detail = self.source.detail(vid).await?;
                        let mid = detail
                            .author_id
                            .clone()
                            .or(detail.summary.author_id.clone());
                        self.remember_detail(vid, detail);
                        mid
                    }
                };
            }
        }
        let bvid = match action {
            "follow" | "unfollow" => video_id.unwrap_or(""),
            _ => video_id.ok_or(HostError::InvalidPayload)?,
        };
        let result = self
            .source
            .interact_video(bvid, action, multiply, select_like, target_mid.as_deref())
            .await?;
        if let Some(vid) = video_id {
            let mut state = self.state.lock().expect("state lock poisoned");
            if let Some(detail) = state.videos.get_mut(vid) {
                let relation = detail.relation.get_or_insert_with(Default::default);
                if let Some(liked) = result.liked {
                    relation.liked = liked;
                }
                if let Some(coined) = result.coined {
                    relation.coined = relation.coined.saturating_add(coined).min(2);
                }
                if let Some(favorited) = result.favorited {
                    relation.favorited = favorited;
                }
                if let Some(following) = result.following {
                    relation.following = following;
                }
            }
        }
        Ok(json!({
            "action": result.action,
            "liked": result.liked,
            "coined": result.coined,
            "favorited": result.favorited,
            "following": result.following,
            "message": result.message,
        }))
    }

    async fn space_profile(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let profile = self.source.space_profile(&mid).await?;
        let avatar = self.proxy_image(&profile.avatar_url);
        let top_photo = self.proxy_opt_image(profile.top_photo.as_deref());
        Ok(json!({
            "mid": profile.mid,
            "name": profile.name,
            "avatarResourceId": avatar,
            "sign": profile.sign,
            "level": profile.level,
            "fans": profile.fans,
            "followingCount": profile.following_count,
            "archiveCount": profile.archive_count,
            "likeNum": profile.like_num,
            "topPhotoResourceId": top_photo,
            "following": profile.following,
        }))
    }

    async fn space_videos(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 50) as u32;
        let order = payload
            .get("order")
            .and_then(Value::as_str)
            .unwrap_or("pubdate");
        let keyword = payload.get("keyword").and_then(Value::as_str);
        let result = self
            .source
            .space_videos(&mid, page, page_size, order, keyword)
            .await?;
        self.remember_summaries(&result.items);
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({
            "mid": result.mid,
            "items": items,
            "page": result.page,
            "pageSize": result.page_size,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    async fn space_collections(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 50) as u32;
        let result = self.source.space_collections(&mid, page, page_size).await?;
        let items: Vec<Value> = result
            .items
            .iter()
            .map(|col| {
                let cover = self.proxy_image(&col.cover_url);
                json!({
                    "kind": col.kind,
                    "id": col.id,
                    "mid": col.mid,
                    "title": col.title,
                    "coverUrl": cover,
                    "coverResourceId": cover,
                    "description": col.description,
                    "total": col.total,
                    "updatedAt": col.updated_at,
                })
            })
            .collect();
        Ok(json!({
            "items": items,
            "page": result.page,
            "pageSize": result.page_size,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    async fn space_collection_archives(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let kind = payload
            .get("kind")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| matches!(*v, "season" | "series"))
            .ok_or(HostError::InvalidPayload)?;
        let id = optional_u64_field(payload, "id")
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let page_size = optional_u64_field(payload, "pageSize")
            .unwrap_or(20)
            .clamp(1, 50) as u32;
        let result = self
            .source
            .space_collection_archives(&mid, kind, id, page, page_size)
            .await?;
        self.remember_summaries(&result.items);
        let items = result
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({
            "kind": result.kind,
            "id": result.id,
            "title": result.title,
            "items": items,
            "page": result.page,
            "pageSize": result.page_size,
            "total": result.total,
            "hasMore": result.has_more,
        }))
    }

    async fn space_dynamics(&self, payload: &Value) -> Result<Value, HostError> {
        let mid = optional_string_or_u64(payload, "mid").ok_or(HostError::InvalidPayload)?;
        let offset = payload
            .get("offset")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let page = self.source.space_dynamics(&mid, offset).await?;
        self.remember_dynamic_summaries(&page.items);
        let items = page
            .items
            .iter()
            .map(|item| self.dynamic_item_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({
            "items": items,
            "offset": page.offset,
            "hasMore": page.has_more,
        }))
    }

    fn remember_dynamic_summaries(&self, items: &[DynamicFeedItem]) {
        let mut summaries = Vec::new();
        for item in items {
            if let Some(ref v) = item.video {
                summaries.push(v.clone());
            }
            if let Some(ref orig) = item.orig
                && let Some(ref v) = orig.video
            {
                summaries.push(v.clone());
            }
        }
        if !summaries.is_empty() {
            self.remember_summaries(&summaries);
        }
    }

    fn dynamic_origin_dto(&self, orig: &DynamicOriginItem) -> Result<Value, HostError> {
        let emotes: Vec<Value> = orig
            .emotes
            .iter()
            .filter_map(|emote| {
                let url = self.proxy_image(&emote.url);
                let size = if emote.size == 2 { 2 } else { 1 };
                (!url.is_empty()).then(|| json!({ "text": emote.text, "url": url, "size": size }))
            })
            .collect();
        let images: Vec<Value> = orig
            .images
            .iter()
            .filter_map(|img| {
                let url = self.proxy_image(&img.url);
                (!url.is_empty()).then(|| {
                    json!({
                        "url": url,
                        "width": img.width,
                        "height": img.height,
                    })
                })
            })
            .collect();
        let video = orig
            .video
            .as_ref()
            .map(|v| self.video_summary_dto(v))
            .transpose()?;
        let live = orig
            .live
            .as_ref()
            .map(|card| self.dynamic_live_card_dto(card));
        let pgc = orig
            .pgc
            .as_ref()
            .map(|card| self.dynamic_pgc_card_dto(card));
        Ok(json!({
            "deleted": orig.deleted,
            "deletedReason": orig.deleted_reason,
            "id": orig.id,
            "kind": orig.kind,
            "authorMid": orig.author_mid,
            "authorName": orig.author_name,
            "text": orig.text,
            "emotes": emotes,
            "video": video,
            "images": images,
            "live": live,
            "pgc": pgc,
            "hasFullArticle": orig.has_full_article,
        }))
    }

    fn dynamic_live_card_dto(
        &self,
        card: &miaobb_native_core::domain::catalog::DynamicLiveCard,
    ) -> Value {
        let cover = self.proxy_image(&card.cover_url);
        json!({
            "roomId": card.room_id,
            "title": card.title,
            "coverUrl": cover,
            "areaName": card.area_name,
            "liveStatus": card.live_status,
            "online": card.online,
            "watchedText": card.watched_text,
        })
    }

    fn dynamic_pgc_card_dto(
        &self,
        card: &miaobb_native_core::domain::catalog::DynamicPgcCard,
    ) -> Value {
        let cover = self.proxy_image(&card.cover_url);
        json!({
            "epId": card.ep_id,
            "seasonId": card.season_id,
            "title": card.title,
            "coverUrl": cover,
            "badge": card.badge,
            "playText": card.play_text,
            "durationText": card.duration_text,
        })
    }

    async fn dynamic_detail(&self, payload: &Value) -> Result<Value, HostError> {
        let dynamic_id = optional_string_or_u64(payload, "dynamicId")
            .or_else(|| optional_string_or_u64(payload, "id"))
            .ok_or(HostError::InvalidPayload)?;
        let detail = self.source.dynamic_detail(&dynamic_id).await?;
        let avatar = self.proxy_image(&detail.author_avatar_url);
        let blocks: Vec<Value> = detail
            .blocks
            .into_iter()
            .map(|block| match block {
                miaobb_native_core::domain::catalog::DynamicArticleBlock::Image {
                    url,
                    width,
                    height,
                    caption,
                } => {
                    let proxied = self.proxy_image(&url);
                    json!({
                        "kind": "image",
                        "url": proxied,
                        "width": width,
                        "height": height,
                        "caption": caption,
                    })
                }
                other => serde_json::to_value(other).unwrap_or(Value::Null),
            })
            .collect();
        let emotes: Vec<Value> = detail
            .emotes
            .iter()
            .filter_map(|emote| {
                let url = self.proxy_image(&emote.url);
                let size = if emote.size == 2 { 2 } else { 1 };
                (!url.is_empty()).then(|| json!({ "text": emote.text, "url": url, "size": size }))
            })
            .collect();
        let video = detail
            .video
            .as_ref()
            .map(|v| self.video_summary_dto(v))
            .transpose()?;
        let live = detail
            .live
            .as_ref()
            .map(|card| self.dynamic_live_card_dto(card));
        let pgc = detail
            .pgc
            .as_ref()
            .map(|card| self.dynamic_pgc_card_dto(card));
        let orig = detail
            .orig
            .as_deref()
            .map(|inner| self.dynamic_origin_dto(inner))
            .transpose()?;
        Ok(json!({
            "id": detail.id,
            "title": detail.title,
            "authorMid": detail.author_mid,
            "authorName": detail.author_name,
            "authorAvatarUrl": avatar,
            "pubTimeLabel": detail.pub_time_label,
            "blocks": blocks,
            "commentIdStr": detail.comment_id_str,
            "commentType": detail.comment_type,
            "commentCount": detail.comment_count,
            "likeCount": detail.like_count,
            "liked": detail.liked,
            "forwardCount": detail.forward_count,
            "following": detail.following,
            "emotes": emotes,
            "video": video,
            "live": live,
            "pgc": pgc,
            "orig": orig,
        }))
    }

    fn dynamic_item_dto(&self, item: &DynamicFeedItem) -> Result<Value, HostError> {
        let avatar = self.proxy_image(&item.author_avatar_url);
        let emotes: Vec<Value> = item
            .emotes
            .iter()
            .filter_map(|emote| {
                let url = self.proxy_image(&emote.url);
                let size = if emote.size == 2 { 2 } else { 1 };
                (!url.is_empty()).then(|| json!({ "text": emote.text, "url": url, "size": size }))
            })
            .collect();
        let images: Vec<Value> = item
            .images
            .iter()
            .filter_map(|img| {
                let url = self.proxy_image(&img.url);
                (!url.is_empty()).then(|| {
                    json!({
                        "url": url,
                        "width": img.width,
                        "height": img.height,
                    })
                })
            })
            .collect();
        let video = item
            .video
            .as_ref()
            .map(|v| self.video_summary_dto(v))
            .transpose()?;
        let live = item
            .live
            .as_ref()
            .map(|card| self.dynamic_live_card_dto(card));
        let pgc = item
            .pgc
            .as_ref()
            .map(|card| self.dynamic_pgc_card_dto(card));
        let orig = item
            .orig
            .as_deref()
            .map(|inner| self.dynamic_origin_dto(inner))
            .transpose()?;
        Ok(json!({
            "id": item.id,
            "kind": item.kind,
            "authorMid": item.author_mid,
            "authorName": item.author_name,
            "authorAvatarUrl": avatar,
            "authorAvatarResourceId": avatar,
            "pubTs": item.pub_ts,
            "pubTimeLabel": item.pub_time_label,
            "text": item.text,
            "emotes": emotes,
            "title": item.title,
            "video": video,
            "images": images,
            "live": live,
            "pgc": pgc,
            "hasFullArticle": item.has_full_article,
            "forwardCount": item.forward_count,
            "commentCount": item.comment_count,
            "likeCount": item.like_count,
            "liked": item.liked,
            "orig": orig,
            "commentIdStr": item.comment_id_str,
            "commentType": item.comment_type,
        }))
    }

    async fn danmaku_list(&self, payload: &Value) -> Result<Value, HostError> {
        let cid = optional_u64_field(payload, "cid")
            .or_else(|| optional_u64_field(payload, "partId"))
            .filter(|&value| value > 0)
            .ok_or(HostError::InvalidPayload)?;
        let items = self.source.danmaku_list(cid).await?;
        let dtos: Vec<Value> = items
            .into_iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "timeMs": item.time_ms,
                    "mode": item.mode,
                    "fontSize": item.font_size,
                    "color": item.color,
                    "timestamp": item.timestamp,
                    "text": item.text,
                })
            })
            .collect();
        Ok(json!({ "cid": cid, "items": dtos }))
    }

    fn history_list(&self) -> Result<Value, HostError> {
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_watch_history()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let dtos: Vec<Value> = items
            .iter()
            .map(|item| self.watch_history_dto(item))
            .collect();
        Ok(json!({ "items": dtos }))
    }

    fn history_upsert(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim().to_owned();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let store = self.store.lock().expect("storage lock poisoned");
        let existing = store
            .load_watch_history()
            .map_err(|error| HostError::Storage(error.to_string()))?
            .into_iter()
            .find(|item| item.video_id == video_id);
        let (cached_detail, cached_cover) = {
            let state = self.state.lock().expect("state lock poisoned");
            (
                state.videos.get(&video_id).cloned(),
                state.cover_urls.get(&video_id).cloned(),
            )
        };
        let raw_cover = payload
            .get("coverUrl")
            .or_else(|| payload.get("coverResourceId"))
            .and_then(Value::as_str)
            .and_then(|candidate| self.resolve_raw_cover_url(candidate))
            .or_else(|| {
                cached_detail
                    .as_ref()
                    .map(|detail| detail.summary.cover_url.clone())
                    .filter(|url| !url.is_empty())
            })
            .or_else(|| cached_cover.filter(|url| !url.is_empty()))
            .or_else(|| {
                existing
                    .as_ref()
                    .map(|item| item.cover_url.clone())
                    .filter(|url| !url.is_empty())
            })
            .unwrap_or_default();

        let title = payload
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| cached_detail.as_ref().map(|d| d.summary.title.clone()))
            .or_else(|| existing.as_ref().map(|item| item.title.clone()))
            .unwrap_or_default();
        let author_name = payload
            .get("authorName")
            .or_else(|| payload.get("creator"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| cached_detail.as_ref().map(|d| d.summary.creator.clone()))
            .or_else(|| existing.as_ref().map(|item| item.author_name.clone()))
            .unwrap_or_default();
        let author_id = optional_string_or_u64(payload, "authorId")
            .or_else(|| {
                cached_detail
                    .as_ref()
                    .and_then(|d| d.author_id.clone().or_else(|| d.summary.author_id.clone()))
            })
            .or_else(|| existing.as_ref().and_then(|item| item.author_id.clone()));
        let part_id = optional_string_or_u64(payload, "partId")
            .or_else(|| existing.as_ref().and_then(|item| item.part_id.clone()));
        let duration_ms = optional_u64_field(payload, "durationMs")
            .filter(|&value| value > 0)
            .or_else(|| {
                cached_detail
                    .as_ref()
                    .map(|d| d.summary.duration_ms)
                    .filter(|&value| value > 0)
            })
            .or_else(|| existing.as_ref().map(|item| item.duration_ms))
            .unwrap_or(0);
        let position_ms = optional_u64_field(payload, "positionMs")
            .or_else(|| existing.as_ref().map(|item| item.position_ms))
            .unwrap_or(0);
        let watched_at = optional_u64_field(payload, "watchedAt")
            .filter(|&value| value > 0)
            .unwrap_or_else(now_ms);

        let entry = StoredWatchHistoryItem {
            video_id,
            part_id,
            title,
            author_name,
            author_id,
            cover_url: raw_cover,
            duration_ms,
            position_ms,
            watched_at,
        };
        let updated = store
            .upsert_watch_history(entry.clone())
            .map_err(|error| HostError::Storage(error.to_string()))?;
        drop(store);
        let item_dto = self.watch_history_dto(&entry);
        let dtos: Vec<Value> = updated
            .iter()
            .map(|item| self.watch_history_dto(item))
            .collect();
        Ok(json!({ "item": item_dto, "items": dtos }))
    }

    fn history_remove(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?;
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .remove_watch_history(video_id)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let dtos: Vec<Value> = items
            .iter()
            .map(|item| self.watch_history_dto(item))
            .collect();
        Ok(json!({ "items": dtos }))
    }

    fn history_clear(&self) -> Result<Value, HostError> {
        self.store
            .lock()
            .expect("storage lock poisoned")
            .clear_watch_history()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "items": [] }))
    }

    fn resolve_raw_cover_url(&self, candidate: &str) -> Option<String> {
        let trimmed = candidate.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(upstream) = self.gateway.remote_url_for(trimmed) {
            return Some(upstream);
        }
        if trimmed.starts_with(self.gateway.origin())
            || trimmed.starts_with("http://127.0.0.1:")
            || trimmed.starts_with("http://localhost:")
        {
            return None;
        }
        if trimmed.starts_with("https://")
            || trimmed.starts_with("http://")
            || trimmed.starts_with("//")
        {
            return Some(normalize_image_url(trimmed.to_owned()));
        }
        None
    }

    fn watch_history_dto(&self, item: &StoredWatchHistoryItem) -> Value {
        let cover = self.proxy_image(&item.cover_url);
        json!({
            "videoId": item.video_id,
            "partId": item.part_id,
            "title": item.title,
            "authorName": item.author_name,
            "authorId": item.author_id,
            "coverResourceId": cover,
            "durationMs": item.duration_ms,
            "positionMs": item.position_ms,
            "watchedAt": item.watched_at,
        })
    }

    fn comment_item_dto(&self, item: &CommentItem) -> Value {
        let avatar = self.proxy_image(&item.member_avatar);
        let emotes: Vec<Value> = item
            .emotes
            .iter()
            .filter_map(|emote| {
                let url = self.proxy_image(&emote.url);
                let size = if emote.size == 2 { 2 } else { 1 };
                (!url.is_empty()).then(|| json!({ "text": emote.text, "url": url, "size": size }))
            })
            .collect();
        // Preserve the URL list RPC contract. Only emit parallel sizes for
        // successfully proxied entries, in the very same order.
        let (pictures, picture_meta): (Vec<_>, Vec<_>) = item
            .pictures
            .iter()
            .filter_map(|pic| {
                let url = self.proxy_image(&pic.url);
                (!url.is_empty()).then(|| (url, json!({"width":pic.width,"height":pic.height})))
            })
            .unzip();
        let replies_preview: Vec<Value> = item
            .replies_preview
            .iter()
            .map(|sub| self.comment_item_dto(sub))
            .collect();
        let mut dto = json!({
            "rpid": item.rpid,
            "root": item.root,
            "parent": item.parent,
            "memberMid": item.member_mid,
            "memberName": item.member_name,
            "memberAvatar": avatar,
            "memberLevel": item.member_level,
            "isUp": item.is_up,
            "isPinned": item.is_pinned,
            "message": item.message,
            "emotes": emotes,
            "pictures": pictures,
            "likeCount": item.like_count,
            "liked": item.liked,
            "upLiked": item.up_liked,
            "replyCount": item.reply_count,
            "ctime": item.ctime,
            "location": item.location,
            "repliesPreview": replies_preview,
        });
        if !picture_meta.is_empty() {
            dto["pictureMeta"] = Value::Array(picture_meta);
        }
        if !item.mentions.is_empty()
            && let Some(obj) = dto.as_object_mut()
        {
            obj.insert("mentions".into(), json!(item.mentions));
        }
        dto
    }

    async fn detail(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?;
        let defer_relation = payload
            .get("deferRelation")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        match self.source.detail_with_options(video_id, !defer_relation).await {
            Ok(detail) => {
                let dto = self.video_detail_dto(&detail)?;
                self.remember_detail(video_id, detail);
                Ok(dto)
            }
            Err(err) => {
                // Airplane-mode / offline fallback from completed local offline records!
                let completed = {
                    let store = self.store.lock().expect("store lock poisoned");
                    self.downloads.lookup_completed_by_video(&store, video_id)
                };
                if let Some(first) = completed.first() {
                    let cover = first
                        .cover_path
                        .as_deref()
                        .and_then(|path| self.gateway.register(path, "image/jpeg").ok())
                        .unwrap_or_default();
                    let parts: Vec<Value> = completed
                        .iter()
                        .enumerate()
                        .map(|(idx, entry)| {
                            json!({
                                "id": entry.record.part_id,
                                "cid": entry.record.part_id.parse::<u64>().unwrap_or(0),
                                "page": idx + 1,
                                "title": if entry.record.part_title.trim().is_empty() {
                                    format!("P{}", idx + 1)
                                } else {
                                    entry.record.part_title.clone()
                                },
                                "durationMs": entry.record.duration_ms,
                            })
                        })
                        .collect();
                    return Ok(json!({
                        "id": first.record.video_id,
                        "bvid": first.record.video_id,
                        "aid": first.record.aid,
                        "title": first.record.title,
                        "creator": first.record.creator,
                        "authorId": first.record.author_id,
                        "authorAvatar": Value::Null,
                        "durationMs": first.record.duration_ms,
                        "playCount": 0,
                        "danmakuCount": 0,
                        "pubdate": Value::Null,
                        "rcmdReason": Value::Null,
                        "editorialNote": Value::Null,
                        "coverResourceId": cover,
                        "tone": "blue",
                        "description": "离线缓存内容",
                        "parts": parts,
                        "stats": Value::Null,
                        "relation": Value::Null,
                        "season": Value::Null,
                        "offline": true,
                    }));
                }
                Err(err.into())
            }
        }
    }

    async fn video_relation(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = payload
            .get("videoId")
            .or_else(|| payload.get("bvid"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or(HostError::InvalidPayload)?;
        let mut author_id = optional_string_or_u64(payload, "authorId")
            .or_else(|| optional_string_or_u64(payload, "upMid"));
        if author_id.is_none() {
            let state = self.state.lock().expect("state lock poisoned");
            if let Some(detail) = state.videos.get(video_id) {
                author_id = detail
                    .author_id
                    .clone()
                    .or_else(|| detail.summary.author_id.clone());
            }
        }
        let relation = self
            .source
            .video_relation(video_id, author_id.as_deref())
            .await?;
        {
            let mut state = self.state.lock().expect("state lock poisoned");
            if let Some(detail) = state.videos.get_mut(video_id) {
                detail.relation = Some(relation.clone());
            }
        }
        Ok(json!({
            "relation": {
                "liked": relation.liked,
                "coined": relation.coined,
                "favorited": relation.favorited,
                "following": relation.following,
            }
        }))
    }

    fn video_summary_dto(&self, video: &VideoSummary) -> Result<Value, HostError> {
        let cover = self.proxy_image(&video.cover_url);
        let author_avatar = self.proxy_opt_image(video.author_avatar.as_deref());
        Ok(json!({
            "id": video.bvid,
            "bvid": video.bvid,
            "aid": video.aid,
            "title": video.title,
            "creator": video.creator,
            "authorId": video.author_id,
            "authorAvatar": author_avatar,
            "durationMs": video.duration_ms,
            "playCount": video.play_count,
            "danmakuCount": video.danmaku_count,
            "pubdate": video.pubdate,
            "rcmdReason": video.rcmd_reason,
            "editorialNote": video.editorial_note,
            "coverResourceId": cover,
            "tone": "blue",
        }))
    }

    async fn feed_ranking(&self, payload: &Value) -> Result<Value, HostError> {
        let board = payload
            .get("board")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("popular");
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let weekly_number = optional_u64_field(payload, "weeklyNumber")
            .or_else(|| optional_u64_field(payload, "weekly_number"))
            .and_then(|v| u32::try_from(v).ok())
            .filter(|&v| v > 0);
        let feed = self
            .source
            .ranking_board_with_issue(board, page, weekly_number)
            .await?;
        self.remember_summaries(&feed.items);
        let items = feed
            .items
            .iter()
            .map(|item| self.video_summary_dto(item))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({
            "category": feed.category,
            "items": items,
            "page": feed.page,
            "freshIdx": feed.fresh_idx,
            "hasMore": feed.has_more,
            "chartLabel": feed.chart_label,
        }))
    }

    async fn feed_weekly_issues(&self) -> Result<Value, HostError> {
        let issues = self.source.weekly_series_list().await?;
        let items: Vec<Value> = issues
            .into_iter()
            .map(|issue| {
                json!({
                    "number": issue.number,
                    "subject": issue.subject,
                    "name": issue.name,
                    "label": issue.label,
                })
            })
            .collect();
        Ok(json!({ "items": items }))
    }

    fn live_room_summary_dto(&self, room: &LiveRoomSummary) -> Value {
        #[cfg(feature = "test-fixtures")]
        let room = crate::fixture::android_live::summary(&self.config, room);
        let cover = self.proxy_image(&room.cover_url);
        let avatar = self.proxy_image(&room.avatar_url);
        json!({
            "roomId": room.room_id,
            "uid": room.uid,
            "title": room.title,
            "uname": room.uname,
            "avatarUrl": avatar,
            "avatarResourceId": avatar,
            "coverUrl": cover,
            "coverResourceId": cover,
            "online": room.online,
            "areaName": room.area_name,
            "parentAreaName": room.parent_area_name,
            "liveStatus": room.live_status,
        })
    }

    async fn live_areas(&self) -> Result<Value, HostError> {
        let areas = self.source.live_areas().await?;
        let items: Vec<Value> = areas
            .into_iter()
            .map(|area| {
                let sub_areas: Vec<Value> = area
                    .sub_areas
                    .into_iter()
                    .map(|sub| {
                        json!({
                            "id": sub.id,
                            "parentId": sub.parent_id,
                            "name": sub.name,
                            "hot": sub.hot,
                        })
                    })
                    .collect();
                json!({
                    "id": area.id,
                    "name": area.name,
                    "subAreas": sub_areas,
                })
            })
            .collect();
        Ok(json!({ "items": items }))
    }

    async fn live_popular(&self, payload: &Value) -> Result<Value, HostError> {
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let parent_area_id = optional_u64_field(payload, "parentAreaId")
            .or_else(|| optional_u64_field(payload, "parent_area_id"))
            .unwrap_or(0) as u32;
        let area_id = optional_u64_field(payload, "areaId")
            .or_else(|| optional_u64_field(payload, "area_id"))
            .unwrap_or(0) as u32;
        let result = self
            .source
            .live_popular_by_area_and_sub(page, parent_area_id, area_id)
            .await?;
        let items: Vec<Value> = result
            .items
            .iter()
            .map(|room| self.live_room_summary_dto(room))
            .collect();
        Ok(json!({
            "items": items,
            "page": result.page,
            "hasMore": result.has_more,
        }))
    }

    async fn live_followed(&self, payload: &Value) -> Result<Value, HostError> {
        let page = optional_u64_field(payload, "page").unwrap_or(1).max(1) as u32;
        let result = self.source.live_followed(page).await?;
        let items: Vec<Value> = result
            .items
            .iter()
            .map(|room| self.live_room_summary_dto(room))
            .collect();
        Ok(json!({
            "items": items,
            "page": result.page,
            "hasMore": result.has_more,
        }))
    }

    async fn live_room_detail(&self, payload: &Value) -> Result<Value, HostError> {
        let room_id = optional_u64_field(payload, "roomId")
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let detail = self.source.live_room_detail(room_id).await?;
        #[cfg(feature = "test-fixtures")]
        let detail = crate::fixture::android_live::detail(&self.config, detail);
        let cover = self.proxy_image(&detail.cover_url);
        let avatar = self.proxy_image(&detail.avatar_url);
        let keyframe = self.proxy_opt_image(detail.keyframe_url.as_deref());
        Ok(json!({
            "roomId": detail.room_id,
            "shortId": detail.short_id,
            "uid": detail.uid,
            "title": detail.title,
            "uname": detail.uname,
            "avatarUrl": avatar,
            "avatarResourceId": avatar,
            "coverUrl": cover,
            "coverResourceId": cover,
            "keyframeUrl": keyframe,
            "areaName": detail.area_name,
            "online": detail.online,
            "liveStatus": detail.live_status,
            "description": detail.description,
            "liveStartTs": detail.live_start_ts,
            "following": detail.following,
        }))
    }

    async fn live_play_info(&self, payload: &Value) -> Result<Value, HostError> {
        const MAX_PRIMARY_LIVE_LINES: usize = 4;
        const MAX_COMPAT_LIVE_LINES: usize = 2;
        const MAX_LIVE_PLAY_LINES: usize = 6;
        let room_id = optional_u64_field(payload, "roomId")
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let qn = optional_u64_field(payload, "qn").map(|v| v as u32);
        #[cfg(feature = "test-fixtures")]
        if crate::fixture::android_live::enabled(&self.config) {
            return crate::fixture::android_live::play_info(
                &self.config.data_dir,
                &self.gateway,
                &self.live_sources,
                room_id,
                qn,
            );
        }
        let info = self.source.live_play_info(room_id, qn).await?;

        struct PlannedLine {
            stream_kind: String,
            codec: String,
            url: String,
            is_compat: bool,
        }

        let candidates: Vec<miaobb_native_core::domain::catalog::LivePlayCandidate> =
            if !info.candidates.is_empty() {
                info.candidates.clone()
            } else if !info.urls.is_empty() {
                vec![miaobb_native_core::domain::catalog::LivePlayCandidate {
                    stream_kind: info.stream_kind.clone(),
                    codec: "avc".to_owned(),
                    urls: info.urls.clone(),
                }]
            } else {
                Vec::new()
            };

        let mut planned: Vec<PlannedLine> = Vec::new();
        let mut seen_urls: HashSet<String> = HashSet::new();

        if let Some(primary) = candidates.first() {
            let primary_kind = if primary.stream_kind.trim().is_empty() {
                info.stream_kind.clone()
            } else {
                primary.stream_kind.clone()
            };
            let primary_codec = if primary.codec.trim().is_empty() {
                "avc".to_owned()
            } else {
                primary.codec.clone()
            };
            for raw in &primary.urls {
                let trimmed = raw.trim().to_owned();
                if !trimmed.is_empty() && seen_urls.insert(trimmed.clone()) {
                    planned.push(PlannedLine {
                        stream_kind: primary_kind.clone(),
                        codec: primary_codec.clone(),
                        url: trimmed,
                        is_compat: false,
                    });
                    if planned.len() >= MAX_PRIMARY_LIVE_LINES {
                        break;
                    }
                }
            }
        }

        if candidates.len() > 1 && planned.len() < MAX_LIVE_PLAY_LINES {
            let mut compat_groups: Vec<&miaobb_native_core::domain::catalog::LivePlayCandidate> =
                candidates.iter().skip(1).collect();
            compat_groups.sort_by_key(|c| match (c.stream_kind.as_str(), c.codec.as_str()) {
                ("hls-ts", "avc") => 0u8,
                ("hls-fmp4", "hevc") | ("hls-fmp4", _) => 1u8,
                ("hls-ts", _) => 2u8,
                ("flv", "avc") => 3u8,
                _ => 4u8,
            });
            let mut compat_added = 0usize;
            for pass in 0..MAX_COMPAT_LIVE_LINES {
                for cand in &compat_groups {
                    if compat_added >= MAX_COMPAT_LIVE_LINES || planned.len() >= MAX_LIVE_PLAY_LINES
                    {
                        break;
                    }
                    let Some(raw) = cand.urls.get(pass) else {
                        continue;
                    };
                    let trimmed = raw.trim().to_owned();
                    if !trimmed.is_empty() && seen_urls.insert(trimmed.clone()) {
                        let codec = if cand.codec.trim().is_empty() {
                            "avc".to_owned()
                        } else {
                            cand.codec.clone()
                        };
                        planned.push(PlannedLine {
                            stream_kind: cand.stream_kind.clone(),
                            codec,
                            url: trimmed,
                            is_compat: true,
                        });
                        compat_added += 1;
                    }
                }
            }
        }

        let primary_urls: Vec<String> = if let Some(first) = planned.first() {
            planned
                .iter()
                .filter(|item| {
                    !item.is_compat
                        && item.stream_kind == first.stream_kind
                        && item.codec == first.codec
                })
                .map(|item| item.url.clone())
                .collect()
        } else {
            Vec::new()
        };

        let mut lines: Vec<Value> = Vec::new();
        let mut all_proxied: Vec<String> = Vec::new();
        let mut line_registrations: Vec<(String, String)> = Vec::new();
        for (idx, item) in planned.into_iter().enumerate() {
            let is_hls = item.stream_kind.starts_with("hls");
            let proxied = if is_hls {
                if idx == 0 && primary_urls.len() > 1 {
                    self.gateway
                        .register_live_hls(&primary_urls)
                        .map_err(|e| HostError::Media(e.to_string()))?
                } else {
                    self.gateway
                        .register_live_hls(&[item.url])
                        .map_err(|e| HostError::Media(e.to_string()))?
                }
            } else if idx == 0 && primary_urls.len() > 1 {
                self.gateway
                    .register_remote_with_fallbacks(&primary_urls, "video/x-flv", None)
                    .map_err(|e| HostError::Media(e.to_string()))?
            } else {
                self.gateway
                    .register_remote_with_fallbacks(&[item.url], "video/x-flv", None)
                    .map_err(|e| HostError::Media(e.to_string()))?
            };
            let line_sid = Uuid::new_v4().to_string();
            let label = if idx == 0 {
                "主线".to_owned()
            } else if item.is_compat {
                format!("兼容线路 {}", idx + 1)
            } else {
                format!("线路 {}", idx + 1)
            };
            all_proxied.push(proxied.clone());
            line_registrations.push((line_sid.clone(), proxied.clone()));
            lines.push(json!({
                "index": idx,
                "label": label,
                "sourceId": line_sid,
                "streamUrl": proxied,
                "streamKind": item.stream_kind,
                "codec": item.codec,
            }));
        }

        let (source_id, stream_url) =
            if let Some((first_sid, first_url)) = line_registrations.first() {
                let mut guard = self
                    .live_sources
                    .lock()
                    .expect("live_sources lock poisoned");
                guard.insert(first_sid.clone(), all_proxied.clone());
                for (line_sid, proxied) in line_registrations.iter().skip(1) {
                    guard.insert(line_sid.clone(), vec![proxied.clone()]);
                }
                (first_sid.clone(), first_url.clone())
            } else {
                (String::new(), String::new())
            };

        Ok(json!({
            "sourceId": source_id,
            "roomId": info.room_id,
            "currentQn": info.current_qn,
            "acceptQn": info.accept_qn,
            "streamKind": info.stream_kind,
            "streamUrl": stream_url,
            "lines": lines,
        }))
    }

    fn live_release_play(&self, payload: &Value) -> Result<Value, HostError> {
        let mut target_ids: Vec<String> = Vec::new();
        if let Some(single) = payload
            .get("sourceId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            target_ids.push(single.to_owned());
        }
        if let Some(arr) = payload.get("sourceIds").and_then(Value::as_array) {
            for entry in arr {
                if let Some(sid) = entry.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    if !target_ids.iter().any(|existing| existing == sid) {
                        target_ids.push(sid.to_owned());
                    }
                }
            }
        }
        if target_ids.is_empty() {
            return Err(HostError::InvalidPayload);
        }

        let urls_to_release: Vec<String> = {
            let mut guard = self
                .live_sources
                .lock()
                .expect("live_sources lock poisoned");
            let mut collected: HashSet<String> = HashSet::new();
            for sid in &target_ids {
                if let Some(urls) = guard.remove(sid) {
                    collected.extend(urls);
                }
            }
            if !collected.is_empty() {
                guard.retain(|_, urls| {
                    urls.retain(|u| !collected.contains(u));
                    !urls.is_empty()
                });
            }
            collected.into_iter().collect()
        };

        let mut released_count: usize = 0;
        for url in urls_to_release {
            if self.gateway.unregister_live_hls(&url) || self.gateway.unregister(&url) {
                released_count += 1;
            }
        }
        Ok(json!({
            "released": released_count > 0,
            "releasedCount": released_count,
        }))
    }

    async fn live_danmu_info(&self, payload: &Value) -> Result<Value, HostError> {
        let room_id = optional_u64_field(payload, "roomId")
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let info = self.source.live_danmu_info(room_id).await?;
        Ok(json!(info))
    }

    async fn live_send_danmaku(&self, payload: &Value) -> Result<Value, HostError> {
        let room_id = optional_u64_field(payload, "roomId")
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let msg = string_field(payload, "msg")?.trim();
        if msg.is_empty() || msg.chars().count() > 40 {
            return Err(HostError::InvalidInput(
                "live danmaku message must be 1..=40 characters".into(),
            ));
        }
        let color = optional_u64_field(payload, "color").map(|v| v as u32);
        let mode = optional_u64_field(payload, "mode").map(|v| v as u8);
        self.source
            .live_send_danmaku(room_id, msg, color, mode)
            .await?;
        Ok(json!({ "sent": true }))
    }

    async fn history_report_progress(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let cid = optional_u64_field(payload, "cid")
            .filter(|&v| v > 0)
            .ok_or(HostError::InvalidPayload)?;
        let played_time_sec = payload
            .get("playedTimeSec")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
            .unwrap_or(0);
        let ended = payload
            .get("ended")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut aid = optional_u64_field(payload, "aid").filter(|&v| v > 0);
        if aid.is_none() {
            let state = self.state.lock().expect("state lock poisoned");
            aid = state
                .videos
                .get(video_id)
                .and_then(|detail| detail.aid.or(detail.summary.aid))
                .or_else(|| state.video_aids.get(video_id).copied());
        }
        let reported = self
            .source
            .report_heartbeat(video_id, aid, cid, played_time_sec, ended)
            .await?;
        Ok(json!({ "reported": reported }))
    }

    fn download_record_dto(&self, rec: &OfflineDownloadRecord) -> Value {
        let cover_resource_id = self
            .downloads
            .cover_path_for(rec)
            .and_then(|path| self.gateway.register(&path, "image/jpeg").ok())
            .unwrap_or_else(|| self.proxy_image(&rec.cover_url));
        let mut val = json!(rec);
        if let Some(obj) = val.as_object_mut() {
            obj.insert("coverResourceId".into(), json!(cover_resource_id));
        }
        val
    }

    fn downloads_list(&self) -> Result<Value, HostError> {
        let state = {
            let store = self.store.lock().expect("store lock poisoned");
            self.downloads
                .load_state(&store)
                .map_err(HostError::Storage)?
        };
        let total_bytes = self.downloads.total_used_bytes(&state);
        let items: Vec<Value> = state
            .items
            .iter()
            .map(|rec| self.download_record_dto(rec))
            .collect();
        Ok(json!({
            "items": items,
            "totalBytes": total_bytes,
            "quotaBytes": state.quota_bytes,
        }))
    }

    async fn downloads_start(&self, payload: &Value) -> Result<Value, HostError> {
        let video_id = string_field(payload, "videoId")?.trim().to_owned();
        if video_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let mode = match payload
            .get("mode")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("video")
        {
            "audio" => "audio".to_owned(),
            _ => "video".to_owned(),
        };
        let quality = optional_u64_field(payload, "quality").unwrap_or(80) as u32;
        let audio_quality = optional_u64_field(payload, "audioQuality").map(|v| v as u32);
        let mut part_id = optional_string_or_u64(payload, "partId").unwrap_or_default();
        let mut title = payload
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let mut part_title = payload
            .get("partTitle")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let mut creator = payload
            .get("creator")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let mut author_id = optional_string_or_u64(payload, "authorId");
        let mut cover_url = payload
            .get("coverUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let mut duration_ms = optional_u64_field(payload, "durationMs").unwrap_or(0);
        let mut aid = optional_u64_field(payload, "aid").filter(|&v| v > 0);

        if cover_url.starts_with("http://127.0.0.1:")
            && let Some(raw) = self.gateway.remote_url_for(&cover_url)
        {
            cover_url = raw;
        }

        // Fill missing metadata from HostState or source.detail
        let cached_detail = self
            .state
            .lock()
            .expect("state lock poisoned")
            .videos
            .get(&video_id)
            .cloned();
        let detail =
            if part_id.is_empty() || title.is_empty() || duration_ms == 0 || cover_url.is_empty() {
                match cached_detail {
                    Some(d) => Some(d),
                    None => match self.source.detail(&video_id).await {
                        Ok(d) => {
                            self.remember_detail(&video_id, d.clone());
                            Some(d)
                        }
                        Err(_) => None,
                    },
                }
            } else {
                cached_detail
            };
        if let Some(d) = detail {
            if part_id.is_empty()
                && let Some(first_part) = d.parts.first()
            {
                part_id = first_part.cid.to_string();
                if part_title.is_empty() {
                    part_title = first_part.title.clone();
                }
                if duration_ms == 0 {
                    duration_ms = first_part.duration_ms;
                }
            } else if let Some(found_part) = d.parts.iter().find(|p| p.cid.to_string() == part_id) {
                if part_title.is_empty() {
                    part_title = found_part.title.clone();
                }
                if duration_ms == 0 {
                    duration_ms = found_part.duration_ms;
                }
            }
            if title.is_empty() {
                title = d.summary.title.clone();
            }
            if creator.is_empty() {
                creator = d.summary.creator.clone();
            }
            if author_id.is_none() {
                author_id = d.author_id.or(d.summary.author_id);
            }
            if cover_url.is_empty() {
                cover_url = d.summary.cover_url.clone();
            }
            if duration_ms == 0 {
                duration_ms = d.summary.duration_ms;
            }
            if aid.is_none() {
                aid = d.aid.or(d.summary.aid);
            }
        }
        if part_id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        if title.is_empty() {
            title = video_id.clone();
        }
        let id = offline_entry_id(&video_id, &part_id);
        let record = OfflineDownloadRecord {
            id,
            video_id,
            part_id,
            aid,
            title,
            part_title,
            creator,
            author_id,
            duration_ms,
            cover_url: normalize_image_url(cover_url),
            cover_file: None,
            mode,
            quality,
            audio_quality,
            video_mime: "video/mp4".into(),
            audio_mime: "audio/mp4".into(),
            status: "queued".into(),
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bytes_per_sec: 0,
            error: None,
            created_at: 0,
            updated_at: 0,
        };
        let saved = self
            .downloads
            .enqueue_or_update(self.store.clone(), self.source.clone(), record)
            .map_err(HostError::InvalidInput)?;
        Ok(self.download_record_dto(&saved))
    }

    async fn downloads_pause(&self, payload: &Value) -> Result<Value, HostError> {
        let id = string_field(payload, "id")?.trim();
        if id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let item = self
            .downloads
            .pause(self.store.clone(), id)
            .await
            .map_err(HostError::Storage)?;
        Ok(json!({
            "paused": item.is_some(),
            "item": item.as_ref().map(|r| self.download_record_dto(r)),
        }))
    }

    fn downloads_resume(&self, payload: &Value) -> Result<Value, HostError> {
        let id = string_field(payload, "id")?.trim();
        if id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let item = self
            .downloads
            .resume(self.store.clone(), self.source.clone(), id)
            .map_err(HostError::InvalidInput)?;
        Ok(json!({
            "resumed": item.is_some(),
            "item": item.as_ref().map(|r| self.download_record_dto(r)),
        }))
    }

    async fn downloads_cancel(&self, payload: &Value) -> Result<Value, HostError> {
        let id = string_field(payload, "id")?.trim();
        if id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let removed = self
            .downloads
            .cancel_or_remove(self.store.clone(), id)
            .await
            .map_err(HostError::Storage)?;
        Ok(json!({ "removed": removed }))
    }

    async fn downloads_remove(&self, payload: &Value) -> Result<Value, HostError> {
        self.downloads_cancel(payload).await
    }

    async fn downloads_clear_all(&self) -> Result<Value, HostError> {
        let cleared_bytes = self
            .downloads
            .clear_all(self.store.clone())
            .await
            .map_err(HostError::Storage)?;
        Ok(json!({ "clearedBytes": cleared_bytes }))
    }

    fn downloads_set_quota(&self, payload: &Value) -> Result<Value, HostError> {
        let quota_bytes =
            optional_u64_field(payload, "quotaBytes").ok_or(HostError::InvalidPayload)?;
        let state = {
            let store = self.store.lock().expect("store lock poisoned");
            self.downloads
                .set_quota(&store, quota_bytes)
                .map_err(HostError::Storage)?
        };
        let total_bytes = self.downloads.total_used_bytes(&state);
        let items: Vec<Value> = state
            .items
            .iter()
            .map(|rec| self.download_record_dto(rec))
            .collect();
        Ok(json!({
            "quotaBytes": state.quota_bytes,
            "totalBytes": total_bytes,
            "items": items,
        }))
    }

    fn video_detail_dto(&self, detail: &VideoDetail) -> Result<Value, HostError> {
        let mut summary = self.video_summary_dto(&detail.summary)?;
        let author_avatar = self.proxy_opt_image(
            detail
                .author_avatar
                .as_deref()
                .or(detail.summary.author_avatar.as_deref()),
        );
        let object = summary.as_object_mut().expect("summary is an object");
        object.insert("description".into(), json!(detail.description));
        object.insert("aid".into(), json!(detail.aid.or(detail.summary.aid)));
        object.insert(
            "authorId".into(),
            json!(
                detail
                    .author_id
                    .as_deref()
                    .or(detail.summary.author_id.as_deref())
            ),
        );
        object.insert("authorAvatar".into(), json!(author_avatar));
        object.insert(
            "pubdate".into(),
            json!(detail.pubdate.or(detail.summary.pubdate)),
        );
        object.insert(
            "stats".into(),
            json!(detail.stats.as_ref().map(|stats| json!({
                "view": stats.view,
                "like": stats.like,
                "coin": stats.coin,
                "favorite": stats.favorite,
                "reply": stats.reply,
                "danmaku": stats.danmaku,
                "share": stats.share,
            }))),
        );
        object.insert(
            "relation".into(),
            json!(detail.relation.as_ref().map(|relation| json!({
                "liked": relation.liked,
                "coined": relation.coined,
                "favorited": relation.favorited,
                "following": relation.following,
            }))),
        );
        object.insert(
            "parts".into(),
            json!(
                detail
                    .parts
                    .iter()
                    .map(|part| json!({
                        "id": part.cid.to_string(),
                        "title": part.title,
                        "durationMs": part.duration_ms,
                    }))
                    .collect::<Vec<_>>()
            ),
        );
        let season_dto = detail.season.as_ref().map(|season| {
            let cover = self.proxy_opt_image(season.cover_url.as_deref());
            let sections: Vec<Value> = season
                .sections
                .iter()
                .map(|section| {
                    let episodes: Vec<Value> = section
                        .episodes
                        .iter()
                        .map(|ep| {
                            let ep_cover = self.proxy_image(&ep.cover_url);
                            json!({
                                "epId": ep.ep_id,
                                "aid": ep.aid,
                                "videoId": ep.bvid,
                                "partId": ep.cid.to_string(),
                                "title": ep.title,
                                "durationMs": ep.duration_ms,
                                "coverResourceId": ep_cover,
                                "badge": ep.badge,
                                "isPgc": ep.is_pgc,
                            })
                        })
                        .collect();
                    json!({
                        "sectionId": section.section_id,
                        "title": section.title,
                        "episodes": episodes,
                    })
                })
                .collect();
            json!({
                "seasonId": season.season_id,
                "title": season.title,
                "coverResourceId": cover,
                "epCount": season.ep_count,
                "sections": sections,
            })
        });
        object.insert("season".into(), json!(season_dto));
        let staff_dto: Vec<Value> = if detail.staff.len() > 1 {
            detail
                .staff
                .iter()
                .map(|member| {
                    let avatar = self.proxy_image(&member.avatar_url);
                    json!({
                        "mid": member.mid,
                        "title": member.title,
                        "name": member.name,
                        "avatarUrl": avatar,
                        "follower": member.follower,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        object.insert("staff".into(), json!(staff_dto));
        let pgc_dto = detail.pgc.as_ref().map(|pgc| {
            let mut cloned = pgc.clone();
            if cloned.seasons.len() > 1 {
                for season_ref in &mut cloned.seasons {
                    season_ref.cover_url = self.proxy_image(&season_ref.cover_url);
                }
            } else {
                cloned.seasons.clear();
            }
            cloned
        });
        object.insert("pgc".into(), json!(pgc_dto));
        Ok(summary)
    }

    fn favorite_video_dto(&self, video: &StoredFavoriteVideo) -> Result<Value, HostError> {
        let cover = self.proxy_image(&video.cover_url);
        Ok(json!({
            "id": video.id,
            "bvid": video.bvid,
            "title": video.title,
            "creator": video.creator,
            "durationMs": video.duration_ms,
            "coverResourceId": cover,
        }))
    }

    fn create_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let parent = string_field(payload, "parentId")?;
        let name = string_field(payload, "name")?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let node_id = tree
            .create_folder(parent, name)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        store
            .save_favorites(&tree)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "nodeId": node_id, "revision": self.next_revision() }))
    }

    async fn favorite_video(&self, payload: &Value, add: bool) -> Result<Value, HostError> {
        let folder = string_field(payload, "folderId")?;
        let video = string_field(payload, "videoId")?;
        let summary = if add {
            let cached_summary = {
                let state = self.state.lock().expect("state lock poisoned");
                state
                    .videos
                    .get(video)
                    .map(|detail| detail.summary.clone())
                    .or_else(|| state.video_summaries.get(video).cloned())
            };
            let resolved = match cached_summary {
                Some(summary) => summary,
                None => {
                    let payload_title = payload
                        .get("title")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|title| !title.is_empty());
                    if let Some(title) = payload_title {
                        let cover_url = payload
                            .get("coverUrl")
                            .or_else(|| payload.get("coverResourceId"))
                            .and_then(Value::as_str)
                            .and_then(|candidate| self.resolve_raw_cover_url(candidate))
                            .unwrap_or_default();
                        let creator = payload
                            .get("creator")
                            .or_else(|| payload.get("authorName"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .unwrap_or("")
                            .to_owned();
                        VideoSummary {
                            bvid: video.to_owned(),
                            title: title.to_owned(),
                            creator,
                            duration_ms: optional_u64_field(payload, "durationMs").unwrap_or(0),
                            play_count: optional_u64_field(payload, "playCount").unwrap_or(0),
                            cover_url,
                            aid: optional_u64_field(payload, "aid"),
                            author_id: optional_string_or_u64(payload, "authorId"),
                            author_avatar: None,
                            danmaku_count: None,
                            pubdate: None,
                            rcmd_reason: None,
                            editorial_note: None,
                        }
                    } else {
                        let detail = self.source.detail(video).await?;
                        let summary = detail.summary.clone();
                        self.remember_detail(video, detail);
                        summary
                    }
                }
            };
            Some(resolved)
        } else {
            None
        };
        let mut store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let result = if add {
            tree.add_video(folder, video)
        } else {
            tree.remove_video(folder, video)
        };
        result.map_err(|error| HostError::Favorite(error.to_string()))?;
        if let Some(summary) = summary {
            videos.retain(|item| item.id != video);
            videos.push(StoredFavoriteVideo {
                id: video.into(),
                bvid: summary.bvid.clone(),
                title: summary.title.clone(),
                creator: summary.creator.clone(),
                duration_ms: summary.duration_ms,
                cover_url: summary.cover_url.clone(),
            });
        } else {
            retain_referenced_videos(&tree, &mut videos);
        }
        store
            .save_favorite_state(&tree, &videos)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn rename_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let node = string_field(payload, "nodeId")?;
        let name = string_field(payload, "name")?;
        let store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        tree.rename_folder(node, name)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        store
            .save_favorites(&tree)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn delete_folder(&self, payload: &Value) -> Result<Value, HostError> {
        let node = string_field(payload, "nodeId")?;
        let mut store = self.store.lock().expect("storage lock poisoned");
        let mut tree = store
            .load_favorites()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let mut videos = store
            .load_favorite_videos()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        tree.delete_folder(node)
            .map_err(|error| HostError::Favorite(error.to_string()))?;
        retain_referenced_videos(&tree, &mut videos);
        store
            .save_favorite_state(&tree, &videos)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "revision": self.next_revision() }))
    }

    fn library_export_json(&self) -> Result<Value, HostError> {
        let exported = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .export_library_json()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({
            "filename": exported.filename,
            "mimeType": exported.mime_type,
            "content": exported.content,
            "stats": {
                "folders": exported.stats.folders,
                "videos": exported.stats.videos,
                "bookmarks": exported.stats.bookmarks,
                "audioScenes": exported.stats.audio_scenes,
            },
        }))
    }

    fn library_export_m3u8(&self, payload: &Value) -> Result<Value, HostError> {
        let node_id = string_field(payload, "nodeId")?;
        let exported = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .export_folder_m3u8(node_id)
            .map_err(|error| match error {
                StorageError::NotFound(message) => HostError::Favorite(message),
                other => HostError::Storage(other.to_string()),
            })?;
        Ok(json!({
            "filename": exported.filename,
            "mimeType": exported.mime_type,
            "content": exported.content,
            "count": exported.count,
        }))
    }

    fn library_import_json(&self, payload: &Value) -> Result<Value, HostError> {
        let content = payload
            .get("content")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                HostError::InvalidBackupFormat("backup content must be a string".into())
            })?;
        let mode = match payload.get("mode").and_then(Value::as_str) {
            None | Some("merge") => LibraryImportMode::Merge,
            Some("subfolder") => LibraryImportMode::Subfolder,
            Some(_) => return Err(HostError::InvalidPayload),
        };
        let summary = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .import_library_json(content, mode)
            .map_err(|error| match error {
                StorageError::InvalidBackupFormat(message) => {
                    HostError::InvalidBackupFormat(message)
                }
                other => HostError::Storage(other.to_string()),
            })?;
        let revision = self.next_revision();
        Ok(json!({
            "importedFolders": summary.imported_folders,
            "importedVideos": summary.imported_videos,
            "importedBookmarks": summary.imported_bookmarks,
            "importedAudioScenes": summary.imported_audio_scenes,
            "skippedDuplicates": summary.skipped_duplicates,
            "revision": revision,
        }))
    }

    fn queue_get_saved(&self) -> Result<Value, HostError> {
        let mut saved = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_saved_queue()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        for item in &mut saved.items {
            if let Some(cover) = item.cover_id.as_deref()
                && (cover.starts_with("https://")
                    || cover.starts_with("http://")
                    || cover.starts_with("//"))
            {
                let proxied = self.proxy_image(cover);
                item.cover_id = (!proxied.is_empty()).then_some(proxied);
            }
        }
        serde_json::to_value(saved).map_err(HostError::InvalidRequest)
    }

    fn queue_save(&self, payload: &Value) -> Result<Value, HostError> {
        let restore_enabled = {
            let store = self.store.lock().expect("storage lock poisoned");
            let loaded = store
                .load_settings()
                .map_err(|error| HostError::Storage(error.to_string()))?;
            loaded
                .extra
                .get("enablePlayQueue")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                && loaded
                    .extra
                    .get("restoreQueueOnLaunch")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
        };
        // Law 5 strict zero-persistence invariant: when enablePlayQueue or
        // restoreQueueOnLaunch is OFF (default), refuse / no-op cleanly so
        // zero queue state is written to disk.
        if !restore_enabled {
            return Ok(json!({ "savedCount": 0 }));
        }
        let mut state: SavedQueueState =
            serde_json::from_value(payload.clone()).map_err(|_| HostError::InvalidPayload)?;
        for item in &mut state.items {
            let resolved_cover = item
                .cover_id
                .as_deref()
                .and_then(|c| self.resolve_raw_cover_url(c))
                .or_else(|| {
                    let guard = self.state.lock().expect("state lock poisoned");
                    guard.cover_urls.get(&item.video_id).cloned()
                })
                .or_else(|| {
                    item.cover_id
                        .as_deref()
                        .map(str::trim)
                        .filter(|c| {
                            !c.is_empty()
                                && !c.starts_with(self.gateway.origin())
                                && !c.starts_with("http://127.0.0.1:")
                                && !c.starts_with("http://localhost:")
                        })
                        .map(str::to_owned)
                });
            item.cover_id = resolved_cover;
        }
        let saved_count = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .save_saved_queue(&state)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "savedCount": saved_count }))
    }

    fn queue_clear_saved(&self) -> Result<Value, HostError> {
        let cleared = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .clear_saved_queue()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "cleared": cleared }))
    }

    fn audio_scenes_list(&self) -> Result<Value, HostError> {
        let items = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_audio_scenes()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "items": items }))
    }

    fn audio_scenes_save(&self, payload: &Value) -> Result<Value, HostError> {
        let input: AudioSceneSaveInput =
            serde_json::from_value(payload.clone()).map_err(|_| HostError::InvalidPayload)?;
        let (item, items) = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .save_audio_scene(input)
            .map_err(|error| match error {
                StorageError::InvalidInput(msg) | StorageError::LimitExceeded(msg) => {
                    HostError::InvalidInput(msg)
                }
                other => HostError::Storage(other.to_string()),
            })?;
        Ok(json!({ "item": item, "items": items }))
    }

    fn audio_scenes_remove(&self, payload: &Value) -> Result<Value, HostError> {
        let id = string_field(payload, "id")?.trim();
        if id.is_empty() {
            return Err(HostError::InvalidPayload);
        }
        let (removed, items) = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .remove_audio_scene(id)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        Ok(json!({ "removed": removed, "items": items }))
    }

    async fn diagnostics_summary(&self) -> Result<Value, HostError> {
        // Strictly allowlisted privacy-safe summary: NEVER includes cookies, SESSDATA, tokens,
        // user IDs, nicknames, raw User-Agent, or filesystem paths.
        let storage_bytes = self
            .cache
            .size_bytes()
            .unwrap_or(0)
            .saturating_add(self.image_cache.size_bytes().unwrap_or(0));
        let counts = self
            .store
            .lock()
            .expect("storage lock poisoned")
            .load_diagnostics_counts()
            .map_err(|error| HostError::Storage(error.to_string()))?;
        let safe_platform: String = self
            .config
            .platform
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
            .take(32)
            .collect();
        let platform = if safe_platform.is_empty() {
            "unknown"
        } else {
            safe_platform.as_str()
        };
        Ok(json!({
            "appName": crate::app_name(self.config.source_mode.as_deref() == Some("fixture")),
            "appVersion": env!("CARGO_PKG_VERSION"),
            "platform": platform,
            "arch": std::env::consts::ARCH,
            "storageBytes": storage_bytes,
            "counts": {
                "folders": counts.folders,
                "favoriteVideos": counts.favorite_videos,
                "watchHistory": counts.watch_history,
                "bookmarks": counts.bookmarks,
                "audioScenes": counts.audio_scenes,
                "localLyrics": counts.local_lyrics,
            },
            "plugins": [],
        }))
    }

    fn update_settings(&self, payload: &Value) -> Result<Value, HostError> {
        let store = self.store.lock().expect("storage lock poisoned");
        let mut settings = store
            .load_settings()
            .map_err(|error| HostError::Storage(error.to_string()))?;

        if let Some(value) = payload.get("resumePlayback").and_then(Value::as_bool) {
            settings.resume_playback = value;
        }

        if let Some(value) = payload.get("followSystem").and_then(Value::as_bool) {
            settings.follow_system = value;
        }

        // Old clients combined history and trending in one switch. Snapshot the
        // inherited history preference before the trending switch first changes.
        if payload["showSearchDiscovery"].is_boolean()
            && !settings.extra.contains_key("showSearchHistory")
        {
            let history = settings.extra.get("showSearchDiscovery") != Some(&Value::Bool(false));
            settings
                .extra
                .insert("showSearchHistory".into(), json!(history));
        }
        for &key in SETTINGS_EXTRA_KEYS {
            if let Some(value) = payload.get(key) {
                if value.is_null() {
                    settings.extra.remove(key);
                } else if is_bool_settings_key(key) {
                    if let Some(flag) = value.as_bool() {
                        settings.extra.insert(key.to_owned(), json!(flag));
                    }
                } else if key == "lastFeedCategory" {
                    if let Some(category) = value.as_str().filter(|v| is_valid_feed_category(v)) {
                        settings.extra.insert(key.to_owned(), json!(category));
                    }
                } else if key == "glassMode" {
                    if matches!(
                        value.as_str(),
                        Some("auto" | "liquid" | "liquidPerformance" | "blur" | "tint")
                    ) {
                        settings.extra.insert(key.to_owned(), value.clone());
                    }
                } else if key == "mobileNavPosition" {
                    if let Some(pos) = value.as_str().filter(|v| is_valid_mobile_nav_position(v)) {
                        settings.extra.insert(key.to_owned(), json!(pos));
                    }
                } else if key == "preferredVideoQuality" {
                    if let Some(pref) = value.as_str().filter(|v| is_valid_video_quality_pref(v)) {
                        settings.extra.insert(key.to_owned(), json!(pref));
                    }
                } else if matches!(
                    key,
                    "preferredVideoQualityWifi" | "preferredVideoQualityCellular"
                ) {
                    if let Some(pref) = value
                        .as_str()
                        .filter(|v| is_valid_network_video_quality_pref(v))
                    {
                        let normalized = if pref == "2160p" { "highest" } else { pref };
                        settings.extra.insert(key.to_owned(), json!(normalized));
                    }
                } else if key == "preferredAudioQuality" {
                    if let Some(pref) = value.as_str().filter(|v| is_valid_audio_quality_pref(v)) {
                        settings.extra.insert(key.to_owned(), json!(pref));
                    }
                } else if key == "preferredLiveQuality" {
                    if let Some(qn) = value.as_u64().filter(|&v| is_valid_live_quality_pref(v)) {
                        settings.extra.insert(key.to_owned(), json!(qn));
                    }
                } else if key == "danmaku" {
                    if let Some(incoming) = value.as_object() {
                        let mut merged = settings
                            .extra
                            .get("danmaku")
                            .and_then(Value::as_object)
                            .cloned()
                            .unwrap_or_default();
                        for (k, v) in incoming {
                            merged.insert(k.clone(), v.clone());
                        }
                        settings
                            .extra
                            .insert(key.to_owned(), sanitize_danmaku_object(&merged));
                    }
                } else {
                    settings.extra.insert(key.to_owned(), value.clone());
                }
            }
        }

        // Bidirectional alias sync: autoPlayNext <-> autoNext
        match payload.get("autoPlayNext") {
            Some(Value::Null) => {
                if payload.get("autoNext").and_then(Value::as_bool).is_none() {
                    settings.extra.remove("autoNext");
                }
            }
            Some(value) if value.is_boolean() => {
                settings.extra.insert("autoNext".into(), value.clone());
            }
            _ => match payload.get("autoNext") {
                Some(Value::Null) => {
                    settings.extra.remove("autoPlayNext");
                }
                Some(value) if value.is_boolean() => {
                    settings.extra.insert("autoPlayNext".into(), value.clone());
                }
                _ => {}
            },
        }

        // Bidirectional alias sync: showSubtitles <-> subtitleEnabled
        match payload.get("showSubtitles") {
            Some(Value::Null) => {
                if payload
                    .get("subtitleEnabled")
                    .and_then(Value::as_bool)
                    .is_none()
                {
                    settings.extra.remove("subtitleEnabled");
                }
            }
            Some(value) if value.is_boolean() => {
                settings
                    .extra
                    .insert("subtitleEnabled".into(), value.clone());
            }
            _ => match payload.get("subtitleEnabled") {
                Some(Value::Null) => {
                    settings.extra.remove("showSubtitles");
                }
                Some(value) if value.is_boolean() => {
                    settings.extra.insert("showSubtitles".into(), value.clone());
                }
                _ => {}
            },
        }

        // Parent -> child sync: showDanmaku governs whether danmaku feature is active,
        // while danmaku.enabled is the in-player display toggle when showDanmaku == true.
        if let Some(flag) = payload.get("showDanmaku").and_then(Value::as_bool) {
            if let Some(Value::Object(danmaku)) = settings.extra.get_mut("danmaku") {
                if !flag
                    || payload
                        .get("danmaku")
                        .and_then(|d| d.get("enabled"))
                        .and_then(Value::as_bool)
                        .is_none()
                {
                    danmaku.insert("enabled".into(), json!(flag));
                }
            }
        }

        if let Some(theme_mode) = payload.get("themeMode").and_then(Value::as_str) {
            match theme_mode {
                "system" => settings.follow_system = true,
                "light" | "dark" => settings.follow_system = false,
                _ => {}
            }
        }

        let queue_enabled = settings
            .extra
            .get("enablePlayQueue")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !queue_enabled {
            settings
                .extra
                .insert("restoreQueueOnLaunch".into(), json!(false));
        }

        store
            .save_settings(&settings)
            .map_err(|error| HostError::Storage(error.to_string()))?;
        if !queue_enabled
            || matches!(
                payload.get("restoreQueueOnLaunch"),
                Some(Value::Bool(false)) | Some(Value::Null)
            )
        {
            store
                .clear_saved_queue()
                .map_err(|error| HostError::Storage(error.to_string()))?;
        }
        self.next_revision();
        Ok(settings_dto(&settings))
    }

    fn clear_cache(&self) -> Result<Value, HostError> {
        let bytes = self
            .cache
            .clear()
            .map_err(|e| HostError::Storage(e.to_string()))?
            .saturating_add(self.image_cache.clear().unwrap_or(0));
        if let Ok(store) = self.store.lock() {
            let _ = store.clear_thumbhashes();
        }
        self.next_revision();
        Ok(json!({"clearedBytes":bytes}))
    }
    fn next_revision(&self) -> String {
        let mut state = self.state.lock().expect("state lock poisoned");
        bump(&mut state);
        state.revision.to_string()
    }
}

fn auth_dto(user: Option<&SourceUser>, waiting: bool) -> Value {
    match user {
        Some(user) => json!({
            "status": "authenticated",
            "user": { "id": user.id, "name": user.name, "avatarResourceId": user.avatar_url },
        }),
        None if waiting => json!({ "status": "waiting", "user": null }),
        None => json!({ "status": "anonymous", "user": null }),
    }
}

fn favorite_dto(node: &miaobb_native_core::domain::favorites::FavoriteNode) -> Value {
    json!({
        "id": node.id,
        "name": node.name,
        "children": node.children.iter().map(favorite_dto).collect::<Vec<_>>(),
        "videoIds": node.video_ids,
    })
}

const SETTINGS_FEATURE_DEFAULTS: &[(&str, bool)] = &[
    ("showHomeCategories", false),
    ("showSearchDiscovery", false),
    ("showSearchHistory", true),
    ("showDanmaku", false),
    ("showSubtitles", false),
    ("autoPlayNext", false),
    ("enableMiniPlayer", true),
    ("showComments", true),
    ("showRelated", true),
    ("showCommentBadges", false),
    ("showResumePrompt", false),
    ("showFollowingNav", false),
    ("showRankingNav", false),
    ("enablePlayQueue", false),
    ("restoreQueueOnLaunch", false),
    ("showVideoChapters", false),
    ("showMessagesNav", false),
    ("showLiveNav", false),
    ("showDownloadsNav", false),
    ("syncCloudHistory", true),
    ("enablePlayerGestures", true),
    ("autoRotateFullscreen", true),
];

const SETTINGS_EXTRA_KEYS: &[&str] = &[
    "themeMode",
    "autoNext",
    "playMode",
    "danmaku",
    "subtitleEnabled",
    "subtitlePreferredLan",
    "lastFeedCategory",
    "mobileNavPosition",
    "glassMode",
    "preferredVideoQuality",
    "preferredVideoQualityWifi",
    "preferredVideoQualityCellular",
    "preferredAudioQuality",
    "preferredLiveQuality",
    "enablePlayQueue",
    "restoreQueueOnLaunch",
    "showHomeCategories",
    "showSearchDiscovery",
    "showSearchHistory",
    "showDanmaku",
    "showSubtitles",
    "autoPlayNext",
    "enableMiniPlayer",
    "showComments",
    "showRelated",
    "showCommentBadges",
    "showResumePrompt",
    "showFollowingNav",
    "showRankingNav",
    "showVideoChapters",
    "showMessagesNav",
    "showLiveNav",
    "showDownloadsNav",
    "syncCloudHistory",
    "enablePlayerGestures",
    "autoRotateFullscreen",
];

fn is_valid_feed_category(value: &str) -> bool {
    matches!(
        value,
        "rcmd"
            | "popular"
            | "weekly"
            | "precious"
            | "rank_all"
            | "rank_anime"
            | "rank_music"
            | "rank_cover"
            | "rank_game"
            | "rank_knowledge"
            | "rank_tech"
            | "rank_life"
            | "rank_food"
            | "rank_kichiku"
            | "rank_cinephile"
            | "rank_doc"
            | "music"
            | "cover"
            | "performance"
            | "live"
    )
}

fn is_valid_mobile_nav_position(value: &str) -> bool {
    matches!(value, "auto" | "bottom" | "top")
}

fn is_valid_video_quality_pref(value: &str) -> bool {
    matches!(
        value,
        "auto" | "highest" | "2160p" | "1080p60" | "1080p+" | "1080p" | "720p" | "480p"
    )
}

fn is_valid_network_video_quality_pref(value: &str) -> bool {
    matches!(
        value,
        "highest" | "2160p" | "1080p60" | "1080p+" | "1080p" | "720p" | "480p"
    )
}

/// Maps a video quality preference token to a Bilibili `qn` ceiling.
/// `"highest"` caps at 4K (`120`); higher tiers (HDR/Dolby/8K) remain manually selectable.
pub fn video_quality_qn(pref: &str) -> u32 {
    match pref {
        "highest" | "2160p" => 120,
        "1080p60" => 116,
        "1080p+" => 112,
        "720p" => 64,
        "480p" => 32,
        _ => 80,
    }
}

/// Resolves the target default video quality `qn` from settings and network state.
/// Metered Wi-Fi (e.g. mobile hotspots) and cellular share the cellular preference.
pub fn video_quality_for_settings(settings: &Value, unmetered: bool) -> u32 {
    let pref = if unmetered {
        settings["preferredVideoQualityWifi"]
            .as_str()
            .filter(|v| is_valid_network_video_quality_pref(v))
            .or_else(|| {
                settings["preferredVideoQuality"]
                    .as_str()
                    .filter(|v| *v != "auto" && is_valid_video_quality_pref(v))
            })
            .unwrap_or("highest")
    } else {
        settings["preferredVideoQualityCellular"]
            .as_str()
            .filter(|v| is_valid_network_video_quality_pref(v))
            .unwrap_or("720p")
    };
    video_quality_qn(pref)
}

fn is_valid_audio_quality_pref(value: &str) -> bool {
    matches!(value, "auto" | "flac" | "high" | "standard")
}

fn is_valid_live_quality_pref(value: u64) -> bool {
    matches!(
        value,
        0 | 80 | 150 | 250 | 400 | 10_000 | 20_000 | 25_000 | 30_000
    )
}

fn is_bool_settings_key(key: &str) -> bool {
    matches!(key, "autoNext" | "subtitleEnabled")
        || SETTINGS_FEATURE_DEFAULTS
            .iter()
            .any(|(feature_key, _)| *feature_key == key)
}

fn settings_dto(settings: &AppSettings) -> Value {
    let mut object = serde_json::Map::new();
    object.insert("resumePlayback".into(), json!(settings.resume_playback));
    object.insert("followSystem".into(), json!(settings.follow_system));
    for &key in SETTINGS_EXTRA_KEYS {
        if let Some(value) = settings.extra.get(key)
            && !value.is_null()
        {
            if is_bool_settings_key(key) {
                if let Some(flag) = value.as_bool() {
                    object.insert(key.to_owned(), json!(flag));
                }
            } else if key == "lastFeedCategory" {
                if let Some(category) = value.as_str().filter(|v| is_valid_feed_category(v)) {
                    object.insert(key.to_owned(), json!(category));
                }
            } else if key == "glassMode" {
                if matches!(
                    value.as_str(),
                    Some("auto" | "liquid" | "liquidPerformance" | "blur" | "tint")
                ) {
                    object.insert(key.to_owned(), value.clone());
                }
            } else if key == "mobileNavPosition" {
                if let Some(pos) = value.as_str().filter(|v| is_valid_mobile_nav_position(v)) {
                    object.insert(key.to_owned(), json!(pos));
                }
            } else if key == "preferredVideoQuality" {
                if let Some(pref) = value.as_str().filter(|v| is_valid_video_quality_pref(v)) {
                    object.insert(key.to_owned(), json!(pref));
                }
            } else if matches!(
                key,
                "preferredVideoQualityWifi" | "preferredVideoQualityCellular"
            ) {
                if let Some(pref) = value
                    .as_str()
                    .filter(|v| is_valid_network_video_quality_pref(v))
                {
                    let normalized = if pref == "2160p" { "highest" } else { pref };
                    object.insert(key.to_owned(), json!(normalized));
                }
            } else if key == "preferredAudioQuality" {
                if let Some(pref) = value.as_str().filter(|v| is_valid_audio_quality_pref(v)) {
                    object.insert(key.to_owned(), json!(pref));
                }
            } else if key == "preferredLiveQuality" {
                if let Some(qn) = value.as_u64().filter(|&v| is_valid_live_quality_pref(v)) {
                    object.insert(key.to_owned(), json!(qn));
                }
            } else if key == "danmaku" {
                if let Some(obj) = value.as_object() {
                    object.insert(key.to_owned(), sanitize_danmaku_object(obj));
                }
            } else {
                object.insert(key.to_owned(), value.clone());
            }
        }
    }
    // Preserve explicit opt-outs from the old combined history and trending switch.
    if settings.extra.get("showSearchDiscovery") == Some(&Value::Bool(false)) {
        object
            .entry("showSearchHistory".to_owned())
            .or_insert(json!(false));
    }
    object.entry("glassMode".to_owned()).or_insert_with(|| {
        json!(if cfg!(target_os = "android") {
            "liquid"
        } else {
            "auto"
        })
    });
    object
        .entry("mobileNavPosition".to_owned())
        .or_insert_with(|| json!("auto"));
    object
        .entry("preferredVideoQuality".to_owned())
        .or_insert_with(|| json!("auto"));
    let legacy_wifi = settings
        .extra
        .get("preferredVideoQuality")
        .and_then(Value::as_str)
        .filter(|v| *v != "auto" && is_valid_video_quality_pref(v))
        .map(|v| if v == "2160p" { "highest" } else { v });
    object
        .entry("preferredVideoQualityWifi".to_owned())
        .or_insert_with(|| json!(legacy_wifi.unwrap_or("highest")));
    object
        .entry("preferredVideoQualityCellular".to_owned())
        .or_insert_with(|| json!("720p"));
    object
        .entry("preferredAudioQuality".to_owned())
        .or_insert_with(|| json!("auto"));
    object
        .entry("preferredLiveQuality".to_owned())
        .or_insert_with(|| json!(0));
    // Resolve canonical defaults + legacy aliases for SQLite records predating Sprint 3.5.
    if !object.contains_key("autoPlayNext") {
        let resolved = settings
            .extra
            .get("autoNext")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        object.insert("autoPlayNext".into(), json!(resolved));
    }
    if !object.contains_key("showSubtitles") {
        let resolved = settings
            .extra
            .get("subtitleEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        object.insert("showSubtitles".into(), json!(resolved));
    }
    for &(key, default_value) in SETTINGS_FEATURE_DEFAULTS {
        object
            .entry(key.to_owned())
            .or_insert_with(|| json!(default_value));
    }
    if object.get("enablePlayQueue") != Some(&Value::Bool(true)) {
        object.insert("restoreQueueOnLaunch".into(), json!(false));
    }
    Value::Object(object)
}

fn retain_referenced_videos(
    tree: &miaobb_native_core::domain::favorites::FavoriteTree,
    videos: &mut Vec<StoredFavoriteVideo>,
) {
    fn collect(
        node: &miaobb_native_core::domain::favorites::FavoriteNode,
        ids: &mut HashSet<String>,
    ) {
        ids.extend(node.video_ids.iter().cloned());
        for child in &node.children {
            collect(child, ids);
        }
    }

    let mut referenced = HashSet::new();
    collect(tree.root(), &mut referenced);
    videos.retain(|video| referenced.contains(&video.id));
}

fn error_dto(error: &HostError) -> HybridErrorDto {
    let (code, category, retryable, action) = match error {
        HostError::InvalidRequest(_) | HostError::InvalidPayload | HostError::InvalidInput(_) => {
            ("INVALID_REQUEST", "validation", false, None)
        }
        HostError::Source(SourceError::NotAuthenticated)
        | HostError::Source(SourceError::Bilibili(BilibiliError::NotAuthenticated)) => {
            ("AUTH_REQUIRED", "auth", false, Some("login"))
        }
        HostError::CommentAreaNotFound => ("COMMENT_AREA_NOT_FOUND", "not_found", false, None),
        HostError::CommentsDisabled
        | HostError::Source(SourceError::Bilibili(BilibiliError::Api {
            code: 12002 | 12051 | 12052,
            ..
        })) => ("COMMENTS_DISABLED", "permission", false, None),
        HostError::CommentNotFound
        | HostError::Source(SourceError::Bilibili(BilibiliError::Api {
            code: 12006 | 12022,
            ..
        })) => ("COMMENT_NOT_FOUND", "not_found", false, None),
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 22115, .. })) => {
            ("RELATION_PRIVACY_RESTRICTED", "permission", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 11201, .. })) => {
            ("FAV_ALREADY_EXISTS", "conflict", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 11202, .. })) => {
            ("FAV_LIMIT_EXCEEDED", "validation", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api {
            code: 90001 | 90003,
            ..
        })) => ("WATCH_LATER_FULL", "validation", false, None),
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 22101, .. })) => {
            ("RELATION_TAG_NOT_FOUND", "not_found", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api {
            code: 22102 | 22106,
            ..
        })) => ("RELATION_TAG_DUPLICATE", "conflict", false, None),
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 22103, .. })) => {
            ("RELATION_TAG_LIMIT_EXCEEDED", "validation", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 22104, .. })) => {
            ("RELATION_TAG_INVALID_NAME", "validation", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api {
            code: 53013 | 53014 | 53015 | 53001 | 53002,
            ..
        })) => ("SPACE_PRIVACY_RESTRICTED", "permission", false, None),
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 36703, .. })) => {
            ("RATE_LIMITED", "rate_limit", true, Some("retry"))
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 36704, .. })) => {
            ("DANMAKU_DISABLED", "validation", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api {
            code: 36701 | 36702,
            ..
        })) => ("INVALID_REQUEST", "validation", false, None),
        HostError::Source(SourceError::Bilibili(
            BilibiliError::InvalidSubtitleUrl
            | BilibiliError::InvalidShortLink(_)
            | BilibiliError::InvalidInput(_),
        )) => ("INVALID_REQUEST", "validation", false, None),
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { message, .. }))
            if message.starts_with("PLAYBACK_CHEESE_UNSUPPORTED") =>
        {
            ("PLAYBACK_CHEESE_UNSUPPORTED", "playback", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { message, .. }))
            if message.starts_with("PLAYBACK_PGC_UNSUPPORTED") =>
        {
            ("PLAYBACK_PGC_UNSUPPORTED", "playback", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { message, .. }))
            if message.starts_with("PLAYBACK_VIP_OR_CHARGING_REQUIRED") =>
        {
            ("PLAYBACK_VIP_OR_CHARGING_REQUIRED", "playback", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { message, .. }))
            if message.starts_with("PLAYBACK_REGION_RESTRICTED") =>
        {
            ("PLAYBACK_REGION_RESTRICTED", "playback", false, None)
        }
        HostError::Source(SourceError::Bilibili(BilibiliError::Api { message, .. }))
            if message.starts_with("PLAYBACK_VIDEO_UNAVAILABLE") =>
        {
            ("PLAYBACK_VIDEO_UNAVAILABLE", "playback", false, None)
        }
        HostError::Source(_) => ("SOURCE_ERROR", "source", true, Some("retry")),
        HostError::Storage(_) | HostError::Favorite(_) => ("STORAGE_ERROR", "storage", false, None),
        HostError::Media(_) => ("MEDIA_ERROR", "media", true, Some("retry")),
        HostError::LoginNotStarted => ("LOGIN_NOT_STARTED", "auth", false, Some("login")),
        HostError::VideoNotLoaded => ("VIDEO_NOT_FOUND", "source", false, None),
        HostError::MethodNotFound => ("METHOD_NOT_FOUND", "validation", false, None),
        HostError::TaskRunning => ("TASK_RUNNING", "resource", true, Some("retry")),
        HostError::InvalidBackupFormat(_) => ("INVALID_BACKUP_FORMAT", "validation", false, None),
    };
    HybridErrorDto {
        message: Some(error.to_string()),
        code: code.into(),
        category: category.into(),
        retryable,
        user_action: action.map(str::to_owned),
        trace_id: format!("native-{}", Uuid::new_v4()),
    }
}
fn string_field<'a>(payload: &'a Value, name: &str) -> Result<&'a str, HostError> {
    payload
        .get(name)
        .and_then(Value::as_str)
        .ok_or(HostError::InvalidPayload)
}

fn cursor_page(cursor: &str) -> u32 {
    cursor
        .strip_prefix("page-")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

fn bump(state: &mut HostState) {
    state.revision += 1;
}

fn optional_u64_field(payload: &Value, name: &str) -> Option<u64> {
    let value = payload.get(name)?;
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
}

fn optional_i64_field(payload: &Value, name: &str) -> Option<i64> {
    let value = payload.get(name)?;
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn optional_string_or_u64(payload: &Value, name: &str) -> Option<String> {
    let value = payload.get(name)?;
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|n| n.to_string()))
}

fn optional_u64_or_f64_field(payload: &Value, name: &str) -> Option<u64> {
    let value = payload.get(name)?;
    value
        .as_u64()
        .or_else(|| {
            value
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| v.round() as u64)
        })
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
}

fn parse_u64_array(payload: &Value, name: &str) -> Vec<u64> {
    payload
        .get(name)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    item.as_u64()
                        .or_else(|| item.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
                })
                .filter(|&id| id > 0)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_danmaku_color(value: Option<&Value>) -> u32 {
    let Some(value) = value else {
        return 0x00FF_FFFF;
    };
    if let Some(num) = value.as_u64() {
        return (num as u32) & 0x00FF_FFFF;
    }
    if let Some(raw) = value.as_str() {
        let trimmed = raw.trim();
        if let Some(hex) = trimmed
            .strip_prefix('#')
            .or_else(|| trimmed.strip_prefix("0x"))
            .or_else(|| trimmed.strip_prefix("0X"))
        {
            if let Ok(parsed) = u32::from_str_radix(hex, 16) {
                return parsed & 0x00FF_FFFF;
            }
        } else if trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Ok(parsed) = u32::from_str_radix(trimmed, 16) {
                return parsed & 0x00FF_FFFF;
            }
        } else if let Ok(parsed) = trimmed.parse::<u32>() {
            return parsed & 0x00FF_FFFF;
        }
    }
    0x00FF_FFFF
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn subtitle_fetch_dto(url: &str, cues: &[SubtitleCue]) -> Value {
    let cue_dtos: Vec<Value> = cues
        .iter()
        .map(|cue| {
            json!({
                "index": cue.index,
                "fromMs": cue.from_ms,
                "toMs": cue.to_ms,
                "text": cue.text,
                "content": cue.text,
            })
        })
        .collect();
    json!({
        "url": url,
        "cues": cue_dtos,
    })
}

fn bookmark_dto(item: &StoredLoopBookmark) -> Value {
    json!({
        "id": item.id,
        "videoId": item.video_id,
        "partId": item.part_id,
        "label": item.label,
        "startMs": item.start_ms,
        "endMs": item.end_ms,
        "createdAt": item.created_at,
    })
}

fn parse_local_lyrics_cue_array(value: &Value) -> Result<Vec<SubtitleCue>, HostError> {
    let array = value.as_array().ok_or(HostError::InvalidPayload)?;
    let mut cues = Vec::with_capacity(array.len());
    for (idx, item) in array.iter().enumerate() {
        let obj = item.as_object().ok_or(HostError::InvalidPayload)?;
        let from_ms = obj
            .get("fromMs")
            .and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
            .ok_or(HostError::InvalidPayload)?;
        let to_ms = obj
            .get("toMs")
            .and_then(|v| {
                v.as_u64().or_else(|| {
                    v.as_f64()
                        .filter(|f| f.is_finite() && *f >= 0.0)
                        .map(|f| f.round() as u64)
                })
            })
            .ok_or(HostError::InvalidPayload)?;
        let text = obj
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| obj.get("content").and_then(Value::as_str))
            .unwrap_or("")
            .to_owned();
        cues.push(SubtitleCue {
            index: idx,
            from_ms,
            to_ms,
            text,
        });
    }
    Ok(cues)
}

const CONTENT_BLOCKLIST_STATE_KEY: &str = "content_blocklist_v1";
const MAX_BLOCKED_KEYWORDS: usize = 200;
const MAX_BLOCKED_UPS: usize = 200;
const MAX_KEYWORD_LEN: usize = 80;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockedKeywordRule {
    id: String,
    pattern: String,
    #[serde(default)]
    is_regex: bool,
    #[serde(default)]
    created_at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockedUpRule {
    mid: String,
    name: String,
    #[serde(default)]
    created_at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContentBlocklist {
    #[serde(default)]
    keywords: Vec<BlockedKeywordRule>,
    #[serde(default)]
    ups: Vec<BlockedUpRule>,
}

fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sanitize_danmaku_object(raw: &serde_json::Map<String, Value>) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(v) = raw.get("enabled").and_then(Value::as_bool) {
        out.insert("enabled".into(), json!(v));
    }
    if let Some(v) = raw
        .get("opacity")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        out.insert(
            "opacity".into(),
            json!((v.clamp(0.2, 1.0) * 100.0).round() / 100.0),
        );
    }
    if let Some(v) = raw
        .get("area")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        out.insert(
            "area".into(),
            json!((v.clamp(0.25, 1.0) * 100.0).round() / 100.0),
        );
    }
    if let Some(v) = raw
        .get("fontSize")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        out.insert(
            "fontSize".into(),
            json!((v.clamp(14.0, 28.0) * 10.0).round() / 10.0),
        );
    }
    if let Some(v) = raw
        .get("speed")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        out.insert(
            "speed".into(),
            json!((v.clamp(0.6, 1.6) * 100.0).round() / 100.0),
        );
    }
    for key in ["blockTop", "blockBottom", "blockScroll"] {
        if let Some(v) = raw.get(key).and_then(Value::as_bool) {
            out.insert(key.into(), json!(v));
        }
    }
    let prevent_overlap = raw
        .get("preventOverlap")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    out.insert("preventOverlap".into(), json!(prevent_overlap));
    Value::Object(out)
}

fn validate_blocklist_pattern(raw: &str, is_regex: bool) -> Result<String, HostError> {
    let pattern = raw.trim();
    if pattern.is_empty() {
        return Err(HostError::InvalidInput(
            "keyword pattern cannot be empty".into(),
        ));
    }
    if pattern.chars().count() > MAX_KEYWORD_LEN {
        return Err(HostError::InvalidInput(format!(
            "keyword pattern exceeds max length ({MAX_KEYWORD_LEN})"
        )));
    }
    if !is_regex {
        return Ok(pattern.to_owned());
    }
    validate_safe_regex(pattern)?;
    Ok(pattern.to_owned())
}

fn validate_safe_regex(pattern: &str) -> Result<(), HostError> {
    let chars: Vec<char> = pattern.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_class = false;
    let mut group_has_quantifier: Vec<bool> = Vec::new();

    while i < len {
        let ch = chars[i];
        if ch == '\\' {
            if i + 1 >= len {
                return Err(HostError::InvalidInput(
                    "regex has trailing backslash".into(),
                ));
            }
            let next = chars[i + 1];
            if !in_class && ('1'..='9').contains(&next) {
                return Err(HostError::InvalidInput(
                    "regex backreferences (\\1-\\9) are not allowed".into(),
                ));
            }
            i += 2;
            continue;
        }
        if in_class {
            if ch == ']' {
                in_class = false;
            }
            i += 1;
            continue;
        }
        match ch {
            '[' => {
                in_class = true;
                i += 1;
            }
            '(' => {
                if i + 1 < len && matches!(chars[i + 1], '+' | '*' | '{') {
                    return Err(HostError::InvalidInput(
                        "regex quantifier cannot follow group opener".into(),
                    ));
                }
                if i + 2 < len && chars[i + 1] == '?' {
                    let lookahead = matches!(chars[i + 2], '=' | '!');
                    let lookbehind =
                        i + 3 < len && chars[i + 2] == '<' && matches!(chars[i + 3], '=' | '!');
                    if lookahead || lookbehind {
                        return Err(HostError::InvalidInput(
                            "regex lookarounds are not allowed".into(),
                        ));
                    }
                }
                group_has_quantifier.push(false);
                i += 1;
            }
            ')' => {
                let Some(inner_quant) = group_has_quantifier.pop() else {
                    return Err(HostError::InvalidInput(
                        "regex has unmatched closing parenthesis".into(),
                    ));
                };
                if i + 1 < len && matches!(chars[i + 1], '+' | '*' | '{') {
                    return Err(HostError::InvalidInput(
                        "regex group quantifiers ()+ / ()* / (){} are not allowed".into(),
                    ));
                }
                if inner_quant && let Some(parent) = group_has_quantifier.last_mut() {
                    *parent = true;
                }
                i += 1;
            }
            '+' | '*' => {
                if i + 1 < len && matches!(chars[i + 1], '+' | '*' | '{') {
                    return Err(HostError::InvalidInput(
                        "regex nested quantifiers are not allowed".into(),
                    ));
                }
                if let Some(top) = group_has_quantifier.last_mut() {
                    *top = true;
                }
                i += 1;
            }
            '}' => {
                if i + 1 < len && matches!(chars[i + 1], '+' | '*' | '?' | '{') {
                    return Err(HostError::InvalidInput(
                        "regex quantifier after {n,m} is not allowed".into(),
                    ));
                }
                if let Some(top) = group_has_quantifier.last_mut() {
                    *top = true;
                }
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    if in_class {
        return Err(HostError::InvalidInput(
            "regex has unclosed character class".into(),
        ));
    }
    if !group_has_quantifier.is_empty() {
        return Err(HostError::InvalidInput(
            "regex has unclosed parenthesis".into(),
        ));
    }
    Ok(())
}

fn validate_cloud_folder_input(title: &str, intro: Option<&str>) -> Result<(), HostError> {
    let title_len = title.trim().chars().count();
    if !(1..=20).contains(&title_len) {
        return Err(HostError::InvalidInput("收藏夹名称需为 1–20 个字符".into()));
    }
    let intro_len = intro.unwrap_or("").trim().chars().count();
    if intro_len > 200 {
        return Err(HostError::InvalidInput(
            "收藏夹简介不能超过 200 个字符".into(),
        ));
    }
    Ok(())
}
