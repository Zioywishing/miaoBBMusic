use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use md5::{Digest, Md5};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderValue, ORIGIN, REFERER};
use serde::de::{DeserializeOwned, Deserializer};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

use crate::domain::catalog::{
    AiSummaryOutline, AiSummaryPartOutline, CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudFavoriteVideo,
    CloudHistoryItem, CloudHistoryPage, CloudHistorySearchPage, CommentEmote, CommentItem,
    CommentRepliesPage,
    CommentsPage, DanmakuItem, DanmakuSendRequest, DanmakuSendResult, DynamicArticleBlock,
    DynamicArticleDetail, DynamicFeedItem, DynamicFeedPage, DynamicImage, DynamicLiveCard,
    DynamicOriginItem, DynamicPgcCard, EmoteItem, EmotePackage, EmotePanelResult, FeedPage, FollowingFeedPage, FollowingLiveUser, FollowingPortalResult, FollowingUp,
    FollowingVideoItem, HotSearchItem, InteractResult, LiveDanmuHost, LiveDanmuInfo, LivePlayCandidate, LivePlayInfo,
    LiveParentArea, LiveQualityOption, LiveSubArea, LiveRoomDetail, LiveRoomSummary, LiveRoomsPage, MediaStream,
    MessageItem,
    MessageTarget,
    MessagesPage, MessagesUnread, PgcFollowItem, PgcFollowPage, PgcMeta, PgcSeasonRef, PgcTimelineDay,
    PgcTimelineEpisode, PgcTimelineResult, PlayStreams,
    RelationTag, ResolvedShortLink, SearchLiveRoomItem, SearchLiveRoomsPage, SearchPage, SearchPgcItem,
    SearchPgcPage, SearchUserItem, SearchUsersPage, SpaceCollectionArchivesPage,
    SpaceCollectionSummary, SpaceCollectionsPage, SpaceFavoriteFoldersPage, SpaceProfile,
    SpaceRelationUser, SpaceRelationsPage, SpaceVideoCollectionPage, SpaceVideosPage, SubtitleCue, SubtitleTrack,
    SubtitleTracksPage, VideoAiSummary, VideoChapter, VideoChaptersPage, VideoCloudProgress, VideoDetail, VideoPart, VideoRelation,
    VideoSeason, VideoSeasonEpisode, VideoSeasonSection, VideoShotData, VideoStaffMember, VideoStats, VideoSummary,
    VideoTag, WatchLaterItem, WatchLaterPage, WeeklySeriesIssue,
};
use crate::infrastructure::http::{ResettableClient, webpki_client_builder};

const DEFAULT_API_ORIGIN: &str = "https://api.bilibili.com";
const DEFAULT_PASSPORT_ORIGIN: &str = "https://passport.bilibili.com";
const DEFAULT_SUGGEST_ORIGIN: &str = "https://s.search.bilibili.com";
const DEFAULT_MESSAGE_ORIGIN: &str = "https://message.bilibili.com";
const DEFAULT_LIVE_ORIGIN: &str = "https://api.live.bilibili.com";
const WBI_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const PLAYER_V2_CACHE_TTL: Duration = Duration::from_secs(300);
const PLAYER_V2_CACHE_MAX_ENTRIES: usize = 32;
const VIDEOSHOT_CACHE_TTL: Duration = Duration::from_secs(1800);
const VIDEOSHOT_CACHE_MAX_ENTRIES: usize = 16;
const VIDEO_TAGS_CACHE_TTL: Duration = Duration::from_secs(1800);
const LIVE_AREAS_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const WEEKLY_SERIES_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
const ALLOWED_SEARCH_TIDS: &[u32] = &[0, 1, 4, 36, 188, 3, 160, 211, 181, 177, 119, 129, 234, 223];
const VIDEO_TAGS_CACHE_MAX_ENTRIES: usize = 32;
const MAX_VIDEO_TAGS: usize = 12;
const PLAYBACK_HINTS_MAX_ENTRIES: usize = 64;
const PGC_EP_MAP_MAX_ENTRIES: usize = 64;
const PGC_TIMELINE_CACHE_TTL: Duration = Duration::from_secs(600);
const PGC_TIMELINE_CACHE_MAX_ENTRIES: usize = 8;
const AI_SUMMARY_CACHE_TTL: Duration = Duration::from_secs(900);
const AI_SUMMARY_CACHE_MAX_ENTRIES: usize = 32;
const EMOTE_PANEL_CACHE_TTL: Duration = Duration::from_secs(1800);
const EMOTE_PANEL_MAX_PACKAGES: usize = 40;
const EMOTE_PANEL_MAX_PER_PACKAGE: usize = 300;
const MAX_DANMAKU_ITEMS: usize = 3000;
const MIXIN_KEY_ORDER: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrLogin {
    pub url: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentUser {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginPollState {
    Waiting,
    Scanned,
    Expired,
    Authenticated { redirect_url: String },
}

#[derive(Debug, Error)]
pub enum BilibiliError {
    #[error("Bilibili transport failed: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("Bilibili returned API code {code}: {message}")]
    Api { code: i64, message: String },
    #[error("Bilibili returned an unsupported QR state: {0}")]
    UnknownQrState(i64),
    #[error("system time is before the Unix epoch")]
    InvalidSystemTime,
    #[error("Bilibili WBI image keys are invalid")]
    InvalidWbiKey,
    #[error("authentication required: login session with bili_jct is missing")]
    NotAuthenticated,
    #[error("subtitle URL is not an allowed HTTPS Bilibili CDN URL")]
    InvalidSubtitleUrl,
    #[error("invalid short link: {0}")]
    InvalidShortLink(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedPlayUrl {
    Dash(PlayStreams),
    Progressive(MediaStream),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgcResolvedPlayUrl {
    pub resolved: ResolvedPlayUrl,
    pub is_preview: bool,
}

#[derive(Default)]
struct PgcEpMapCache {
    by_bvid: HashMap<String, u64>,
    by_cid: HashMap<u64, u64>,
    bvid_order: VecDeque<String>,
    cid_order: VecDeque<u64>,
}

#[derive(Clone)]
struct PlayerV2CacheEntry {
    subtitles: SubtitleTracksPage,
    cloud_progress: Option<VideoCloudProgress>,
}

#[derive(Default)]
struct PlayerV2Cache {
    entries: HashMap<(u64, bool), (Instant, PlayerV2CacheEntry)>,
    order: VecDeque<(u64, bool)>,
}

#[derive(Default)]
struct VideoShotCache {
    entries: HashMap<u64, (Instant, VideoShotData)>,
    order: VecDeque<u64>,
}

#[derive(Default)]
struct VideoTagsCache {
    entries: HashMap<String, (Instant, Vec<VideoTag>)>,
    order: VecDeque<String>,
}

#[derive(Default)]
struct PlaybackHintsCache {
    entries: HashMap<String, &'static str>,
    order: VecDeque<String>,
}

#[derive(Default)]
struct AiSummaryCache {
    entries: HashMap<(String, u64), (Instant, VideoAiSummary)>,
    order: VecDeque<(String, u64)>,
}

pub struct BilibiliClient {
    client: ResettableClient,
    subtitle_client: ResettableClient,
    redirect_client: ResettableClient,
    cookies: Arc<Jar>,
    api_origin: String,
    passport_origin: String,
    suggest_origin: String,
    message_origin: String,
    live_origin: String,
    allowed_subtitle_test_origin: Option<reqwest::Url>,
    wbi_cache: Mutex<Option<(Instant, WbiSigner)>>,
    player_v2_cache: Mutex<PlayerV2Cache>,
    videoshot_cache: Mutex<VideoShotCache>,
    video_tags_cache: Mutex<VideoTagsCache>,
    playback_hints: Mutex<PlaybackHintsCache>,
    pgc_ep_map: Mutex<PgcEpMapCache>,
    live_areas_cache: Mutex<Option<(Instant, Vec<LiveParentArea>)>>,
    weekly_series_cache: Mutex<Option<(Instant, Vec<WeeklySeriesIssue>)>>,
    pgc_timeline_cache: Mutex<HashMap<(u8, u8, u8), (Instant, PgcTimelineResult)>>,
    ai_summary_cache: Mutex<AiSummaryCache>,
    emote_panel_cache: Mutex<HashMap<(String, bool), (Instant, EmotePanelResult)>>,
    buvid_seeded: AtomicBool,
}

impl BilibiliClient {
    pub fn new() -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(
            DEFAULT_API_ORIGIN.into(),
            DEFAULT_PASSPORT_ORIGIN.into(),
            DEFAULT_SUGGEST_ORIGIN.into(),
            DEFAULT_MESSAGE_ORIGIN.into(),
            DEFAULT_LIVE_ORIGIN.into(),
            None,
        )
    }

    pub fn with_session(session: Option<&str>) -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(
            DEFAULT_API_ORIGIN.into(),
            DEFAULT_PASSPORT_ORIGIN.into(),
            DEFAULT_SUGGEST_ORIGIN.into(),
            DEFAULT_MESSAGE_ORIGIN.into(),
            DEFAULT_LIVE_ORIGIN.into(),
            session,
        )
    }

    pub fn for_test(origin: String) -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(
            origin.clone(),
            origin.clone(),
            origin.clone(),
            origin.clone(),
            origin,
            None,
        )
    }

    pub fn for_test_with_session(
        origin: String,
        session: Option<&str>,
    ) -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(
            origin.clone(),
            origin.clone(),
            origin.clone(),
            origin.clone(),
            origin,
            session,
        )
    }

    fn with_origins_and_session(
        api_origin: String,
        passport_origin: String,
        suggest_origin: String,
        message_origin: String,
        live_origin: String,
        session: Option<&str>,
    ) -> Result<Self, BilibiliError> {
        let cookies = Arc::new(Jar::default());
        if let Some(session) = session {
            let cookie_parts: Vec<&str> = session
                .split(';')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .collect();
            for origin in [&api_origin, &message_origin, &live_origin] {
                if let Ok(url) = reqwest::Url::parse(origin) {
                    for cookie in &cookie_parts {
                        cookies.add_cookie_str(cookie, &url);
                    }
                }
            }
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            REFERER,
            HeaderValue::from_static("https://www.bilibili.com/"),
        );
        headers.insert(ORIGIN, HeaderValue::from_static("https://www.bilibili.com"));
        let allowed_subtitle_test_origin = (api_origin != DEFAULT_API_ORIGIN)
            .then(|| reqwest::Url::parse(&api_origin).ok())
            .flatten();
        let redirect_test_origin = allowed_subtitle_test_origin.clone();
        let subtitle_headers = headers.clone();
        let client_cookies = cookies.clone();
        let client_headers = headers.clone();
        let client = ResettableClient::new(move || {
            webpki_client_builder()
                .cookie_provider(client_cookies.clone())
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
                .default_headers(client_headers.clone())
                .referer(true)
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(20))
                .build()
        })?;
        let subtitle_client = ResettableClient::new(move || {
            let redirect_test_origin = redirect_test_origin.clone();
            webpki_client_builder()
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
                .default_headers(subtitle_headers.clone())
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                    if attempt.previous().len() < 5
                        && is_allowed_subtitle_url(attempt.url(), redirect_test_origin.as_ref())
                    {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
        })?;
        let redirect_client = ResettableClient::new(|| {
            webpki_client_builder()
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(5))
                .build()
        })?;
        Ok(Self {
            client,
            subtitle_client,
            redirect_client,
            cookies,
            api_origin,
            passport_origin,
            suggest_origin,
            message_origin,
            live_origin,
            allowed_subtitle_test_origin,
            wbi_cache: Mutex::new(None),
            player_v2_cache: Mutex::new(PlayerV2Cache::default()),
            videoshot_cache: Mutex::new(VideoShotCache::default()),
            video_tags_cache: Mutex::new(VideoTagsCache::default()),
            playback_hints: Mutex::new(PlaybackHintsCache::default()),
            pgc_ep_map: Mutex::new(PgcEpMapCache::default()),
            live_areas_cache: Mutex::new(None),
            weekly_series_cache: Mutex::new(None),
            pgc_timeline_cache: Mutex::new(HashMap::new()),
            ai_summary_cache: Mutex::new(AiSummaryCache::default()),
            emote_panel_cache: Mutex::new(HashMap::new()),
            buvid_seeded: AtomicBool::new(false),
        })
    }

    /// Drops pooled HTTP sockets across all Bilibili clients while preserving
    /// the shared cookie jar and WBI/metadata caches.
    pub fn reset_network_connections(&self) {
        let _ = self.client.reset();
        let _ = self.subtitle_client.reset();
        let _ = self.redirect_client.reset();
    }

    fn raw_cookies(&self) -> Option<String> {
        let url = reqwest::Url::parse(&self.api_origin).ok()?;
        self.cookies.cookies(&url)?.to_str().ok().map(str::to_owned)
    }

    fn cookie_value(&self, name: &str) -> Option<String> {
        let raw = self.raw_cookies()?;
        raw.split(';').find_map(|part| {
            let (k, v) = part.trim().split_once('=')?;
            (k.trim() == name && !v.trim().is_empty()).then(|| v.trim().to_owned())
        })
    }

    fn has_buvid3(&self) -> bool {
        let Some(raw) = self.raw_cookies() else {
            return false;
        };
        raw.split(';').any(|part| {
            part.trim()
                .split_once('=')
                .map(|(k, v)| k.trim() == "buvid3" && !v.trim().is_empty())
                .unwrap_or(false)
        })
    }

    async fn ensure_buvid3(&self) {
        if self.has_buvid3() || self.buvid_seeded.load(Ordering::Acquire) {
            return;
        }
        let Ok(resp) = self
            .client
            .get(self.api_url("/x/frontend/finger/spi"))
            .send()
            .await
        else {
            return;
        };
        let Ok(resp) = resp.error_for_status() else {
            return;
        };
        let Ok(parsed) = resp.json::<ApiResponse<FingerSpiData>>().await else {
            return;
        };
        let Ok(data) = parsed.data() else {
            return;
        };
        let b3 = data.b_3.trim();
        if !b3.is_empty()
            && let Ok(url) = reqwest::Url::parse(&self.api_origin)
        {
            let is_bili_domain = url
                .host_str()
                .is_some_and(|host| host == "bilibili.com" || host.ends_with(".bilibili.com"));
            let b3_cookie = if is_bili_domain {
                format!("buvid3={b3}; Domain=.bilibili.com; Path=/")
            } else {
                format!("buvid3={b3}; Path=/")
            };
            self.cookies.add_cookie_str(&b3_cookie, &url);
            let b4 = data.b_4.trim();
            if !b4.is_empty() {
                let b4_cookie = if is_bili_domain {
                    format!("buvid4={b4}; Domain=.bilibili.com; Path=/")
                } else {
                    format!("buvid4={b4}; Path=/")
                };
                self.cookies.add_cookie_str(&b4_cookie, &url);
            }
            self.buvid_seeded.store(true, Ordering::Release);
        }
    }

    pub fn session(&self) -> Option<String> {
        let raw = self.raw_cookies()?;
        let has_auth_cookie = raw.split(';').any(|part| {
            part.trim()
                .split_once('=')
                .map(|(k, v)| {
                    let key = k.trim();
                    !key.is_empty()
                        && !v.trim().is_empty()
                        && !matches!(key, "buvid3" | "buvid4")
                })
                .unwrap_or(false)
        });
        has_auth_cookie.then_some(raw)
    }

    pub fn csrf_token(&self) -> Option<String> {
        let session = self.session()?;
        for part in session.split(';') {
            let trimmed = part.trim();
            if let Some((key, value)) = trimmed.split_once('=')
                && key.trim() == "bili_jct"
            {
                let token = value.trim();
                if !token.is_empty() {
                    return Some(token.to_owned());
                }
            }
        }
        None
    }

    pub fn clear_session(&self) {
        for origin in [
            self.api_origin.as_str(),
            self.passport_origin.as_str(),
            "https://www.bilibili.com/",
        ] {
            let Ok(url) = reqwest::Url::parse(origin) else {
                continue;
            };
            for name in [
                "SESSDATA",
                "DedeUserID",
                "DedeUserID__ckMd5",
                "bili_jct",
                "sid",
            ] {
                self.cookies
                    .add_cookie_str(&format!("{name}=; Max-Age=0; Path=/"), &url);
                self.cookies.add_cookie_str(
                    &format!("{name}=; Max-Age=0; Path=/; Domain=.bilibili.com"),
                    &url,
                );
            }
        }
        if let Ok(mut cache) = self.wbi_cache.lock() {
            *cache = None;
        }
        if let Ok(mut cache) = self.player_v2_cache.lock() {
            cache.entries.clear();
            cache.order.clear();
        }
        if let Ok(mut cache) = self.ai_summary_cache.lock() {
            cache.entries.clear();
            cache.order.clear();
        }
        if let Ok(mut cache) = self.emote_panel_cache.lock() {
            cache.clear();
        }
    }

    async fn post_form<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, String)],
    ) -> Result<ApiResponse<T>, BilibiliError> {
        self.post_form_with_referer(path, params, None).await
    }

    async fn post_form_with_referer<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, String)],
        referer: Option<&str>,
    ) -> Result<ApiResponse<T>, BilibiliError> {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(params.iter().map(|(key, value)| (*key, value.as_str())))
            .finish();
        let mut req = self
            .client
            .post(self.api_url(path))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(ref_val) = referer {
            req = req.header(REFERER, ref_val);
        }
        let response: ApiResponse<T> = req
            .body(body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(response)
    }

    pub async fn current_user(&self) -> Result<Option<CurrentUser>, BilibiliError> {
        let response: ApiResponse<NavData> = self
            .client
            .get(self.api_url("/x/web-interface/nav"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data_allow(&[-101])?;
        if let Some(wbi) = data.wbi_img.as_ref()
            && let (Some(img_key), Some(sub_key)) =
                (key_from_url(&wbi.img_url), key_from_url(&wbi.sub_url))
            && let Ok(mut cache) = self.wbi_cache.lock()
        {
            *cache = Some((Instant::now(), WbiSigner::new(&img_key, &sub_key)));
        }
        if !data.is_login {
            return Ok(None);
        }
        Ok(Some(CurrentUser {
            id: data.mid.to_string(),
            name: data.uname,
            avatar_url: normalize_image_url(data.face),
        }))
    }

    pub async fn start_qr_login(&self) -> Result<QrLogin, BilibiliError> {
        let response: ApiResponse<QrGenerateData> = self
            .client
            .get(self.passport_url("/x/passport-login/web/qrcode/generate"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(QrLogin {
            url: data.url,
            key: data.qrcode_key,
        })
    }

    pub async fn poll_qr_login(&self, key: &str) -> Result<LoginPollState, BilibiliError> {
        let response: ApiResponse<QrPollData> = self
            .client
            .get(self.passport_url("/x/passport-login/web/qrcode/poll"))
            .query(&[("qrcode_key", key)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        match data.code {
            0 => Ok(LoginPollState::Authenticated {
                redirect_url: data.url.unwrap_or_default(),
            }),
            86038 => Ok(LoginPollState::Expired),
            86090 => Ok(LoginPollState::Scanned),
            86101 => Ok(LoginPollState::Waiting),
            code => Err(BilibiliError::UnknownQrState(code)),
        }
    }

    pub async fn search_videos(
        &self,
        keyword: &str,
        page: u32,
        signer: &WbiSigner,
    ) -> Result<SearchPage, BilibiliError> {
        self.search_videos_filtered(keyword, page, None, None, signer)
            .await
    }

    pub async fn search_videos_filtered(
        &self,
        keyword: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        signer: &WbiSigner,
    ) -> Result<SearchPage, BilibiliError> {
        self.search_videos_with_tid(keyword, page, order, duration, None, signer)
            .await
    }

    pub async fn search_videos_with_tid(
        &self,
        keyword: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
        signer: &WbiSigner,
    ) -> Result<SearchPage, BilibiliError> {
        self.search_videos_with_filters(keyword, page, order, duration, tid, None, signer)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search_videos_with_filters(
        &self,
        keyword: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
        pubtime_range: Option<&str>,
        signer: &WbiSigner,
    ) -> Result<SearchPage, BilibiliError> {
        let timestamp = unix_timestamp()?;
        let page = page.max(1);
        let page_value = page.to_string();
        let normalized_order = match order.unwrap_or("totalrank") {
            "click" => "click",
            "pubdate" => "pubdate",
            "dm" => "dm",
            "stow" => "stow",
            _ => "totalrank",
        };
        let duration_value = duration.filter(|&d| d <= 4).unwrap_or(0).to_string();
        let tid_value = tid
            .filter(|v| ALLOWED_SEARCH_TIDS.contains(v))
            .unwrap_or(0)
            .to_string();
        let pubtime_bounds = resolve_pubtime_bounds(pubtime_range, timestamp);
        let pubtime_begin_str = pubtime_bounds.map(|(begin, _)| begin.to_string());
        let pubtime_end_str = pubtime_bounds.map(|(_, end)| end.to_string());
        let mut base_params: Vec<(&str, &str)> = vec![
            ("keyword", keyword),
            ("page", &page_value),
            ("search_type", "video"),
            ("order", normalized_order),
            ("duration", &duration_value),
            ("tids", &tid_value),
        ];
        if let (Some(begin), Some(end)) = (pubtime_begin_str.as_deref(), pubtime_end_str.as_deref())
        {
            base_params.push(("pubtime_begin_s", begin));
            base_params.push(("pubtime_end_s", end));
        }
        let signed = signer.sign_at(&base_params, timestamp);
        let wbi_attempt: Result<SearchData, BilibiliError> = async {
            let response: ApiResponse<SearchData> = self
                .client
                .get(self.api_url("/x/web-interface/wbi/search/type"))
                .header(REFERER, "https://search.bilibili.com/")
                .query(&parse_signed_query(&signed))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            response.data()
        }
        .await;

        let needs_fallback = match &wbi_attempt {
            Ok(data) => {
                data.v_voucher
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|v| !v.is_empty())
                    || (pubtime_bounds.is_some() && page == 1 && data.result.is_empty())
            }
            Err(BilibiliError::Api {
                code: -412 | -352, ..
            }) => true,
            Err(_) => false,
        };

        let data = if needs_fallback {
            self.ensure_buvid3().await;
            let fallback_res: Result<SearchData, BilibiliError> = async {
                let response: ApiResponse<SearchData> = self
                    .client
                    .get(self.api_url("/x/web-interface/search/type"))
                    .header(REFERER, "https://search.bilibili.com/")
                    .query(&base_params)
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                response.data()
            }
            .await;
            match fallback_res {
                Ok(fb) => fb,
                Err(fb_err) => match wbi_attempt {
                    Ok(orig) => orig,
                    Err(_) => return Err(fb_err),
                },
            }
        } else {
            wbi_attempt?
        };

        Ok(SearchPage {
            items: data
                .result
                .into_iter()
                .filter(|video| !video.bvid.is_empty())
                .map(VideoSummary::from)
                .collect(),
            page,
            total: data.num_results,
            has_more: u64::from(page) * 20 < data.num_results,
        })
    }

    pub async fn search_users(
        &self,
        keyword: &str,
        page: u32,
        signer: &WbiSigner,
    ) -> Result<SearchUsersPage, BilibiliError> {
        self.search_users_filtered(keyword, page, None, None, signer)
            .await
    }

    pub async fn search_users_filtered(
        &self,
        keyword: &str,
        page: u32,
        order: Option<&str>,
        user_type: Option<u8>,
        signer: &WbiSigner,
    ) -> Result<SearchUsersPage, BilibiliError> {
        self.ensure_buvid3().await;
        let timestamp = unix_timestamp()?;
        let page = page.max(1);
        let page_value = page.to_string();
        let normalized_order = match order.map(str::trim) {
            Some("fans") => Some("fans"),
            Some("level") => Some("level"),
            _ => None,
        };
        let user_type_value = user_type
            .filter(|&v| matches!(v, 1 | 2 | 3))
            .map(|v| v.to_string());
        let mut base_params: Vec<(&str, &str)> = vec![
            ("keyword", keyword),
            ("page", &page_value),
            ("search_type", "bili_user"),
        ];
        if let Some(ord) = normalized_order {
            base_params.push(("order", ord));
            base_params.push(("order_sort", "0"));
        }
        if let Some(ut) = user_type_value.as_deref() {
            base_params.push(("user_type", ut));
        }

        let signed = signer.sign_at(&base_params, timestamp);
        let wbi_attempt: Result<SearchUsersData, BilibiliError> = async {
            let response: ApiResponse<SearchUsersData> = self
                .client
                .get(self.api_url("/x/web-interface/wbi/search/type"))
                .header(REFERER, "https://search.bilibili.com/")
                .query(&parse_signed_query(&signed))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(response.optional_data()?.unwrap_or_default())
        }
        .await;

        let needs_fallback = match &wbi_attempt {
            Ok(data) => {
                data.v_voucher
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|v| !v.is_empty())
                    || (page == 1 && data.result.is_empty())
            }
            Err(BilibiliError::Api {
                code: -412 | -352, ..
            }) => true,
            Err(_) => false,
        };

        let data = if needs_fallback {
            let fallback_res: Result<SearchUsersData, BilibiliError> = async {
                let response: ApiResponse<SearchUsersData> = self
                    .client
                    .get(self.api_url("/x/web-interface/search/type"))
                    .header(REFERER, "https://search.bilibili.com/")
                    .query(&base_params)
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                Ok(response.optional_data()?.unwrap_or_default())
            }
            .await;
            match fallback_res {
                Ok(fb) => fb,
                Err(fb_err) => match wbi_attempt {
                    Ok(orig) => orig,
                    Err(_) => return Err(fb_err),
                },
            }
        } else {
            wbi_attempt?
        };

        let items: Vec<SearchUserItem> = data
            .result
            .into_iter()
            .filter(|raw| !raw.mid.trim().is_empty())
            .map(SearchUserItem::from)
            .collect();
        let has_more = if data.num_pages > 0 {
            u64::from(page) < data.num_pages && !items.is_empty()
        } else {
            u64::from(page) * 20 < data.num_results && !items.is_empty()
        };
        Ok(SearchUsersPage {
            items,
            page,
            total: data.num_results,
            has_more,
        })
    }

    pub async fn search_pgc(
        &self,
        keyword: &str,
        search_type: &str,
        page: u32,
        signer: &WbiSigner,
    ) -> Result<SearchPgcPage, BilibiliError> {
        let search_type = match search_type.trim() {
            "media_bangumi" => "media_bangumi",
            "media_ft" => "media_ft",
            other => {
                return Err(BilibiliError::InvalidInput(format!(
                    "unsupported PGC search_type: {other}"
                )));
            }
        };
        let keyword = keyword.trim();
        let page = page.max(1);
        if keyword.is_empty() {
            return Ok(SearchPgcPage {
                search_type: search_type.to_owned(),
                items: Vec::new(),
                page,
                total: 0,
                has_more: false,
            });
        }
        self.ensure_buvid3().await;

        let page_value = page.to_string();
        let wbi_attempt: Result<SearchPgcData, BilibiliError> = async {
            let timestamp = unix_timestamp()?;
            let signed = signer.sign_at(
                &[
                    ("keyword", keyword),
                    ("page", &page_value),
                    ("search_type", search_type),
                ],
                timestamp,
            );
            let response: ApiResponse<SearchPgcData> = self
                .client
                .get(self.api_url("/x/web-interface/wbi/search/type"))
                .header(REFERER, "https://search.bilibili.com/")
                .query(&parse_signed_query(&signed))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(response.optional_data()?.unwrap_or_default())
        }
        .await;

        let needs_fallback = match &wbi_attempt {
            Ok(data) => {
                let has_voucher = data
                    .v_voucher
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|v| !v.is_empty());
                has_voucher || (data.result.is_empty() && data.num_results == 0)
            }
            Err(_) => true,
        };

        let data = if needs_fallback {
            let legacy_attempt: Result<SearchPgcData, BilibiliError> = async {
                let response: ApiResponse<SearchPgcData> = self
                    .client
                    .get(self.api_url("/x/web-interface/search/type"))
                    .header(REFERER, "https://search.bilibili.com/")
                    .query(&[
                        ("search_type", search_type),
                        ("keyword", keyword),
                        ("page", &page_value),
                    ])
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                Ok(response.optional_data()?.unwrap_or_default())
            }
            .await;
            match legacy_attempt {
                Ok(legacy) => legacy,
                Err(legacy_err) => match wbi_attempt {
                    Ok(wbi_data) => wbi_data,
                    Err(_) => return Err(legacy_err),
                },
            }
        } else {
            wbi_attempt?
        };

        let items: Vec<SearchPgcItem> = data
            .result
            .into_iter()
            .filter(|raw| raw.season_id > 0)
            .map(map_search_pgc_item)
            .collect();
        let has_more = if data.num_pages > 0 {
            u64::from(page) < data.num_pages && !items.is_empty()
        } else {
            u64::from(page) * 20 < data.num_results && !items.is_empty()
        };
        Ok(SearchPgcPage {
            search_type: search_type.to_owned(),
            items,
            page,
            total: data.num_results,
            has_more,
        })
    }

    pub async fn search_live_rooms(
        &self,
        keyword: &str,
        page: u32,
        signer: &WbiSigner,
    ) -> Result<SearchLiveRoomsPage, BilibiliError> {
        let keyword = keyword.trim();
        let page = page.max(1);
        if keyword.is_empty() {
            return Ok(SearchLiveRoomsPage {
                items: Vec::new(),
                page,
                total: 0,
                has_more: false,
            });
        }
        self.ensure_buvid3().await;

        let page_value = page.to_string();
        let wbi_attempt: Result<SearchLiveData, BilibiliError> = async {
            let timestamp = unix_timestamp()?;
            let signed = signer.sign_at(
                &[
                    ("keyword", keyword),
                    ("page", &page_value),
                    ("page_size", "20"),
                    ("search_type", "live_room"),
                ],
                timestamp,
            );
            let response: ApiResponse<SearchLiveData> = self
                .client
                .get(self.api_url("/x/web-interface/wbi/search/type"))
                .header(REFERER, "https://search.bilibili.com/")
                .query(&parse_signed_query(&signed))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            if matches!(response.code, -412 | -352) {
                return Err(BilibiliError::Api {
                    code: response.code,
                    message: response.message,
                });
            }
            Ok(response.optional_data()?.unwrap_or_default())
        }
        .await;

        let needs_fallback = match &wbi_attempt {
            Ok(data) => {
                let has_voucher = data
                    .v_voucher
                    .as_deref()
                    .map(str::trim)
                    .is_some_and(|v| !v.is_empty());
                let raw_items = extract_search_live_raw_items(data.result.as_ref());
                has_voucher || (raw_items.is_empty() && data.num_results == 0)
            }
            Err(_) => true,
        };

        let data = if needs_fallback {
            let legacy_attempt: Result<SearchLiveData, BilibiliError> = async {
                let response: ApiResponse<SearchLiveData> = self
                    .client
                    .get(self.api_url("/x/web-interface/search/type"))
                    .header(REFERER, "https://search.bilibili.com/")
                    .query(&[
                        ("search_type", "live_room"),
                        ("keyword", keyword),
                        ("page", &page_value),
                        ("page_size", "20"),
                    ])
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                Ok(response.optional_data()?.unwrap_or_default())
            }
            .await;
            match legacy_attempt {
                Ok(legacy) => legacy,
                Err(legacy_err) => match wbi_attempt {
                    Ok(wbi_data) => wbi_data,
                    Err(_) => return Err(legacy_err),
                },
            }
        } else {
            wbi_attempt?
        };

        let items: Vec<SearchLiveRoomItem> = extract_search_live_raw_items(data.result.as_ref())
            .into_iter()
            .filter(|raw| raw.roomid > 0)
            .map(map_search_live_room_item)
            .collect();
        let has_more = (u64::from(page) < data.num_pages)
            || (u64::from(page) * 20 < data.num_results && !items.is_empty());
        Ok(SearchLiveRoomsPage {
            items,
            page,
            total: data.num_results,
            has_more,
        })
    }

    pub async fn resolve_short_link(
        &self,
        raw_url: &str,
    ) -> Result<ResolvedShortLink, BilibiliError> {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return Err(BilibiliError::InvalidShortLink("短链不能为空".into()));
        }
        let parsed = reqwest::Url::parse(trimmed)
            .map_err(|_| BilibiliError::InvalidShortLink("短链格式无效".into()))?;
        let test_origin = self.allowed_subtitle_test_origin.as_ref();
        validate_short_link_entry_with_test(&parsed, test_origin)?;

        let mut current = parsed;
        for _hop in 0..3 {
            let head_resp = self.redirect_client.head(current.clone()).send().await?;
            let resp = if matches!(head_resp.status().as_u16(), 403 | 405 | 501) {
                drop(head_resp);
                self.redirect_client.get(current.clone()).send().await?
            } else {
                head_resp
            };
            let status = resp.status();
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                let location = resp
                    .headers()
                    .get(reqwest::header::LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| {
                        BilibiliError::InvalidShortLink("短链重定向缺少目标地址".into())
                    })?;
                let next = current.join(location).map_err(|_| {
                    BilibiliError::InvalidShortLink("短链重定向目标格式无效".into())
                })?;
                validate_hop_url_with_test(&next, test_origin)?;
                current = next;
                if !is_short_link_hop_host(&current, test_origin) {
                    return Ok(classify_bilibili_url(&current));
                }
                continue;
            }
            if status.is_success() {
                return Ok(classify_bilibili_url(&current));
            }
            return Err(BilibiliError::InvalidShortLink(format!(
                "短链解析失败（HTTP {}）",
                status.as_u16()
            )));
        }
        Err(BilibiliError::InvalidShortLink("短链重定向次数过多".into()))
    }

    pub async fn pgc_follow_list(
        &self,
        vmid: &str,
        follow_type: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, BilibiliError> {
        self.pgc_follow_list_filtered(vmid, follow_type, 0, page, page_size)
            .await
    }

    pub async fn pgc_follow_list_filtered(
        &self,
        vmid: &str,
        follow_type: u8,
        follow_status: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, BilibiliError> {
        let vmid = vmid.trim();
        if vmid.is_empty() {
            return Err(BilibiliError::NotAuthenticated);
        }
        if !matches!(follow_type, 1 | 2) {
            return Err(BilibiliError::InvalidInput(format!(
                "follow_type must be 1 or 2, got {follow_type}"
            )));
        }
        if !matches!(follow_status, 0..=3) {
            return Err(BilibiliError::InvalidInput(format!(
                "follow_status must be 0..=3, got {follow_status}"
            )));
        }
        let page = page.max(1);
        let page_size = page_size.clamp(1, 30);
        let response: ApiResponse<RawPgcFollowData> = self
            .client
            .get(self.api_url("/x/space/bangumi/follow/list"))
            .header(REFERER, format!("https://space.bilibili.com/{vmid}/bangumi"))
            .query(&[
                ("vmid", vmid.to_owned()),
                ("type", follow_type.to_string()),
                ("follow_status", follow_status.to_string()),
                ("pn", page.to_string()),
                ("ps", page_size.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<PgcFollowItem> = data
            .list
            .into_iter()
            .filter(|raw| raw.season_id > 0)
            .map(map_pgc_follow_item)
            .collect();
        let has_more =
            u64::from(page) * u64::from(page_size) < data.total && !items.is_empty();
        Ok(PgcFollowPage {
            follow_type,
            follow_status,
            items,
            page,
            page_size,
            total: data.total,
            has_more,
        })
    }

    pub async fn get_wbi_signer(&self) -> Result<WbiSigner, BilibiliError> {
        if let Ok(cache) = self.wbi_cache.lock()
            && let Some((fetched_at, signer)) = cache.as_ref()
            && fetched_at.elapsed() < WBI_CACHE_TTL
        {
            return Ok(signer.clone());
        }
        let response: ApiResponse<NavData> = self
            .client
            .get(self.api_url("/x/web-interface/nav"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data_allow(&[-101])?;
        let wbi = data.wbi_img.ok_or(BilibiliError::InvalidWbiKey)?;
        let image_key = key_from_url(&wbi.img_url).ok_or(BilibiliError::InvalidWbiKey)?;
        let sub_key = key_from_url(&wbi.sub_url).ok_or(BilibiliError::InvalidWbiKey)?;
        let signer = WbiSigner::new(&image_key, &sub_key);
        if let Ok(mut cache) = self.wbi_cache.lock() {
            *cache = Some((Instant::now(), signer.clone()));
        }
        Ok(signer)
    }

    pub async fn get_video_detail(
        &self,
        bvid: &str,
        signer: &WbiSigner,
    ) -> Result<VideoDetail, BilibiliError> {
        let trimmed = bvid.trim();
        if let Some(ep_id) = parse_pgc_ep_id(trimmed) {
            return self.get_pgc_detail(Some(ep_id), None, None, None).await;
        }
        if let Some(season_id) = parse_pgc_season_id(trimmed) {
            return self.get_pgc_detail(None, Some(season_id), None, None).await;
        }
        let signed = if let Some(aid) = parse_av_id(trimmed) {
            signer.sign_at(&[("aid", aid)], unix_timestamp()?)
        } else {
            signer.sign_at(&[("bvid", trimmed)], unix_timestamp()?)
        };
        let response: ApiResponse<ViewData> = self
            .client
            .get(self.api_url("/x/web-interface/wbi/view"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code != 0 {
            return Err(map_playback_api_error(response.code, response.message, None));
        }
        let data = response.data()?;
        let restriction_hint =
            detect_view_playback_hint(&data.redirect_url, data.is_upower_exclusive);
        self.record_playback_hint(&data.bvid, data.aid, restriction_hint);
        if restriction_hint.is_none()
            && let Some((pgc_ep_id, pgc_season_id)) =
                parse_redirect_pgc_target(&data.redirect_url)
        {
            return self
                .get_pgc_detail(
                    pgc_ep_id,
                    pgc_season_id,
                    Some(&data.bvid),
                    Some(&data),
                )
                .await;
        }
        let author_id = data
            .owner
            .mid
            .filter(|&mid| mid > 0)
            .map(|mid| mid.to_string());
        let author_avatar = data
            .owner
            .face
            .filter(|face| !face.trim().is_empty())
            .map(normalize_image_url);
        let stats = VideoStats {
            view: data.stat.view,
            like: data.stat.like,
            coin: data.stat.coin,
            favorite: data.stat.favorite,
            reply: data.stat.reply,
            danmaku: data.stat.danmaku,
            share: data.stat.share,
        };
        let staff: Vec<VideoStaffMember> = data
            .staff
            .into_iter()
            .filter_map(|member| {
                let mid = member.mid.trim().to_owned();
                let name = member.name.trim().to_owned();
                if mid.is_empty() || mid == "0" || name.is_empty() {
                    return None;
                }
                let title = member.title.trim().to_owned();
                Some(VideoStaffMember {
                    mid,
                    title: if title.is_empty() { "成员".into() } else { title },
                    name,
                    avatar_url: normalize_image_url(member.face),
                    follower: member.follower,
                })
            })
            .collect();
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: data.bvid,
                title: data.title,
                creator: data.owner.name,
                duration_ms: data.duration * 1_000,
                play_count: data.stat.view,
                cover_url: normalize_image_url(data.pic),
                aid: data.aid,
                author_id: author_id.clone(),
                author_avatar: author_avatar.clone(),
                danmaku_count: Some(data.stat.danmaku),
                pubdate: data.pubdate,
                rcmd_reason: None,
                editorial_note: None,
            },
            description: data.desc,
            parts: data
                .pages
                .into_iter()
                .map(|part| VideoPart {
                    cid: part.cid,
                    page: part.page,
                    title: part.part,
                    duration_ms: part.duration * 1_000,
                })
                .collect(),
            aid: data.aid,
            author_id,
            author_avatar,
            pubdate: data.pubdate,
            stats: Some(stats),
            relation: None,
            season: data.ugc_season.and_then(map_ugc_season),
            pgc: None,
            staff,
        })
    }

    pub fn lookup_pgc_ep_id(&self, video_id: &str, cid: u64) -> Option<u64> {
        if let Some(ep_id) = parse_pgc_ep_id(video_id) {
            return Some(ep_id);
        }
        let cache = self.pgc_ep_map.lock().ok()?;
        if cid > 0
            && let Some(&ep_id) = cache.by_cid.get(&cid)
        {
            return Some(ep_id);
        }
        let key = video_id.trim();
        if !key.is_empty()
            && let Some(&ep_id) = cache.by_bvid.get(key)
        {
            return Some(ep_id);
        }
        None
    }

    fn record_pgc_ep(&self, bvid: &str, cid: u64, ep_id: u64) {
        if ep_id == 0 {
            return;
        }
        let Ok(mut cache) = self.pgc_ep_map.lock() else {
            return;
        };
        let key = bvid.trim().to_owned();
        if !key.is_empty() {
            if !cache.by_bvid.contains_key(&key) {
                while cache.by_bvid.len() >= PGC_EP_MAP_MAX_ENTRIES {
                    let Some(oldest) = cache.bvid_order.pop_front() else {
                        break;
                    };
                    cache.by_bvid.remove(&oldest);
                }
                cache.bvid_order.push_back(key.clone());
            }
            cache.by_bvid.insert(key, ep_id);
        }
        if cid > 0 {
            if !cache.by_cid.contains_key(&cid) {
                while cache.by_cid.len() >= PGC_EP_MAP_MAX_ENTRIES {
                    let Some(oldest) = cache.cid_order.pop_front() else {
                        break;
                    };
                    cache.by_cid.remove(&oldest);
                }
                cache.cid_order.push_back(cid);
            }
            cache.by_cid.insert(cid, ep_id);
        }
    }

    async fn get_pgc_detail(
        &self,
        ep_id: Option<u64>,
        season_id: Option<u64>,
        preserve_bvid: Option<&str>,
        fallback_view: Option<&ViewData>,
    ) -> Result<VideoDetail, BilibiliError> {
        let mut query: Vec<(&str, String)> = Vec::with_capacity(1);
        if let Some(ep) = ep_id.filter(|&v| v > 0) {
            query.push(("ep_id", ep.to_string()));
        } else if let Some(ss) = season_id.filter(|&v| v > 0) {
            query.push(("season_id", ss.to_string()));
        } else {
            return Err(BilibiliError::Api {
                code: -400,
                message: "PLAYBACK_VIDEO_UNAVAILABLE: 缺少剧集编号".into(),
            });
        }
        let response: PgcApiResponse<RawPgcSeason> = self
            .client
            .get(self.api_url("/pgc/view/web/season"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 || response.code == -401 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(map_playback_api_error(response.code, response.message, None));
        }
        let season = response.result.ok_or_else(|| BilibiliError::Api {
            code: -404,
            message: "PLAYBACK_VIDEO_UNAVAILABLE: 剧集信息不存在".into(),
        })?;

        let resolved_season_id = if season.season_id > 0 {
            season.season_id
        } else {
            season_id.unwrap_or(0)
        };
        let live_user_status = if self.session().is_some() && resolved_season_id > 0 {
            self.fetch_pgc_user_status(resolved_season_id).await
        } else {
            None
        };
        let merged_user_status: Option<RawPgcUserStatus> =
            match (live_user_status, season.user_status.as_ref()) {
                (Some(mut live), fallback) => {
                    if live.progress.is_none() {
                        live.progress = fallback.and_then(|u| u.progress.clone());
                    }
                    Some(live)
                }
                (None, fallback) => fallback.cloned(),
            };

        let last_ep_id = merged_user_status
            .as_ref()
            .and_then(|u| u.progress.as_ref())
            .map(|p| p.last_ep_id)
            .filter(|&v| v > 0);
        let find_ep = |target_id: u64| -> Option<&RawPgcEpisode> {
            season
                .episodes
                .iter()
                .find(|ep| ep.id == target_id)
                .or_else(|| {
                    season
                        .section
                        .iter()
                        .flat_map(|sec| sec.episodes.iter())
                        .find(|ep| ep.id == target_id)
                })
        };
        let target = ep_id
            .and_then(find_ep)
            .or_else(|| last_ep_id.and_then(find_ep))
            .or_else(|| season.episodes.first())
            .or_else(|| {
                season
                    .section
                    .iter()
                    .find_map(|sec| sec.episodes.first())
            })
            .cloned()
            .ok_or_else(|| BilibiliError::Api {
                code: -404,
                message: "PLAYBACK_VIDEO_UNAVAILABLE: 该剧集暂无可播分集".into(),
            })?;

        for ep in season
            .episodes
            .iter()
            .chain(season.section.iter().flat_map(|s| s.episodes.iter()))
        {
            self.record_pgc_ep(&ep.bvid, ep.cid, ep.id);
        }
        self.record_pgc_ep(&target.bvid, target.cid, target.id);
        if let Some(orig) = preserve_bvid.map(str::trim).filter(|s| !s.is_empty()) {
            self.record_pgc_ep(orig, target.cid, target.id);
        }

        let season_type = season.season_type;
        let season_title = if !season.season_title.trim().is_empty() {
            season.season_title.trim().to_owned()
        } else {
            season.title.trim().to_owned()
        };
        let main_ep_count = season.episodes.len();

        let map_ep = |ep: &RawPgcEpisode| -> VideoSeasonEpisode {
            let ep_label = format_pgc_ep_label(ep.title.trim(), season_type);
            let long_t = ep.long_title.trim();
            let row_title = if !ep_label.is_empty()
                && !long_t.is_empty()
                && long_t != ep_label
                && long_t != ep.title.trim()
            {
                format!("{ep_label} {long_t}")
            } else if !ep_label.is_empty() {
                ep_label
            } else if !long_t.is_empty() {
                long_t.to_owned()
            } else if !ep.show_title.trim().is_empty() {
                ep.show_title.trim().to_owned()
            } else {
                format!("第 {} 集", ep.id)
            };
            let badge = non_empty_trimmed(&ep.badge);
            let ep_bvid = if ep.bvid.trim().is_empty() {
                format!("ep{}", ep.id)
            } else {
                ep.bvid.trim().to_owned()
            };
            // IMPORTANT: Bilibili `/pgc/view/web/season` `episodes[].duration` is ALREADY in ms!
            VideoSeasonEpisode {
                ep_id: ep.id,
                aid: ep.aid,
                bvid: ep_bvid,
                cid: ep.cid,
                title: row_title,
                duration_ms: ep.duration,
                cover_url: normalize_image_url(ep.cover.clone()),
                badge,
                is_pgc: true,
            }
        };

        let mut sections: Vec<VideoSeasonSection> = Vec::new();
        if !season.episodes.is_empty() {
            sections.push(VideoSeasonSection {
                section_id: 0,
                title: "正片".into(),
                episodes: season.episodes.iter().map(&map_ep).collect(),
            });
        }
        for sec in &season.section {
            if sec.episodes.is_empty() {
                continue;
            }
            let sec_title = if sec.title.trim().is_empty() {
                "预告与花絮".into()
            } else {
                sec.title.trim().to_owned()
            };
            sections.push(VideoSeasonSection {
                section_id: sec.id,
                title: sec_title,
                episodes: sec.episodes.iter().map(&map_ep).collect(),
            });
        }

        let season_cover = non_empty_trimmed(&season.horizontal_cover_169)
            .or_else(|| non_empty_trimmed(&season.horizontal_cover_1610))
            .or_else(|| non_empty_trimmed(&season.cover))
            .map(normalize_image_url);
        let total_ep_count = if season.total > 0 {
            season.total
        } else {
            sections.iter().map(|s| s.episodes.len() as u64).sum()
        };
        let video_season = (!sections.is_empty()).then_some(VideoSeason {
            season_id: season.season_id,
            title: season_title.clone(),
            cover_url: season_cover.clone(),
            ep_count: total_ep_count,
            sections,
        });

        let summary_bvid = preserve_bvid
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| non_empty_trimmed(&target.bvid))
            .unwrap_or_else(|| format!("ep{}", target.id));
        let display_title = format_pgc_display_title(
            &season_title,
            &target.title,
            &target.long_title,
            main_ep_count,
            season_type,
        );
        let ep_label = format_pgc_ep_label(target.title.trim(), season_type);
        let ep_title = if !ep_label.is_empty()
            && !target.long_title.trim().is_empty()
            && target.long_title.trim() != ep_label
        {
            format!("{} {}", ep_label, target.long_title.trim())
        } else if !ep_label.is_empty() {
            ep_label
        } else {
            target.long_title.trim().to_owned()
        };

        // IMPORTANT: `target.duration` is ALREADY in milliseconds!
        let duration_ms = if target.duration > 0 {
            target.duration
        } else {
            fallback_view.map_or(0, |v| v.duration.saturating_mul(1_000))
        };
        let cover_url = non_empty_trimmed(&target.cover)
            .map(normalize_image_url)
            .or_else(|| season_cover.clone())
            .or_else(|| fallback_view.map(|v| normalize_image_url(v.pic.clone())))
            .unwrap_or_default();

        let (creator, author_id, author_avatar) = if let Some(up) = season.up_info.as_ref()
            && !up.uname.trim().is_empty()
        {
            (
                up.uname.trim().to_owned(),
                (up.mid > 0).then(|| up.mid.to_string()),
                non_empty_trimmed(&up.avatar).map(normalize_image_url),
            )
        } else if let Some(view) = fallback_view
            && !view.owner.name.trim().is_empty()
        {
            (
                view.owner.name.trim().to_owned(),
                view.owner.mid.filter(|&m| m > 0).map(|m| m.to_string()),
                view.owner
                    .face
                    .as_deref()
                    .and_then(non_empty_trimmed)
                    .map(normalize_image_url),
            )
        } else {
            (
                pgc_default_publisher(season_type).to_owned(),
                None,
                None,
            )
        };

        let raw_stat = season.stat.unwrap_or_default();
        let stats = VideoStats {
            view: if raw_stat.views > 0 {
                raw_stat.views
            } else {
                fallback_view.map_or(0, |v| v.stat.view)
            },
            like: if raw_stat.likes > 0 {
                raw_stat.likes
            } else {
                fallback_view.map_or(0, |v| v.stat.like)
            },
            coin: if raw_stat.coins > 0 {
                raw_stat.coins
            } else {
                fallback_view.map_or(0, |v| v.stat.coin)
            },
            favorite: if raw_stat.favorites > 0 {
                raw_stat.favorites
            } else {
                fallback_view.map_or(0, |v| v.stat.favorite)
            },
            reply: if raw_stat.reply > 0 {
                raw_stat.reply
            } else {
                fallback_view.map_or(0, |v| v.stat.reply)
            },
            danmaku: if raw_stat.danmakus > 0 {
                raw_stat.danmakus
            } else {
                fallback_view.map_or(0, |v| v.stat.danmaku)
            },
            share: if raw_stat.share > 0 {
                raw_stat.share
            } else {
                fallback_view.map_or(0, |v| v.stat.share)
            },
        };

        let aid = (target.aid > 0).then_some(target.aid);
        let following = merged_user_status
            .as_ref()
            .is_some_and(|status| status.follow == 1);
        let publish_status = season
            .new_ep
            .as_ref()
            .and_then(|ep| non_empty_trimmed(&ep.desc))
            .or_else(|| {
                season
                    .publish
                    .as_ref()
                    .and_then(|p| non_empty_trimmed(&p.pub_time_show))
            })
            .unwrap_or_default();
        let rating_score = season
            .rating
            .as_ref()
            .filter(|r| r.score.is_finite() && r.score > 0.0)
            .map(|r| format!("{:.1}", r.score));
        let (last_ep_id, last_time_ms, last_finished) = merged_user_status
            .as_ref()
            .and_then(|status| status.progress.as_ref())
            .map(|prog| {
                let ep = (prog.last_ep_id > 0).then_some(prog.last_ep_id);
                let finished = prog.last_time < 0;
                let time_ms = if prog.last_time > 0 {
                    Some((prog.last_time as u64).saturating_mul(1_000))
                } else {
                    None
                };
                (ep, time_ms, finished)
            })
            .unwrap_or((None, None, false));
        let follow_status = if following {
            merged_user_status
                .as_ref()
                .map(|status| status.follow_status)
                .filter(|&v| matches!(v, 1 | 2 | 3))
                .map(|v| v as u8)
        } else {
            None
        };
        let mut seen_season_ids = HashSet::new();
        let related_seasons: Vec<PgcSeasonRef> = season
            .seasons
            .into_iter()
            .filter_map(|raw| {
                if raw.season_id == 0 || !seen_season_ids.insert(raw.season_id) {
                    return None;
                }
                let label = non_empty_trimmed(&raw.season_title)
                    .or_else(|| non_empty_trimmed(&raw.title))
                    .unwrap_or_else(|| format!("第 {} 季", raw.season_id));
                Some(PgcSeasonRef {
                    season_id: raw.season_id,
                    season_title: label,
                    badge: raw.badge.trim().to_owned(),
                    cover_url: normalize_image_url(raw.cover),
                })
            })
            .collect();
        let pgc_meta = PgcMeta {
            season_id: season.season_id,
            ep_id: target.id,
            media_id: season.media_id,
            season_type,
            season_title: season_title.clone(),
            ep_title: ep_title.clone(),
            badge: non_empty_trimmed(&target.badge),
            publish_status,
            rating_score,
            following,
            is_preview: false,
            can_interact: aid.is_some(),
            last_ep_id,
            last_time_ms,
            last_finished,
            follow_status,
            seasons: related_seasons,
        };
        let description = if !season.evaluate.trim().is_empty() {
            season.evaluate.trim().to_owned()
        } else {
            fallback_view.map(|v| v.desc.clone()).unwrap_or_default()
        };
        let pubdate = target
            .pub_time
            .filter(|&v| v > 0)
            .or_else(|| fallback_view.and_then(|v| v.pubdate));
        let part_title = if !ep_title.is_empty() {
            ep_title
        } else {
            display_title.clone()
        };

        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: summary_bvid,
                title: display_title,
                creator,
                duration_ms,
                play_count: stats.view,
                cover_url,
                aid,
                author_id: author_id.clone(),
                author_avatar: author_avatar.clone(),
                danmaku_count: Some(stats.danmaku),
                pubdate,
                rcmd_reason: None,
                editorial_note: None,
            },
            description,
            parts: vec![VideoPart {
                cid: target.cid,
                page: 1,
                title: part_title,
                duration_ms,
            }],
            aid,
            author_id,
            author_avatar,
            pubdate,
            stats: Some(stats),
            relation: Some(VideoRelation {
                liked: false,
                coined: 0,
                favorited: false,
                following,
            }),
            season: video_season,
            pgc: Some(pgc_meta),
            staff: Vec::new(),
        })
    }

    async fn fetch_pgc_user_status(&self, season_id: u64) -> Option<RawPgcUserStatus> {
        if season_id == 0 || self.session().is_none() {
            return None;
        }
        let response: PgcApiResponse<RawPgcUserStatus> = self
            .client
            .get(self.api_url("/pgc/view/web/season/user/status"))
            .header(
                REFERER,
                format!("https://www.bilibili.com/bangumi/play/ss{season_id}"),
            )
            .query(&[("season_id", season_id.to_string())])
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        if response.code != 0 {
            return None;
        }
        response.result
    }

    pub async fn get_pgc_play_url(
        &self,
        ep_id: u64,
        cid: u64,
        quality: u32,
    ) -> Result<PgcResolvedPlayUrl, BilibiliError> {
        let ep_value = ep_id.to_string();
        let cid_value = cid.to_string();
        let quality_value = quality.to_string();
        let referer = format!("https://www.bilibili.com/bangumi/play/ep{ep_id}");
        let mut query = vec![
            ("ep_id", ep_value.as_str()),
            ("qn", quality_value.as_str()),
            ("fnval", "4048"),
            ("fnver", "0"),
            ("fourk", "1"),
            ("try_look", "1"),
        ];
        if cid > 0 {
            query.push(("cid", cid_value.as_str()));
        }
        let response: PgcApiResponse<PgcPlayUrlResult> = self
            .client
            .get(self.api_url("/pgc/player/web/playurl"))
            .header(REFERER, referer)
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 || response.code == -401 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(map_playback_api_error(response.code, response.message, None));
        }
        let result = response.result.ok_or_else(|| BilibiliError::Api {
            code: -404,
            message: "PLAYBACK_VIDEO_UNAVAILABLE: 未获取到剧集播放流".into(),
        })?;
        if result.is_drm {
            return Err(BilibiliError::Api {
                code: -10403,
                message: "PLAYBACK_REGION_RESTRICTED: 该剧集受 DRM 版权保护，暂不支持站内播放"
                    .into(),
            });
        }
        let is_preview = result.is_preview == 1;
        let actual_quality = if result.quality == 0 {
            quality
        } else {
            result.quality
        };
        if let Some(dash) = result.dash {
            let mut audio: Vec<MediaStream> = dash.audio.into_iter().map(MediaStream::from).collect();
            // Ingest Hi-Res lossless stereo FLAC (30251); intentionally ignore `dash.dolby`!
            if let Some(flac) = dash.flac
                && let Some(mut flac_audio) = flac.audio
                && !flac_audio.resolved_base_url().trim().is_empty()
            {
                if flac_audio.id == 0 {
                    flac_audio.id = 30251;
                }
                if flac_audio.codecs.trim().is_empty() {
                    flac_audio.codecs = "fLaC".into();
                }
                if flac_audio.mime_type.trim().is_empty()
                    && flac_audio.mime_type_snake.trim().is_empty()
                {
                    flac_audio.mime_type = "audio/mp4".into();
                }
                audio.push(MediaStream::from(flac_audio));
            }
            let video: Vec<MediaStream> = dash.video.into_iter().map(MediaStream::from).collect();
            if !video.is_empty() && !audio.is_empty() {
                return Ok(PgcResolvedPlayUrl {
                    resolved: ResolvedPlayUrl::Dash(PlayStreams { video, audio }),
                    is_preview,
                });
            }
        }
        let progressive = result
            .durl
            .into_iter()
            .chain(result.durls.into_iter().flat_map(|group| group.durl))
            .find(|item| !item.url.trim().is_empty());
        if let Some(stream) = progressive {
            return Ok(PgcResolvedPlayUrl {
                resolved: ResolvedPlayUrl::Progressive(MediaStream {
                    quality: actual_quality,
                    url: stream.url,
                    backup_urls: stream.backup_url,
                    codecs: String::new(),
                    mime_type: "video/mp4".into(),
                    ..Default::default()
                }),
                is_preview,
            });
        }
        Err(BilibiliError::Api {
            code: -1,
            message: "PLAYBACK_VIDEO_UNAVAILABLE: 该剧集暂无可用清晰度流".into(),
        })
    }

    pub async fn pgc_follow(
        &self,
        season_id: u64,
        follow: bool,
    ) -> Result<bool, BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let path = if follow {
            "/pgc/web/follow/add"
        } else {
            "/pgc/web/follow/del"
        };
        let body = {
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            ser.append_pair("season_id", &season_id.to_string());
            ser.append_pair("csrf", &csrf);
            ser.finish()
        };
        let response: PgcApiResponse<Value> = self
            .client
            .post(self.api_url(path))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(
                REFERER,
                format!("https://www.bilibili.com/bangumi/play/ss{season_id}"),
            )
            .body(body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 || response.code == -401 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        Ok(follow)
    }

    pub async fn pgc_follow_status_update(
        &self,
        season_id: u64,
        status: u8,
    ) -> Result<u8, BilibiliError> {
        if season_id == 0 {
            return Err(BilibiliError::InvalidInput("season_id 无效".into()));
        }
        if !matches!(status, 1 | 2 | 3) {
            return Err(BilibiliError::InvalidInput(format!(
                "追番状态仅支持 1（想看）、2（在看）或 3（看过），收到 {status}"
            )));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let body = {
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            ser.append_pair("season_id", &season_id.to_string());
            ser.append_pair("status", &status.to_string());
            ser.append_pair("csrf", &csrf);
            ser.finish()
        };
        let response: PgcApiResponse<Value> = self
            .client
            .post(self.api_url("/pgc/web/follow/status/update"))
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(
                REFERER,
                format!("https://www.bilibili.com/bangumi/play/ss{season_id}"),
            )
            .body(body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 || response.code == -401 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        Ok(status)
    }

    pub async fn pgc_timeline(
        &self,
        timeline_type: u8,
        before: u8,
        after: u8,
        force_refresh: bool,
    ) -> Result<PgcTimelineResult, BilibiliError> {
        if !matches!(timeline_type, 1 | 4) {
            return Err(BilibiliError::InvalidInput(format!(
                "时间表类型仅支持 1（番剧）或 4（国创），收到 {timeline_type}"
            )));
        }
        let before = before.min(6);
        let after = after.min(6);
        let cache_key = (timeline_type, before, after);
        if !force_refresh {
            let guard = self
                .pgc_timeline_cache
                .lock()
                .expect("pgc timeline cache poisoned");
            if let Some((fetched_at, cached)) = guard.get(&cache_key)
                && fetched_at.elapsed() < PGC_TIMELINE_CACHE_TTL
            {
                return Ok(cached.clone());
            }
        }

        let response: PgcTimelineApiResponse = self
            .client
            .get(self.api_url("/pgc/web/timeline"))
            .header(REFERER, "https://www.bilibili.com/anime/timeline/")
            .query(&[
                ("types", timeline_type.to_string()),
                ("before", before.to_string()),
                ("after", after.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let raw_days = response.result.or(response.data).unwrap_or_default();
        let days: Vec<PgcTimelineDay> = raw_days
            .into_iter()
            .map(|day| {
                let episodes: Vec<PgcTimelineEpisode> = day
                    .episodes
                    .into_iter()
                    .filter(|ep| ep.season_id > 0 || ep.episode_id > 0)
                    .map(|ep| {
                        let cover_url = non_empty_trimmed(&ep.cover)
                            .or_else(|| non_empty_trimmed(&ep.square_cover))
                            .or_else(|| non_empty_trimmed(&ep.ep_cover))
                            .map(normalize_image_url)
                            .unwrap_or_default();
                        let follows = {
                            let trimmed = ep.follows.trim();
                            if trimmed.is_empty() || trimmed == "-" {
                                String::new()
                            } else {
                                trimmed.to_owned()
                            }
                        };
                        PgcTimelineEpisode {
                            season_id: ep.season_id,
                            ep_id: ep.episode_id,
                            title: ep.title.trim().to_owned(),
                            cover_url,
                            pub_time: ep.pub_time.trim().to_owned(),
                            pub_ts: ep.pub_ts,
                            pub_index: ep.pub_index.trim().to_owned(),
                            published: ep.published,
                            delayed: ep.delay,
                            delay_index: ep.delay_index.trim().to_owned(),
                            delay_reason: ep.delay_reason.trim().to_owned(),
                            follows,
                        }
                    })
                    .collect();
                PgcTimelineDay {
                    date: day.date.trim().to_owned(),
                    date_ts: day.date_ts,
                    day_of_week: day.day_of_week.clamp(1, 7) as u8,
                    is_today: day.is_today,
                    episodes,
                }
            })
            .collect();

        let result = PgcTimelineResult {
            timeline_type,
            days,
        };
        {
            let mut guard = self
                .pgc_timeline_cache
                .lock()
                .expect("pgc timeline cache poisoned");
            if !guard.contains_key(&cache_key) && guard.len() >= PGC_TIMELINE_CACHE_MAX_ENTRIES {
                if let Some(oldest_key) = guard
                    .iter()
                    .min_by_key(|(_, (fetched_at, _))| *fetched_at)
                    .map(|(key, _)| *key)
                {
                    guard.remove(&oldest_key);
                }
            }
            guard.insert(cache_key, (Instant::now(), result.clone()));
        }
        Ok(result)
    }

    pub async fn video_ai_summary(
        &self,
        bvid: &str,
        cid: u64,
        up_mid: Option<&str>,
    ) -> Result<VideoAiSummary, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let bvid = bvid.trim();
        let lower = bvid.to_ascii_lowercase();
        if bvid.is_empty() || lower.starts_with("ep") || lower.starts_with("ss") || cid == 0 {
            return Err(BilibiliError::InvalidInput(
                "AI 总结仅支持有效的 UGC 视频 bvid 与 cid".into(),
            ));
        }
        let cache_key = (bvid.to_owned(), cid);
        {
            let mut guard = self
                .ai_summary_cache
                .lock()
                .expect("ai summary cache poisoned");
            if let Some((fetched_at, cached)) = guard.entries.get(&cache_key).cloned()
                && fetched_at.elapsed() < AI_SUMMARY_CACHE_TTL
            {
                if let Some(pos) = guard.order.iter().position(|k| k == &cache_key) {
                    guard.order.remove(pos);
                }
                guard.order.push_back(cache_key);
                return Ok(cached);
            }
        }

        let signer = self.get_wbi_signer().await?;
        let cid_str = cid.to_string();
        let mut params: Vec<(&str, &str)> = vec![
            ("bvid", bvid),
            ("cid", cid_str.as_str()),
        ];
        if let Some(mid) = up_mid
            .map(str::trim)
            .filter(|m| !m.is_empty() && *m != "0" && m.bytes().all(|b| b.is_ascii_digit()))
        {
            params.push(("up_mid", mid));
        }
        let signed = signer.sign_at(&params, unix_timestamp()?);
        let response: ApiResponse<RawAiSummaryData> = self
            .client
            .get(self.api_url("/x/web-interface/view/conclusion/get"))
            .header(REFERER, format!("https://www.bilibili.com/video/{bvid}"))
            .header(ORIGIN, "https://www.bilibili.com")
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 || response.code == -401 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let result = match response.data {
            Some(data) if data.code == -1 => VideoAiSummary {
                status: "unsupported".into(),
                summary: String::new(),
                outline: Vec::new(),
            },
            Some(data) if data.code == 0 => {
                if let Some(mr) = data.model_result {
                    let summary = strip_html(mr.summary.trim());
                    let outline: Vec<AiSummaryOutline> = mr
                        .outline
                        .into_iter()
                        .filter_map(|sec| {
                            let title = strip_html(sec.title.trim());
                            let part_outline: Vec<AiSummaryPartOutline> = sec
                                .part_outline
                                .into_iter()
                                .filter_map(|pt| {
                                    let content = strip_html(pt.content.trim());
                                    (!content.is_empty()).then_some(AiSummaryPartOutline {
                                        timestamp: pt.timestamp,
                                        content,
                                    })
                                })
                                .collect();
                            if title.is_empty() && part_outline.is_empty() {
                                return None;
                            }
                            Some(AiSummaryOutline {
                                title,
                                timestamp: sec.timestamp,
                                part_outline,
                            })
                        })
                        .collect();
                    if matches!(mr.result_type, 1 | 2)
                        && (!summary.is_empty() || !outline.is_empty())
                    {
                        VideoAiSummary {
                            status: "available".into(),
                            summary,
                            outline,
                        }
                    } else {
                        VideoAiSummary {
                            status: "empty".into(),
                            summary: String::new(),
                            outline: Vec::new(),
                        }
                    }
                } else {
                    VideoAiSummary {
                        status: "empty".into(),
                        summary: String::new(),
                        outline: Vec::new(),
                    }
                }
            }
            _ => VideoAiSummary {
                status: "empty".into(),
                summary: String::new(),
                outline: Vec::new(),
            },
        };

        {
            let mut guard = self
                .ai_summary_cache
                .lock()
                .expect("ai summary cache poisoned");
            if let Some(pos) = guard.order.iter().position(|k| k == &cache_key) {
                guard.order.remove(pos);
            }
            while guard.entries.len() >= AI_SUMMARY_CACHE_MAX_ENTRIES {
                if let Some(oldest) = guard.order.pop_front() {
                    guard.entries.remove(&oldest);
                } else {
                    break;
                }
            }
            guard.order.push_back(cache_key.clone());
            guard.entries.insert(cache_key, (Instant::now(), result.clone()));
        }
        Ok(result)
    }

    async fn fetch_emote_packages(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<RawEmotePackage>, BilibiliError> {
        let response: ApiResponse<RawEmotePanelData> = self
            .client
            .get(self.api_url(path))
            .query(query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        Ok(response.data.map(|d| d.packages).unwrap_or_default())
    }

    pub async fn comments_emote_panel(
        &self,
        business: &str,
    ) -> Result<EmotePanelResult, BilibiliError> {
        let trimmed = business.trim();
        let business = if trimmed.is_empty() { "reply" } else { trimmed };
        if !matches!(business, "reply" | "dynamic") {
            return Err(BilibiliError::InvalidInput(format!(
                "表情面板 business 仅支持 reply 或 dynamic，收到 {business}"
            )));
        }
        let is_authed = self.session().is_some();
        let cache_key = (business.to_owned(), is_authed);
        {
            let guard = self
                .emote_panel_cache
                .lock()
                .expect("emote panel cache poisoned");
            if let Some((fetched_at, cached)) = guard.get(&cache_key)
                && fetched_at.elapsed() < EMOTE_PANEL_CACHE_TTL
            {
                return Ok(cached.clone());
            }
        }

        let raw_packages = if is_authed {
            match self
                .fetch_emote_packages(
                    "/x/emote/user/panel/web",
                    &[("business", business.to_owned())],
                )
                .await
            {
                Ok(pkgs) if !pkgs.is_empty() => pkgs,
                _ => {
                    self.fetch_emote_packages(
                        "/x/emote/package",
                        &[
                            ("business", business.to_owned()),
                            ("ids", "1,4".to_owned()),
                        ],
                    )
                    .await?
                }
            }
        } else {
            self.fetch_emote_packages(
                "/x/emote/package",
                &[
                    ("business", business.to_owned()),
                    ("ids", "1,4".to_owned()),
                ],
            )
            .await?
        };

        let is_http_img = |raw: &str| -> bool {
            let t = raw.trim();
            t.starts_with("https://") || t.starts_with("http://") || t.starts_with("//")
        };

        let mut packages: Vec<EmotePackage> = Vec::new();
        for pkg in raw_packages {
            if packages.len() >= EMOTE_PANEL_MAX_PACKAGES {
                break;
            }
            let mut emotes: Vec<EmoteItem> = Vec::new();
            for item in pkg.emote {
                if emotes.len() >= EMOTE_PANEL_MAX_PER_PACKAGE {
                    break;
                }
                let text = item.text.trim().to_owned();
                if text.is_empty() {
                    continue;
                }
                let raw_is_text = item.emote_type == 4 || !is_http_img(&item.url);
                let url = if raw_is_text {
                    None
                } else {
                    let normalized = normalize_image_url(item.url);
                    (!normalized.is_empty()).then_some(normalized)
                };
                let is_text = raw_is_text || url.is_none();
                let size = if item.meta.as_ref().is_some_and(|m| m.size == 2) {
                    2
                } else {
                    1
                };
                emotes.push(EmoteItem {
                    id: item.id,
                    text,
                    url,
                    size,
                    is_text,
                });
            }
            if emotes.is_empty() {
                continue;
            }
            let icon_url = if is_http_img(&pkg.url) {
                let normalized = normalize_image_url(pkg.url);
                (!normalized.is_empty()).then_some(normalized)
            } else {
                None
            };
            let name = {
                let n = pkg.text.trim();
                if n.is_empty() {
                    format!("表情包 {}", pkg.id)
                } else {
                    n.to_owned()
                }
            };
            packages.push(EmotePackage {
                id: pkg.id,
                name,
                icon_url,
                package_type: pkg.package_type.min(255) as u8,
                emotes,
            });
        }

        let result = EmotePanelResult {
            business: business.to_owned(),
            packages,
        };
        {
            let mut guard = self
                .emote_panel_cache
                .lock()
                .expect("emote panel cache poisoned");
            guard.insert(cache_key, (Instant::now(), result.clone()));
        }
        Ok(result)
    }

    fn record_playback_hint(&self, bvid: &str, aid: Option<u64>, hint: Option<&'static str>) {
        let key = bvid.trim().to_owned();
        if key.is_empty() {
            return;
        }
        let Ok(mut cache) = self.playback_hints.lock() else {
            return;
        };
        let mut keys = vec![key];
        if let Some(aid) = aid.filter(|&v| v > 0) {
            keys.push(format!("av{aid}"));
        }
        for k in keys {
            if let Some(code) = hint {
                if !cache.entries.contains_key(&k) {
                    while cache.entries.len() >= PLAYBACK_HINTS_MAX_ENTRIES {
                        let Some(oldest) = cache.order.pop_front() else {
                            break;
                        };
                        cache.entries.remove(&oldest);
                    }
                    cache.order.push_back(k.clone());
                }
                cache.entries.insert(k, code);
            } else {
                cache.entries.remove(&k);
            }
        }
    }

    fn lookup_playback_hint(&self, bvid: &str) -> Option<&'static str> {
        let trimmed = bvid.trim();
        let cache = self.playback_hints.lock().ok()?;
        cache.entries.get(trimmed).copied().or_else(|| {
            parse_av_id(trimmed)
                .and_then(|aid| cache.entries.get(&format!("av{aid}")).copied())
        })
    }

    pub async fn get_play_url(
        &self,
        bvid: &str,
        cid: u64,
        quality: u32,
        signer: &WbiSigner,
    ) -> Result<ResolvedPlayUrl, BilibiliError> {
        let cid_value = cid.to_string();
        let quality_value = quality.to_string();
        let id_param = if let Some(aid) = parse_av_id(bvid) {
            ("avid", aid)
        } else {
            ("bvid", bvid.trim())
        };
        let signed = signer.sign_at(
            &[
                id_param,
                ("cid", &cid_value),
                ("fnval", "4048"),
                ("fourk", "1"),
                ("qn", &quality_value),
                ("try_look", "1"),
            ],
            unix_timestamp()?,
        );
        let response: ApiResponse<PlayUrlData> = self
            .client
            .get(self.api_url("/x/player/wbi/playurl"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let hint = self.lookup_playback_hint(bvid);
        if response.code != 0 {
            return Err(map_playback_api_error(response.code, response.message, hint));
        }
        let data = response
            .data
            .ok_or_else(|| map_missing_stream_error(hint, "DASH streams are missing"))?;
        let actual_quality = if data.quality == 0 {
            quality
        } else {
            data.quality
        };
        if let Some(dash) = data.dash {
            let mut audio: Vec<MediaStream> = dash.audio.into_iter().map(MediaStream::from).collect();
            // Ingest Hi-Res lossless stereo FLAC (30251) when present; intentionally ignore `dash.dolby`
            // so multi-channel E-AC-3/AC-3 never leaks into WebCodecs stereo decoding.
            if let Some(flac) = dash.flac
                && let Some(mut flac_audio) = flac.audio
                && !flac_audio.resolved_base_url().trim().is_empty()
            {
                if flac_audio.id == 0 {
                    flac_audio.id = 30251;
                }
                if flac_audio.codecs.trim().is_empty() {
                    flac_audio.codecs = "fLaC".into();
                }
                if flac_audio.mime_type.trim().is_empty()
                    && flac_audio.mime_type_snake.trim().is_empty()
                {
                    flac_audio.mime_type = "audio/mp4".into();
                }
                audio.push(MediaStream::from(flac_audio));
            }
            let video: Vec<MediaStream> = dash.video.into_iter().map(MediaStream::from).collect();
            if !video.is_empty() && !audio.is_empty() {
                return Ok(ResolvedPlayUrl::Dash(PlayStreams { video, audio }));
            }
        }
        if let Some(stream) = data
            .durl
            .into_iter()
            .find(|item| !item.url.trim().is_empty())
        {
            return Ok(ResolvedPlayUrl::Progressive(MediaStream {
                quality: actual_quality,
                url: stream.url,
                backup_urls: stream.backup_url,
                codecs: String::new(),
                mime_type: "video/mp4".into(),
                ..Default::default()
            }));
        }
        Err(map_missing_stream_error(hint, "DASH streams are missing"))
    }

    pub async fn get_play_streams(
        &self,
        bvid: &str,
        cid: u64,
        quality: u32,
        signer: &WbiSigner,
    ) -> Result<PlayStreams, BilibiliError> {
        match self.get_play_url(bvid, cid, quality, signer).await? {
            ResolvedPlayUrl::Dash(streams) => Ok(streams),
            ResolvedPlayUrl::Progressive(stream) => Ok(PlayStreams {
                video: vec![stream],
                audio: Vec::new(),
            }),
        }
    }

    pub async fn get_progressive_stream(
        &self,
        bvid: &str,
        cid: u64,
        quality: u32,
        signer: &WbiSigner,
    ) -> Result<MediaStream, BilibiliError> {
        let cid_value = cid.to_string();
        let quality_value = quality.to_string();
        let id_param = if let Some(aid) = parse_av_id(bvid) {
            ("avid", aid)
        } else {
            ("bvid", bvid.trim())
        };
        let signed = signer.sign_at(
            &[
                id_param,
                ("cid", &cid_value),
                ("fnval", "0"),
                ("qn", &quality_value),
                ("try_look", "1"),
            ],
            unix_timestamp()?,
        );
        let response: ApiResponse<PlayUrlData> = self
            .client
            .get(self.api_url("/x/player/wbi/playurl"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let hint = self.lookup_playback_hint(bvid);
        if response.code != 0 {
            return Err(map_playback_api_error(response.code, response.message, hint));
        }
        let data = response
            .data
            .ok_or_else(|| map_missing_stream_error(hint, "progressive stream is missing"))?;
        let actual_quality = if data.quality == 0 {
            quality
        } else {
            data.quality
        };
        let stream = data
            .durl
            .into_iter()
            .find(|item| !item.url.trim().is_empty())
            .ok_or_else(|| map_missing_stream_error(hint, "progressive stream is missing"))?;
        Ok(MediaStream {
            quality: actual_quality,
            url: stream.url,
            backup_urls: stream.backup_url,
            codecs: String::new(),
            mime_type: "video/mp4".into(),
            ..Default::default()
        })
    }

    pub async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, BilibiliError> {
        let page = page.max(1);
        let fresh_idx = fresh_idx.max(1);
        match category {
            "rcmd" => {
                if let Ok(feed) = self.fetch_rcmd_feed(page, fresh_idx).await
                    && !feed.items.is_empty()
                {
                    return Ok(feed);
                }
                let mut fallback = self.fetch_popular_feed(page).await?;
                fallback.category = "rcmd".into();
                fallback.fresh_idx = fresh_idx;
                Ok(fallback)
            }
            "popular"
            | "weekly"
            | "precious"
            | "rank_all"
            | "rank_anime"
            | "rank_music"
            | "rank_game"
            | "rank_knowledge"
            | "rank_tech"
            | "rank_life"
            | "rank_food"
            | "rank_kichiku"
            | "rank_cinephile"
            | "rank_doc" => self.ranking_board(category, page).await,
            "rank_cover" => self.fetch_rank_cover_feed().await,
            "music" => self.fetch_region_feed("music", 3, page).await,
            "cover" => self.fetch_region_feed("cover", 31, page).await,
            "performance" => self.fetch_region_feed("performance", 59, page).await,
            "live" => self.fetch_region_feed("live", 29, page).await,
            _ => {
                let mut fallback = self.fetch_popular_feed(page).await?;
                fallback.category = category.to_owned();
                Ok(fallback)
            }
        }
    }

    async fn fetch_rcmd_feed(
        &self,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, BilibiliError> {
        let signer = self.get_wbi_signer().await?;
        // Bilibili's anonymous rcmd feed keys pagination on `fresh_idx` and ignores
        // an unsent `page` cursor. Combine the pull-to-refresh generation (`fresh_idx`)
        // with the infinite-scroll `page` number so scroll pages advance cleanly and
        // pull-to-refresh jumps to a disjoint batch instead of replaying page 2.
        let request_fresh_idx = fresh_idx
            .max(1)
            .saturating_sub(1)
            .saturating_mul(32)
            .saturating_add(page.max(1));
        let fresh_idx_str = request_fresh_idx.to_string();
        let signed = signer.sign_at(
            &[
                ("ps", "20"),
                ("fresh_type", "4"),
                ("fresh_idx", &fresh_idx_str),
                ("fresh_idx_1h", &fresh_idx_str),
                ("feed_version", "V8"),
            ],
            unix_timestamp()?,
        );
        let response: ApiResponse<RcmdFeedData> = self
            .client
            .get(self.api_url("/x/web-interface/wbi/index/top/feed/rcmd"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let items: Vec<VideoSummary> = data
            .item
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let has_more = !items.is_empty();
        Ok(FeedPage {
            category: "rcmd".into(),
            items,
            page,
            fresh_idx,
            has_more,
            chart_label: None,
        })
    }

    async fn fetch_popular_feed(&self, page: u32) -> Result<FeedPage, BilibiliError> {
        let response: ApiResponse<PopularFeedData> = self
            .client
            .get(self.api_url("/x/web-interface/popular"))
            .query(&[("pn", page.to_string()), ("ps", "20".into())])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let items: Vec<VideoSummary> = data
            .list
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let has_more = !data.no_more && !items.is_empty();
        Ok(FeedPage {
            category: "popular".into(),
            items,
            page,
            fresh_idx: page,
            has_more,
            chart_label: None,
        })
    }

    pub async fn weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, BilibiliError> {
        if let Ok(cache) = self.weekly_series_cache.lock()
            && let Some((fetched_at, issues)) = cache.as_ref()
            && fetched_at.elapsed() < WEEKLY_SERIES_CACHE_TTL
        {
            return Ok(issues.clone());
        }
        self.ensure_buvid3().await;
        let list_resp: ApiResponse<WeeklySeriesListData> = self
            .client
            .get(self.api_url("/x/web-interface/popular/series/list"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let list_data = list_resp.data()?;
        let issues: Vec<WeeklySeriesIssue> = list_data
            .list
            .into_iter()
            .filter_map(|entry| {
                let number = u32::try_from(entry.number).ok().filter(|&n| n > 0)?;
                let name = entry.name.trim().to_owned();
                let subject = entry.subject.trim().to_owned();
                let label = if !name.is_empty() {
                    name.clone()
                } else {
                    format!("第 {number} 期")
                };
                Some(WeeklySeriesIssue {
                    number,
                    subject,
                    name,
                    label,
                })
            })
            .collect();
        if !issues.is_empty()
            && let Ok(mut cache) = self.weekly_series_cache.lock()
        {
            *cache = Some((Instant::now(), issues.clone()));
        }
        Ok(issues)
    }

    async fn fetch_weekly_feed(&self, page: u32) -> Result<FeedPage, BilibiliError> {
        self.ensure_buvid3().await;
        if let Ok(issues) = self.weekly_series_list().await
            && let Some(latest) = issues.first()
            && let Ok(feed) = self
                .fetch_weekly_issue_feed(latest.number, Some(&latest.name), page)
                .await
            && !feed.items.is_empty()
        {
            return Ok(feed);
        }
        let mut fallback = self.fetch_popular_feed(1).await?;
        fallback.category = "weekly".into();
        fallback.page = page;
        fallback.fresh_idx = page;
        fallback.chart_label = None;
        Ok(fallback)
    }

    async fn fetch_weekly_issue_feed(
        &self,
        number: u32,
        fallback_name: Option<&str>,
        page: u32,
    ) -> Result<FeedPage, BilibiliError> {
        self.ensure_buvid3().await;
        let one_resp: ApiResponse<WeeklySeriesOneData> = self
            .client
            .get(self.api_url("/x/web-interface/popular/series/one"))
            .query(&[("number", number.to_string())])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let one_data = one_resp.data()?;
        let fallback_trimmed = fallback_name.map(str::trim).filter(|s| !s.is_empty());
        let chart_label = one_data
            .config
            .as_ref()
            .and_then(|cfg| {
                if !cfg.name.trim().is_empty() {
                    Some(cfg.name.trim().to_owned())
                } else if let Some(fb) = fallback_trimmed {
                    Some(fb.to_owned())
                } else if !cfg.label.trim().is_empty() {
                    Some(cfg.label.trim().to_owned())
                } else if !cfg.subject.trim().is_empty() {
                    Some(cfg.subject.trim().to_owned())
                } else {
                    None
                }
            })
            .or_else(|| fallback_trimmed.map(str::to_owned))
            .unwrap_or_else(|| format!("第 {number} 期"));

        let all_items: Vec<VideoSummary> = one_data
            .list
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let page_size: usize = 20;
        let offset = (page.saturating_sub(1) as usize).saturating_mul(page_size);
        let has_more = offset.saturating_add(page_size) < all_items.len();
        let items: Vec<VideoSummary> = all_items
            .into_iter()
            .skip(offset)
            .take(page_size)
            .collect();
        Ok(FeedPage {
            category: "weekly".into(),
            items,
            page,
            fresh_idx: page,
            has_more,
            chart_label: Some(chart_label),
        })
    }

    pub async fn ranking_board(&self, board: &str, page: u32) -> Result<FeedPage, BilibiliError> {
        self.ranking_board_with_issue(board, page, None).await
    }

    pub async fn ranking_board_with_issue(
        &self,
        board: &str,
        page: u32,
        weekly_number: Option<u32>,
    ) -> Result<FeedPage, BilibiliError> {
        let page = page.max(1);
        match board {
            "popular" => self.fetch_popular_feed(page).await,
            "weekly" => {
                if let Some(num) = weekly_number.filter(|&n| n > 0) {
                    // Explicit historical issue: NEVER silently fall back to popular feed on error/empty.
                    self.fetch_weekly_issue_feed(num, None, page).await
                } else {
                    self.fetch_weekly_feed(page).await
                }
            }
            "precious" => self.fetch_precious_feed(page).await,
            "rank_all" => self.fetch_ranking_v2_board("rank_all", 0, "全站排行榜", page).await,
            "rank_anime" => self.fetch_ranking_v2_board("rank_anime", 1, "动画排行榜", page).await,
            "rank_music" => self.fetch_ranking_v2_board("rank_music", 3, "音乐区热门榜", page).await,
            "rank_game" => self.fetch_ranking_v2_board("rank_game", 4, "游戏排行榜", page).await,
            "rank_knowledge" => self.fetch_ranking_v2_board("rank_knowledge", 36, "知识排行榜", page).await,
            "rank_tech" => self.fetch_ranking_v2_board("rank_tech", 188, "科技排行榜", page).await,
            "rank_life" => self.fetch_ranking_v2_board("rank_life", 160, "生活排行榜", page).await,
            "rank_food" => self.fetch_ranking_v2_board("rank_food", 211, "美食排行榜", page).await,
            "rank_kichiku" => self.fetch_ranking_v2_board("rank_kichiku", 119, "鬼畜排行榜", page).await,
            "rank_cinephile" => self.fetch_ranking_v2_board("rank_cinephile", 181, "影视排行榜", page).await,
            "rank_doc" => self.fetch_ranking_v2_board("rank_doc", 177, "纪录片排行榜", page).await,
            _ => self.fetch_popular_feed(page).await,
        }
    }

    async fn fetch_precious_feed(&self, page: u32) -> Result<FeedPage, BilibiliError> {
        self.ensure_buvid3().await;
        let response: ApiResponse<PreciousFeedData> = self
            .client
            .get(self.api_url("/x/web-interface/popular/precious"))
            .query(&[("page_size", "20".to_owned()), ("page", page.to_string())])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let label = {
            let trimmed = data.title.trim();
            if trimmed.is_empty() {
                "入站必刷".to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        let all_items: Vec<VideoSummary> = data
            .list
            .into_iter()
            .filter(|item| !item.bvid.trim().is_empty())
            .map(VideoSummary::from)
            .collect();
        let page_size: usize = 20;
        let (items, has_more) = if all_items.len() > page_size {
            let offset = (page.saturating_sub(1) as usize).saturating_mul(page_size);
            let more = offset.saturating_add(page_size) < all_items.len();
            let slice = all_items.into_iter().skip(offset).take(page_size).collect();
            (slice, more)
        } else {
            let more = !all_items.is_empty() && all_items.len() >= page_size && page < 5;
            (all_items, more)
        };
        Ok(FeedPage {
            category: "precious".into(),
            items,
            page,
            fresh_idx: page,
            has_more,
            chart_label: Some(label),
        })
    }

    async fn fetch_ranking_v2_board(
        &self,
        board: &str,
        rid: u32,
        label: &str,
        page: u32,
    ) -> Result<FeedPage, BilibiliError> {
        if let Ok(raw_items) = self.fetch_ranking_v2_raw(rid).await {
            let all_items: Vec<VideoSummary> = raw_items
                .into_iter()
                .filter(|item| !item.bvid.is_empty())
                .map(VideoSummary::from)
                .collect();
            if !all_items.is_empty() {
                let page_size: usize = 20;
                let offset = (page.saturating_sub(1) as usize).saturating_mul(page_size);
                let has_more = offset.saturating_add(page_size) < all_items.len();
                let items: Vec<VideoSummary> = all_items
                    .into_iter()
                    .skip(offset)
                    .take(page_size)
                    .collect();
                return Ok(FeedPage {
                    category: board.to_owned(),
                    items,
                    page,
                    fresh_idx: page,
                    has_more,
                    chart_label: Some(label.to_owned()),
                });
            }
        }
        if rid > 0 {
            let mut fallback = self.fetch_region_feed(board, rid, page).await?;
            fallback.chart_label = Some(label.to_owned());
            Ok(fallback)
        } else {
            let mut fallback = self.fetch_popular_feed(page).await?;
            fallback.category = board.to_owned();
            fallback.chart_label = Some(label.to_owned());
            Ok(fallback)
        }
    }

    async fn fetch_rank_cover_feed(&self) -> Result<FeedPage, BilibiliError> {
        const TARGET_ITEMS: usize = 20;
        let mut items: Vec<VideoSummary> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        if let Ok(region_items) = self.fetch_ranking_region_raw(31, 7).await {
            for raw in region_items {
                if raw.bvid.trim().is_empty() || !seen.insert(raw.bvid.clone()) {
                    continue;
                }
                items.push(VideoSummary::from(raw));
                if items.len() >= TARGET_ITEMS {
                    break;
                }
            }
        }

        if items.len() < TARGET_ITEMS
            && let Ok(music_items) = self.fetch_ranking_v2_raw(3).await
        {
            let mut deferred: Vec<ArchiveItem> = Vec::new();
            for raw in music_items {
                if raw.bvid.trim().is_empty() || seen.contains(&raw.bvid) {
                    continue;
                }
                if matches!(raw.tid, 31 | 59) {
                    seen.insert(raw.bvid.clone());
                    items.push(VideoSummary::from(raw));
                    if items.len() >= TARGET_ITEMS {
                        break;
                    }
                } else {
                    deferred.push(raw);
                }
            }
            if items.len() < 10 {
                for raw in deferred {
                    if !seen.insert(raw.bvid.clone()) {
                        continue;
                    }
                    items.push(VideoSummary::from(raw));
                    if items.len() >= TARGET_ITEMS {
                        break;
                    }
                }
            }
        }

        if items.is_empty() {
            let mut fallback = self.fetch_region_feed("rank_cover", 31, 1).await?;
            fallback.chart_label = Some("翻唱区热门榜".into());
            return Ok(fallback);
        }

        items.truncate(TARGET_ITEMS);
        Ok(FeedPage {
            category: "rank_cover".into(),
            items,
            page: 1,
            fresh_idx: 1,
            has_more: false,
            chart_label: Some("翻唱区热门榜".into()),
        })
    }

    async fn fetch_ranking_region_raw(
        &self,
        rid: u32,
        day: u32,
    ) -> Result<Vec<RankingRegionItem>, BilibiliError> {
        let response: ApiResponse<RankingRegionData> = self
            .client
            .get(self.api_url("/x/web-interface/ranking/region"))
            .query(&[
                ("rid", rid.to_string()),
                ("day", day.to_string()),
                ("original", "0".into()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(response.data()?.into_items())
    }

    async fn fetch_ranking_v2_raw(&self, rid: u32) -> Result<Vec<ArchiveItem>, BilibiliError> {
        self.ensure_buvid3().await;
        let rid_str = rid.to_string();
        let params: Vec<(&str, &str)> = vec![("rid", &rid_str), ("type", "all")];
        let query: Vec<(String, String)> = match self.get_wbi_signer().await {
            Ok(signer) => parse_signed_query(&signer.sign_at(&params, unix_timestamp()?)),
            Err(_) => params
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        };
        let response: ApiResponse<RankingFeedData> = self
            .client
            .get(self.api_url("/x/web-interface/ranking/v2"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(response.data()?.list)
    }

    async fn fetch_region_feed(
        &self,
        category: &str,
        rid: u32,
        page: u32,
    ) -> Result<FeedPage, BilibiliError> {
        let region_result = self.fetch_dynamic_region(category, rid, page).await;
        if let Ok(feed) = &region_result
            && !feed.items.is_empty()
        {
            return region_result;
        }
        if page == 1
            && let Ok(ranking) = self.fetch_ranking_v2(category, rid).await
            && !ranking.items.is_empty()
        {
            return Ok(ranking);
        }
        if let Ok(ranked) = self.fetch_newlist_rank(category, rid, page).await
            && !ranked.items.is_empty()
        {
            return Ok(ranked);
        }
        if let Ok(newlist) = self.fetch_newlist(category, rid, page).await
            && !newlist.items.is_empty()
        {
            return Ok(newlist);
        }
        region_result
    }

    async fn fetch_newlist_rank(
        &self,
        category: &str,
        rid: u32,
        page: u32,
    ) -> Result<FeedPage, BilibiliError> {
        let now = unix_timestamp()?;
        let time_to = yyyymmdd_from_unix_secs(now);
        let time_from = yyyymmdd_from_unix_secs(now.saturating_sub(30 * 86_400));
        let response: ApiResponse<NewlistRankData> = self
            .client
            .get(self.api_url("/x/web-interface/newlist_rank"))
            .query(&[
                ("main_ver", "v3".to_owned()),
                ("search_type", "video".to_owned()),
                ("view_type", "hot_rank".to_owned()),
                ("copy_right", "-1".to_owned()),
                ("new_web_tag", "1".to_owned()),
                ("order", "click".to_owned()),
                ("cate_id", rid.to_string()),
                ("page", page.to_string()),
                ("pagesize", "20".to_owned()),
                ("time_from", time_from),
                ("time_to", time_to),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let items: Vec<VideoSummary> = data
            .result
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let has_more = u64::from(page) * 20 < data.num_results && !items.is_empty();
        Ok(FeedPage {
            category: category.to_owned(),
            items,
            page,
            fresh_idx: page,
            has_more,
            chart_label: None,
        })
    }

    async fn fetch_newlist(
        &self,
        category: &str,
        rid: u32,
        page: u32,
    ) -> Result<FeedPage, BilibiliError> {
        let response: ApiResponse<RegionFeedData> = self
            .client
            .get(self.api_url("/x/web-interface/newlist"))
            .query(&[
                ("rid", rid.to_string()),
                ("type", "0".into()),
                ("pn", page.to_string()),
                ("ps", "20".into()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let items: Vec<VideoSummary> = data
            .archives
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let has_more = data
            .page
            .map(|p| u64::from(page) * u64::from(p.size.max(20)) < p.count)
            .unwrap_or(!items.is_empty());
        Ok(FeedPage {
            category: category.to_owned(),
            items,
            page,
            fresh_idx: page,
            has_more,
            chart_label: None,
        })
    }

    async fn fetch_dynamic_region(
        &self,
        category: &str,
        rid: u32,
        page: u32,
    ) -> Result<FeedPage, BilibiliError> {
        let response: ApiResponse<RegionFeedData> = self
            .client
            .get(self.api_url("/x/web-interface/dynamic/region"))
            .query(&[
                ("rid", rid.to_string()),
                ("pn", page.to_string()),
                ("ps", "20".into()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let items: Vec<VideoSummary> = data
            .archives
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let has_more = data
            .page
            .map(|p| u64::from(page) * u64::from(p.size.max(20)) < p.count)
            .unwrap_or(!items.is_empty());
        Ok(FeedPage {
            category: category.to_owned(),
            items,
            page,
            fresh_idx: page,
            has_more,
            chart_label: None,
        })
    }

    async fn fetch_ranking_v2(&self, category: &str, rid: u32) -> Result<FeedPage, BilibiliError> {
        let list = self.fetch_ranking_v2_raw(rid).await?;
        let items: Vec<VideoSummary> = list
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        Ok(FeedPage {
            category: category.to_owned(),
            items,
            page: 1,
            fresh_idx: 1,
            has_more: false,
            chart_label: None,
        })
    }

    pub async fn related_videos(&self, bvid: &str) -> Result<Vec<VideoSummary>, BilibiliError> {
        let id_param = if let Some(aid) = parse_av_id(bvid) {
            ("aid", aid)
        } else {
            ("bvid", bvid.trim())
        };
        let response: ApiResponse<Vec<ArchiveItem>> = self
            .client
            .get(self.api_url("/x/web-interface/archive/related"))
            .query(&[id_param])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let items = response.data()?;
        Ok(items
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect())
    }

    pub async fn video_relation(&self, bvid: &str, owner_mid: Option<&str>) -> VideoRelation {
        if self.session().is_none() {
            return VideoRelation::default();
        }
        let like_fut = async {
            let resp: ApiResponse<i64> = self
                .client
                .get(self.api_url("/x/web-interface/archive/has/like"))
                .query(&[("bvid", bvid)])
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .json()
                .await
                .ok()?;
            Some(resp.data().ok()? == 1)
        };
        let coin_fut = async {
            let resp: ApiResponse<HasCoinsData> = self
                .client
                .get(self.api_url("/x/web-interface/archive/coins"))
                .query(&[("bvid", bvid)])
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .json()
                .await
                .ok()?;
            Some(resp.data().ok()?.multiply)
        };
        let fav_fut = async {
            let resp: ApiResponse<FavouredData> = self
                .client
                .get(self.api_url("/x/v2/fav/video/favoured"))
                .query(&[("aid", bvid)])
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .json()
                .await
                .ok()?;
            Some(resp.data().ok()?.favoured)
        };
        let follow_fut = async {
            let mid = owner_mid.map(str::trim).filter(|m| !m.is_empty())?;
            self.fetch_following_status(mid).await
        };
        let (liked, coined, favorited, following) =
            tokio::join!(like_fut, coin_fut, fav_fut, follow_fut);
        VideoRelation {
            liked: liked.unwrap_or(false),
            coined: coined.unwrap_or(0),
            favorited: favorited.unwrap_or(false),
            following: following.unwrap_or(false),
        }
    }

    async fn fetch_following_status(&self, mid: &str) -> Option<bool> {
        let resp: ApiResponse<RelationData> = self
            .client
            .get(self.api_url("/x/relation"))
            .query(&[("fid", mid)])
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        let data = resp.data().ok()?;
        Some(data.attribute == 2 || data.attribute == 6)
    }

    pub async fn comments_main(
        &self,
        aid: u64,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, BilibiliError> {
        self.comments_main_typed(aid, 1, sort, next, offset).await
    }

    pub async fn comments_main_typed(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, BilibiliError> {
        self.comments_main_typed_with_seek(oid, reply_type, sort, next, offset, None)
            .await
    }

    pub async fn comments_main_typed_with_seek(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
        seek_rpid: Option<u64>,
    ) -> Result<CommentsPage, BilibiliError> {
        let reply_type = validate_reply_type(reply_type)?;
        let mode = match sort {
            "time" | "latest" | "2" => "2",
            _ => "3",
        };
        // The WBI endpoint only consumes an opaque offset. Sending an empty
        // one for a numeric continuation silently returns page one again.
        if next > 0 && offset.is_none_or(|v| v.trim().is_empty()) {
            return self.fetch_comments_legacy_main(oid, reply_type, mode, next).await;
        }
        let wbi_result = self
            .fetch_comments_wbi_main(oid, reply_type, mode, offset, seek_rpid)
            .await;
        match wbi_result {
            Ok(page) => Ok(page),
            Err(
                err @ BilibiliError::Api {
                    code: -404 | 12002 | 12006 | 12022 | 12051 | 12052,
                    ..
                },
            ) => Err(err),
            // Do not retry an offset-only cursor as numeric page zero.
            Err(err) if next == 0 && offset.is_some_and(|s| !s.trim().is_empty()) => Err(err),
            Err(_) => {
                self.fetch_comments_legacy_main(oid, reply_type, mode, next)
                    .await
            }
        }
    }

    async fn fetch_comments_wbi_main(
        &self,
        oid: u64,
        reply_type: u32,
        mode: &str,
        offset: Option<&str>,
        seek_rpid: Option<u64>,
    ) -> Result<CommentsPage, BilibiliError> {
        let signer = self.get_wbi_signer().await?;
        let oid_str = oid.to_string();
        let type_str = reply_type.to_string();
        let seek_str = seek_rpid
            .filter(|&v| v > 0)
            .map(|v| v.to_string())
            .unwrap_or_default();
        let pagination_str = serde_json::json!({ "offset": offset.unwrap_or("") }).to_string();
        let signed = signer.sign_at(
            &[
                ("oid", &oid_str),
                ("type", &type_str),
                ("mode", mode),
                ("plat", "1"),
                ("seek_rpid", &seek_str),
                ("pagination_str", &pagination_str),
            ],
            unix_timestamp()?,
        );
        let response: ApiResponse<ReplyMainData> = self
            .client
            .get(self.api_url("/x/v2/reply/wbi/main"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(map_reply_main_page(oid, reply_type, data))
    }

    async fn fetch_comments_legacy_main(
        &self,
        oid: u64,
        reply_type: u32,
        mode: &str,
        next: u64,
    ) -> Result<CommentsPage, BilibiliError> {
        let response: ApiResponse<ReplyMainData> = self
            .client
            .get(self.api_url("/x/v2/reply/main"))
            .query(&[
                ("oid", oid.to_string()),
                ("type", reply_type.to_string()),
                ("mode", mode.to_owned()),
                ("next", next.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(map_reply_main_page(oid, reply_type, data))
    }

    pub async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, BilibiliError> {
        self.comments_replies_typed(aid, 1, root, page, page_size)
            .await
    }

    pub async fn comments_replies_typed(
        &self,
        oid: u64,
        reply_type: u32,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, BilibiliError> {
        let reply_type = validate_reply_type(reply_type)?;
        let page = page.max(1);
        let page_size = page_size.clamp(1, 50);
        let response: ApiResponse<ReplySubData> = self
            .client
            .get(self.api_url("/x/v2/reply/reply"))
            .query(&[
                ("oid", oid.to_string()),
                ("type", reply_type.to_string()),
                ("root", root.to_string()),
                ("pn", page.to_string()),
                ("ps", page_size.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let upper_mid = data
            .upper
            .as_ref()
            .map(|upper| upper.mid.clone())
            .filter(|mid| !mid.is_empty());
        let total = data.page.as_ref().map_or(0, |p| p.count);
        let root_item = data
            .root
            .map(|reply| map_raw_reply(reply, upper_mid.as_deref(), false));
        let items: Vec<CommentItem> = data
            .replies
            .into_iter()
            .map(|reply| map_raw_reply(reply, upper_mid.as_deref(), false))
            .collect();
        let has_more = u64::from(page) * u64::from(page_size) < total && !items.is_empty();
        Ok(CommentRepliesPage {
            aid: oid,
            root: root_item,
            items,
            page,
            page_size,
            total,
            has_more,
        })
    }

    pub async fn post_comment(
        &self,
        aid: u64,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, BilibiliError> {
        self.post_comment_typed(aid, 1, message, root, parent).await
    }

    pub async fn post_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, BilibiliError> {
        let reply_type = validate_reply_type(reply_type)?;
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let mut params = vec![
            ("oid", oid.to_string()),
            ("type", reply_type.to_string()),
            ("message", message.to_owned()),
            ("plat", "1".into()),
            ("csrf", csrf),
        ];
        if let Some(root) = root.filter(|&value| value > 0) {
            params.push(("root", root.to_string()));
        }
        if let Some(parent) = parent.filter(|&value| value > 0) {
            params.push(("parent", parent.to_string()));
        }
        let response: ApiResponse<ReplyAddData> = self.post_form("/x/v2/reply/add", &params).await?;
        let data = response.data()?;
        if let Some(reply) = data.reply {
            return Ok(map_raw_reply(reply, None, false));
        }
        Ok(CommentItem {
            rpid: data.rpid,
            root: root.unwrap_or(0),
            parent: parent.unwrap_or(0),
            member_mid: String::new(),
            member_name: String::new(),
            member_avatar: String::new(),
            member_level: 0,
            is_up: false,
            is_pinned: false,
            message: message.to_owned(),
            emotes: Vec::new(),
            pictures: Vec::new(),
            mentions: BTreeMap::new(),
            like_count: 0,
            liked: false,
            up_liked: false,
            reply_count: 0,
            ctime: unix_timestamp().unwrap_or(0),
            location: None,
            replies_preview: Vec::new(),
        })
    }

    pub async fn like_comment(
        &self,
        aid: u64,
        rpid: u64,
        liked: bool,
    ) -> Result<(), BilibiliError> {
        self.like_comment_typed(aid, 1, rpid, liked).await
    }

    pub async fn like_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
        liked: bool,
    ) -> Result<(), BilibiliError> {
        let reply_type = validate_reply_type(reply_type)?;
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("oid", oid.to_string()),
            ("type", reply_type.to_string()),
            ("rpid", rpid.to_string()),
            ("action", if liked { "1" } else { "0" }.into()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self.post_form("/x/v2/reply/action", &params).await?;
        response.check_ok()
    }

    pub async fn interact_video(
        &self,
        bvid: &str,
        action: &str,
        multiply: u8,
        select_like: bool,
        target_mid: Option<&str>,
    ) -> Result<InteractResult, BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        match action {
            "like" | "unlike" => {
                let is_like = action == "like";
                let params = vec![
                    ("bvid", bvid.to_owned()),
                    ("like", if is_like { "1" } else { "2" }.into()),
                    ("csrf", csrf),
                ];
                let response: ApiResponse<Value> =
                    self.post_form("/x/web-interface/archive/like", &params).await?;
                response.check_ok()?;
                Ok(InteractResult {
                    action: action.to_owned(),
                    liked: Some(is_like),
                    coined: None,
                    favorited: None,
                    following: None,
                    message: None,
                })
            }
            "coin" => {
                let mul = multiply.clamp(1, 2);
                let params = vec![
                    ("bvid", bvid.to_owned()),
                    ("multiply", mul.to_string()),
                    ("select_like", if select_like { "1" } else { "0" }.into()),
                    ("csrf", csrf),
                ];
                let response: ApiResponse<CoinAddData> =
                    self.post_form("/x/web-interface/coin/add", &params).await?;
                if response.code != 0 {
                    return Err(BilibiliError::Api {
                        code: response.code,
                        message: response.message,
                    });
                }
                let liked = response
                    .data
                    .and_then(|d| d.like)
                    .or(select_like.then_some(true));
                Ok(InteractResult {
                    action: "coin".into(),
                    liked,
                    coined: Some(u32::from(mul)),
                    favorited: None,
                    following: None,
                    message: None,
                })
            }
            "triple" => {
                let params = vec![("bvid", bvid.to_owned()), ("csrf", csrf)];
                let response: ApiResponse<TripleData> = self
                    .post_form("/x/web-interface/archive/like/triple", &params)
                    .await?;
                let data = response.data()?;
                let coined = data
                    .multiply
                    .unwrap_or(if data.coin { 2 } else { 0 });
                Ok(InteractResult {
                    action: "triple".into(),
                    liked: Some(data.like),
                    coined: Some(coined),
                    favorited: Some(data.fav),
                    following: None,
                    message: None,
                })
            }
            "follow" | "unfollow" => {
                let fid = target_mid
                    .map(str::trim)
                    .filter(|mid| !mid.is_empty())
                    .ok_or_else(|| BilibiliError::Api {
                        code: -400,
                        message: "target_mid is required for follow/unfollow".into(),
                    })?;
                let is_follow = action == "follow";
                let params = vec![
                    ("fid", fid.to_owned()),
                    ("act", if is_follow { "1" } else { "2" }.into()),
                    ("re_src", "11".into()),
                    ("csrf", csrf),
                ];
                let response: ApiResponse<Value> =
                    self.post_form("/x/relation/modify", &params).await?;
                response.check_ok()?;
                Ok(InteractResult {
                    action: action.to_owned(),
                    liked: None,
                    coined: None,
                    favorited: None,
                    following: Some(is_follow),
                    message: None,
                })
            }
            other => Err(BilibiliError::Api {
                code: -400,
                message: format!("unsupported video interact action: {other}"),
            }),
        }
    }

    pub async fn space_profile(&self, mid: &str) -> Result<SpaceProfile, BilibiliError> {
        let response: ApiResponse<CardResponseData> = self
            .client
            .get(self.api_url("/x/web-interface/card"))
            .query(&[("mid", mid), ("photo", "true")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let mut following = data.following.unwrap_or(false);
        if self.session().is_some()
            && !following
            && let Some(status) = self.fetch_following_status(mid).await
        {
            following = status;
        }
        let top_photo = data
            .space
            .and_then(|space| {
                if !space.l_img.trim().is_empty() {
                    Some(space.l_img)
                } else if !space.s_img.trim().is_empty() {
                    Some(space.s_img)
                } else {
                    None
                }
            })
            .map(normalize_image_url);
        let profile_mid = if data.card.mid.is_empty() {
            mid.to_owned()
        } else {
            data.card.mid
        };
        Ok(SpaceProfile {
            mid: profile_mid,
            name: data.card.name,
            avatar_url: normalize_image_url(data.card.face),
            sign: data.card.sign,
            level: data.card.level_info.map_or(0, |info| info.current_level),
            fans: data.follower.max(data.card.fans),
            following_count: data.card.attention.max(data.card.friend),
            archive_count: data.archive_count,
            like_num: data.like_num,
            top_photo,
            following,
        })
    }

    pub async fn space_videos(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        order: &str,
        keyword: Option<&str>,
    ) -> Result<SpaceVideosPage, BilibiliError> {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 50);
        let order = match order {
            "click" => "click",
            "stow" => "stow",
            _ => "pubdate",
        };
        let signer = self.get_wbi_signer().await?;
        let pn = page.to_string();
        let ps = page_size.to_string();
        let mut params: Vec<(&str, &str)> = vec![
            ("mid", mid),
            ("pn", &pn),
            ("ps", &ps),
            ("order", order),
            ("tid", "0"),
        ];
        let trimmed_keyword = keyword.map(str::trim).filter(|kw| !kw.is_empty());
        if let Some(kw) = trimmed_keyword {
            params.push(("keyword", kw));
        }
        let signed = signer.sign_at(&params, unix_timestamp()?);
        let response: ApiResponse<SpaceArcSearchData> = self
            .client
            .get(self.api_url("/x/space/wbi/arc/search"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let total = data.page.as_ref().map_or(0, |p| p.count);
        let items: Vec<VideoSummary> = data
            .list
            .map(|list| list.vlist)
            .unwrap_or_default()
            .into_iter()
            .filter(|item| !item.bvid.is_empty())
            .map(VideoSummary::from)
            .collect();
        let has_more = u64::from(page) * u64::from(page_size) < total && !items.is_empty();
        Ok(SpaceVideosPage {
            mid: mid.to_owned(),
            items,
            page,
            page_size,
            total,
            has_more,
        })
    }

    pub async fn danmaku_list(&self, cid: u64) -> Result<Vec<DanmakuItem>, BilibiliError> {
        let response = self
            .client
            .get(self.api_url(&format!("/x/v1/dm/list.so?oid={cid}")))
            .send()
            .await?
            .error_for_status()?;
        let bytes = response.bytes().await?;
        let xml = decompress_danmaku(&bytes);
        Ok(parse_danmaku_xml(cid, &xml))
    }

    pub async fn search_hot(&self) -> Result<Vec<HotSearchItem>, BilibiliError> {
        if let Ok(items) = self.fetch_search_hot_wbi().await {
            return Ok(items);
        }
        let response: ApiResponse<SearchSquareData> = self
            .client
            .get(self.api_url("/x/web-interface/search/square"))
            .query(&[("limit", "12")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(map_hot_search(data))
    }

    async fn fetch_search_hot_wbi(&self) -> Result<Vec<HotSearchItem>, BilibiliError> {
        let signer = self.get_wbi_signer().await?;
        let signed = signer.sign_at(&[("limit", "12")], unix_timestamp()?);
        let response: ApiResponse<SearchSquareData> = self
            .client
            .get(self.api_url("/x/web-interface/wbi/search/square"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(map_hot_search(data))
    }

    pub async fn search_suggest(&self, term: &str) -> Result<Vec<String>, BilibiliError> {
        let trimmed = term.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let value: Value = self
            .client
            .get(self.suggest_url("/main/suggest"))
            .query(&[("term", trimmed), ("main_ver", "v1")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let mut results = Vec::new();
        if let Some(tags) = value
            .get("result")
            .and_then(|result| result.get("tag"))
            .and_then(Value::as_array)
        {
            for tag in tags {
                let candidate = tag
                    .get("value")
                    .and_then(Value::as_str)
                    .or_else(|| tag.get("term").and_then(Value::as_str))
                    .or_else(|| tag.get("name").and_then(Value::as_str));
                if let Some(text) = candidate {
                    let clean = strip_html(text).trim().to_owned();
                    if !clean.is_empty() && !results.contains(&clean) {
                        results.push(clean);
                    }
                }
            }
        }
        Ok(results)
    }

    pub async fn cloud_favorite_folders(
        &self,
        up_mid: &str,
        rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, BilibiliError> {
        let up_mid = up_mid.trim();
        if up_mid.is_empty() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<CloudFavFoldersData> = if let Some(aid) =
            rid.filter(|&value| value > 0)
        {
            self.client
                .get(self.api_url("/x/v3/fav/folder/created/list-all"))
                .query(&[
                    ("up_mid", up_mid.to_owned()),
                    ("type", "2".to_owned()),
                    ("rid", aid.to_string()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        } else {
            self.client
                .get(self.api_url("/x/v3/fav/folder/created/list"))
                .query(&[
                    ("pn", "1".to_owned()),
                    ("ps", "50".to_owned()),
                    ("up_mid", up_mid.to_owned()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        };
        let mut folders: Vec<CloudFavoriteFolder> = response
            .optional_data()?
            .map(|data| {
                data.list
                    .into_iter()
                    .filter(|folder| folder.id > 0)
                    .map(|raw| map_created_cloud_folder(raw, up_mid))
                    .collect()
            })
            .unwrap_or_default();

        // When listing for the Library tab (rid == None), also best-effort load collected
        // third-party folders. Strictly keep ONLY `type == 11` (real folders) and exclude
        // `type == 21` (subscribed UGC seasons, which return empty `medias: []` on resource/list).
        if rid.filter(|&value| value > 0).is_none() {
            let collected_res = self
                .client
                .get(self.api_url("/x/v3/fav/folder/collected/list"))
                .query(&[
                    ("pn", "1".to_owned()),
                    ("ps", "50".to_owned()),
                    ("up_mid", up_mid.to_owned()),
                    ("platform", "web".to_owned()),
                ])
                .send()
                .await;
            if let Ok(resp) = collected_res
                && resp.status().is_success()
                && let Ok(parsed) = resp.json::<ApiResponse<CloudFavCollectedData>>().await
                && parsed.code == 0
                && let Some(collected_data) = parsed.data
            {
                let mut seen_ids: HashSet<u64> = folders.iter().map(|f| f.id).collect();
                for raw in collected_data.list {
                    if raw.folder_type != 11
                        || raw.id == 0
                        || raw.state == 1
                        || raw.title.trim().is_empty()
                        || raw.title.trim() == "已失效收藏夹"
                        || !seen_ids.insert(raw.id)
                    {
                        continue;
                    }
                    let mid = if raw.mid.trim().is_empty() {
                        up_mid.to_owned()
                    } else {
                        raw.mid
                    };
                    let cover_url = raw
                        .cover
                        .map(normalize_image_url)
                        .filter(|url| !url.is_empty());
                    let intro = raw
                        .intro
                        .map(|value| value.trim().to_owned())
                        .filter(|value| !value.is_empty());
                    let owner_name = raw
                        .upper
                        .map(|u| u.name.trim().to_owned())
                        .filter(|name| !name.is_empty());
                    folders.push(CloudFavoriteFolder {
                        id: raw.id,
                        fid: raw.fid,
                        mid,
                        title: raw.title,
                        intro,
                        cover_url,
                        media_count: raw.media_count,
                        attr: raw.attr,
                        is_private: (raw.attr & 1) == 1,
                        is_default: false,
                        fav_state: false,
                        ownership: "collected".into(),
                        owner_name,
                    });
                }
            }
        }
        Ok(folders)
    }

    pub async fn cloud_favorite_create(
        &self,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let title_trimmed = title.trim();
        let title_len = title_trimmed.chars().count();
        if !(1..=20).contains(&title_len) {
            return Err(BilibiliError::Api {
                code: -400,
                message: "收藏夹名称需为 1–20 个字符".into(),
            });
        }
        let intro_trimmed = intro.unwrap_or("").trim();
        if intro_trimmed.chars().count() > 200 {
            return Err(BilibiliError::Api {
                code: -400,
                message: "收藏夹简介不能超过 200 个字符".into(),
            });
        }
        let privacy = if is_private { "1" } else { "0" };
        let params = vec![
            ("title", title_trimmed.to_owned()),
            ("intro", intro_trimmed.to_owned()),
            ("privacy", privacy.to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<CloudFavFolderRaw> =
            self.post_form("/x/v3/fav/folder/add", &params).await?;
        let raw = response.data()?;
        let mut folder = map_created_cloud_folder(raw, "");
        if folder.title.trim().is_empty() {
            folder.title = title_trimmed.to_owned();
        }
        if folder.intro.is_none() && !intro_trimmed.is_empty() {
            folder.intro = Some(intro_trimmed.to_owned());
        }
        folder.is_private = is_private || (folder.attr & 1) == 1;
        folder.is_default = false;
        folder.ownership = "created".into();
        Ok(folder)
    }

    pub async fn cloud_favorite_edit(
        &self,
        folder_id: u64,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        if folder_id == 0 {
            return Err(BilibiliError::Api {
                code: -400,
                message: "无效的收藏夹 ID".into(),
            });
        }
        let title_trimmed = title.trim();
        let title_len = title_trimmed.chars().count();
        if !(1..=20).contains(&title_len) {
            return Err(BilibiliError::Api {
                code: -400,
                message: "收藏夹名称需为 1–20 个字符".into(),
            });
        }
        let intro_trimmed = intro.unwrap_or("").trim();
        if intro_trimmed.chars().count() > 200 {
            return Err(BilibiliError::Api {
                code: -400,
                message: "收藏夹简介不能超过 200 个字符".into(),
            });
        }
        let privacy = if is_private { "1" } else { "0" };
        let params = vec![
            ("media_id", folder_id.to_string()),
            ("title", title_trimmed.to_owned()),
            ("intro", intro_trimmed.to_owned()),
            ("privacy", privacy.to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<CloudFavFolderRaw> =
            self.post_form("/x/v3/fav/folder/edit", &params).await?;
        let raw_opt = response.optional_data()?;
        let mut folder = match raw_opt {
            Some(raw) => map_created_cloud_folder(raw, ""),
            None => CloudFavoriteFolder {
                id: folder_id,
                fid: 0,
                mid: String::new(),
                title: title_trimmed.to_owned(),
                intro: (!intro_trimmed.is_empty()).then(|| intro_trimmed.to_owned()),
                cover_url: None,
                media_count: 0,
                attr: if is_private { 1 } else { 0 },
                is_private,
                is_default: false,
                fav_state: false,
                ownership: "created".into(),
                owner_name: None,
            },
        };
        if folder.id == 0 {
            folder.id = folder_id;
        }
        folder.title = title_trimmed.to_owned();
        folder.intro = (!intro_trimmed.is_empty()).then(|| intro_trimmed.to_owned());
        folder.is_private = is_private;
        folder.ownership = "created".into();
        Ok(folder)
    }

    pub async fn cloud_favorite_delete(&self, folder_id: u64) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        if folder_id == 0 {
            return Err(BilibiliError::Api {
                code: -400,
                message: "无效的收藏夹 ID".into(),
            });
        }
        let params = vec![
            ("media_ids", folder_id.to_string()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> =
            self.post_form("/x/v3/fav/folder/del", &params).await?;
        let _ = response.optional_data()?;
        Ok(())
    }

    pub async fn cloud_favorite_resources(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, BilibiliError> {
        self.cloud_favorite_resources_with_order(folder_id, page, page_size, keyword, None)
            .await
    }

    pub async fn cloud_favorite_resources_with_order(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
        order: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, BilibiliError> {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 20);
        let normalized_order = normalize_cloud_favorite_order(order);
        let mut query = vec![
            ("media_id", folder_id.to_string()),
            ("pn", page.to_string()),
            ("ps", page_size.to_string()),
            ("order", normalized_order.to_owned()),
            ("type", "0".to_owned()),
            ("platform", "web".to_owned()),
        ];
        if let Some(kw) = keyword.map(str::trim).filter(|kw| !kw.is_empty()) {
            query.push(("keyword", kw.to_owned()));
        }
        let response: ApiResponse<CloudFavResourcesData> = self
            .client
            .get(self.api_url("/x/v3/fav/resource/list"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let (resolved_folder_id, title, intro, cover_url, media_count, is_subscribed) =
            match data.info {
                Some(info) => (
                    if info.id > 0 { info.id } else { folder_id },
                    info.title,
                    non_empty_trimmed(&info.intro),
                    non_empty_image(info.cover),
                    info.media_count,
                    info.fav_state == 1,
                ),
                None => (folder_id, String::new(), None, None, 0, false),
            };
        let items: Vec<CloudFavoriteVideo> = data
            .medias
            .into_iter()
            .map(CloudFavoriteVideo::from)
            .collect();
        Ok(CloudFavoriteResourcesPage {
            folder_id: resolved_folder_id,
            title,
            intro,
            cover_url,
            media_count,
            is_subscribed,
            items,
            page,
            page_size,
            has_more: data.has_more,
        })
    }

    pub async fn space_favorite_folders(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceFavoriteFoldersPage, BilibiliError> {
        let mid = mid.trim();
        if mid.is_empty() || !mid.bytes().all(|b| b.is_ascii_digit()) {
            return Err(BilibiliError::InvalidInput("UP 主 UID 格式无效".into()));
        }
        let pn = page.max(1);
        let ps = page_size.clamp(1, 20);
        let response: ApiResponse<RawSpaceFavListData> = self
            .client
            .get(self.api_url("/x/v3/fav/folder/created/list"))
            .header(REFERER, format!("https://space.bilibili.com/{mid}/favlist"))
            .query(&[
                ("up_mid", mid.to_owned()),
                ("pn", pn.to_string()),
                ("ps", ps.to_string()),
                ("platform", "web".to_owned()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        if matches!(response.code, 22115 | 11202 | 11203) {
            return Ok(SpaceFavoriteFoldersPage {
                items: Vec::new(),
                page: pn,
                total: 0,
                has_more: false,
                privacy_hidden: true,
            });
        }
        if response.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }

        let data = response.data.unwrap_or_default();
        let items: Vec<CloudFavoriteFolder> = data
            .list
            .into_iter()
            .filter(|raw| raw.id > 0 && (raw.attr & 1) == 0)
            .map(|raw| map_created_cloud_folder(raw, mid))
            .collect();
        let has_more = data.has_more && !items.is_empty();
        Ok(SpaceFavoriteFoldersPage {
            items,
            page: pn,
            total: data.count,
            has_more,
            privacy_hidden: false,
        })
    }

    pub async fn cloud_favorite_subscribe(&self, folder_id: u64) -> Result<(), BilibiliError> {
        if folder_id == 0 {
            return Err(BilibiliError::InvalidInput("收藏夹 ID 无效".into()));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("media_id", folder_id.to_string()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/v3/fav/folder/fav",
                &params,
                Some("https://space.bilibili.com/"),
            )
            .await?;
        match response.code {
            0 | 11201 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    pub async fn cloud_favorite_unsubscribe(&self, folder_id: u64) -> Result<(), BilibiliError> {
        if folder_id == 0 {
            return Err(BilibiliError::InvalidInput("收藏夹 ID 无效".into()));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("media_id", folder_id.to_string()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/v3/fav/folder/unfav",
                &params,
                Some("https://space.bilibili.com/"),
            )
            .await?;
        match response.code {
            0 | 11202 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    async fn resolve_self_mid(&self) -> Result<String, BilibiliError> {
        if let Some(mid) = self
            .cookie_value("DedeUserID")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && v != "0" && v.bytes().all(|b| b.is_ascii_digit()))
        {
            return Ok(mid);
        }
        let user = self
            .current_user()
            .await?
            .ok_or(BilibiliError::NotAuthenticated)?;
        let mid = user.id.trim();
        if !mid.is_empty() && mid != "0" && mid.bytes().all(|b| b.is_ascii_digit()) {
            Ok(mid.to_owned())
        } else {
            Err(BilibiliError::NotAuthenticated)
        }
    }

    pub async fn cloud_favorite_clean_invalid(&self, folder_id: u64) -> Result<(), BilibiliError> {
        if folder_id == 0 {
            return Err(BilibiliError::InvalidInput("收藏夹 ID 无效".into()));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("media_id", folder_id.to_string()),
            ("platform", "web".to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/v3/fav/resource/clean",
                &params,
                Some("https://space.bilibili.com/"),
            )
            .await?;
        match response.code {
            0 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    async fn cloud_favorite_transfer_resources(
        &self,
        path: &str,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), BilibiliError> {
        if src_folder_id == 0 || target_folder_id == 0 {
            return Err(BilibiliError::InvalidInput("收藏夹 ID 无效".into()));
        }
        if src_folder_id == target_folder_id {
            return Err(BilibiliError::InvalidInput(
                "源收藏夹与目标收藏夹不能相同".into(),
            ));
        }
        let mut seen = HashSet::new();
        let mut clean_aids = Vec::new();
        for &aid in aids {
            if aid > 0 && seen.insert(aid) {
                clean_aids.push(aid);
            }
        }
        if clean_aids.is_empty() || clean_aids.len() > 50 {
            return Err(BilibiliError::InvalidInput(
                "请选择 1 至 50 个有效视频".into(),
            ));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let mid = self.resolve_self_mid().await?;
        let resources = clean_aids
            .iter()
            .map(|aid| format!("{aid}:2"))
            .collect::<Vec<_>>()
            .join(",");
        let params = vec![
            ("resources", resources),
            ("src_media_id", src_folder_id.to_string()),
            ("tar_media_id", target_folder_id.to_string()),
            ("mid", mid),
            ("platform", "web".to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(path, &params, Some("https://space.bilibili.com/"))
            .await?;
        match response.code {
            0 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    pub async fn cloud_favorite_move_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), BilibiliError> {
        self.cloud_favorite_transfer_resources(
            "/x/v3/fav/resource/move",
            src_folder_id,
            target_folder_id,
            aids,
        )
        .await
    }

    pub async fn cloud_favorite_copy_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), BilibiliError> {
        self.cloud_favorite_transfer_resources(
            "/x/v3/fav/resource/copy",
            src_folder_id,
            target_folder_id,
            aids,
        )
        .await
    }

    pub async fn cloud_favorite_deal(
        &self,
        aid: u64,
        add_folder_ids: &[u64],
        del_folder_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let add_ids: Vec<u64> = add_folder_ids
            .iter()
            .copied()
            .filter(|&id| id > 0)
            .collect();
        let del_ids: Vec<u64> = del_folder_ids
            .iter()
            .copied()
            .filter(|&id| id > 0)
            .collect();
        if add_ids.is_empty() && del_ids.is_empty() {
            return Ok(CloudFavoriteDealResult {
                aid,
                added_folder_ids: Vec::new(),
                removed_folder_ids: Vec::new(),
                favorited: false,
                prompt: false,
            });
        }
        let add_csv = add_ids
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let del_csv = del_ids
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let params = vec![
            ("rid", aid.to_string()),
            ("type", "2".to_owned()),
            ("add_media_ids", add_csv),
            ("del_media_ids", del_csv),
            ("platform", "web".to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<CloudFavDealData> =
            self.post_form("/x/v3/fav/resource/deal", &params).await?;
        let data = response.optional_data()?;
        let prompt = data.map(|d| d.prompt).unwrap_or(false);
        let favorited = !add_ids.is_empty();
        Ok(CloudFavoriteDealResult {
            aid,
            added_folder_ids: add_ids,
            removed_folder_ids: del_ids,
            favorited,
            prompt,
        })
    }

    pub async fn send_danmaku(
        &self,
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, BilibiliError> {
        let trimmed = request.text.trim();
        let char_len = trimmed.chars().count();
        if char_len == 0 || char_len > 100 {
            return Err(BilibiliError::Api {
                code: 36701,
                message: "弹幕长度必须在 1 到 100 字之间".into(),
            });
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let mode = match request.mode {
            4 => 4,
            5 => 5,
            _ => 1,
        };
        let font_size = if request.font_size == 0 {
            25
        } else {
            request.font_size
        };
        let color_int = request.color & 0x00FF_FFFF;
        let now_dur = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let now_secs = now_dur.as_secs();
        let rnd = now_dur.as_micros().to_string();
        let mut params = vec![
            ("type", "1".to_owned()),
            ("oid", request.cid.to_string()),
            ("msg", trimmed.to_owned()),
            ("progress", request.time_ms.to_string()),
            ("color", color_int.to_string()),
            ("fontsize", font_size.to_string()),
            ("pool", "0".to_owned()),
            ("mode", mode.to_string()),
            ("rnd", rnd),
            ("csrf", csrf),
        ];
        if let Some(bvid) = request
            .bvid
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            params.push(("bvid", bvid.to_owned()));
        }
        let response: ApiResponse<DanmakuPostData> =
            self.post_form("/x/v2/dm/post", &params).await?;
        let data = response.optional_data()?;
        let dmid = data
            .and_then(|d| {
                let s = d.dmid_str.trim();
                if !s.is_empty() {
                    Some(s.to_owned())
                } else if d.dmid > 0 {
                    Some(d.dmid.to_string())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| format!("{}-{now_secs}", request.cid));
        let item = DanmakuItem {
            id: dmid.clone(),
            time_ms: request.time_ms,
            mode,
            font_size,
            color: format!("#{:06x}", color_int),
            timestamp: now_secs,
            text: trimmed.to_owned(),
        };
        Ok(DanmakuSendResult {
            cid: request.cid,
            dmid,
            item,
        })
    }

    async fn fetch_player_v2_cached(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<PlayerV2CacheEntry, BilibiliError> {
        let bvid_trimmed = bvid.map(str::trim).filter(|value| !value.is_empty());
        let is_authenticated = self.session().is_some();
        let cache_key = (cid, is_authenticated);
        if let Ok(cache) = self.player_v2_cache.lock()
            && let Some((cached_at, cached_entry)) = cache.entries.get(&cache_key)
            && cached_at.elapsed() < PLAYER_V2_CACHE_TTL
        {
            let mut entry = cached_entry.clone();
            if entry.subtitles.bvid.is_empty()
                && let Some(bvid) = bvid_trimmed
            {
                entry.subtitles.bvid = bvid.to_owned();
            }
            return Ok(entry);
        }

        let signer = self.get_wbi_signer().await?;
        let cid_value = cid.to_string();
        let aid_value = aid.filter(|&value| value > 0).map(|value| value.to_string());
        let mut params: Vec<(&str, &str)> = vec![("cid", &cid_value)];
        if let Some(bvid) = bvid_trimmed {
            params.push(("bvid", bvid));
        } else if let Some(ref aid_str) = aid_value {
            params.push(("aid", aid_str));
        }
        let signed = signer.sign_at(&params, unix_timestamp()?);
        let response: ApiResponse<PlayerV2Data> = self
            .client
            .get(self.api_url("/x/player/wbi/v2"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let tracks: Vec<SubtitleTrack> = data
            .subtitle
            .map(|sub| sub.subtitles)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|raw| {
                let subtitle_url = normalize_image_url(raw.subtitle_url);
                if subtitle_url.is_empty() {
                    return None;
                }
                let id = if !raw.id_str.trim().is_empty() {
                    raw.id_str.trim().to_owned()
                } else if raw.id > 0 {
                    raw.id.to_string()
                } else {
                    raw.lan.clone()
                };
                let is_ai = raw.ai_type == 1 || raw.lan.starts_with("ai-");
                Some(SubtitleTrack {
                    id,
                    lan: raw.lan,
                    lan_doc: raw.lan_doc,
                    is_ai,
                    subtitle_url,
                    ai_type: raw.ai_type,
                    ai_status: raw.ai_status,
                })
            })
            .collect();
        let mut chapters: Vec<VideoChapter> = data
            .view_points
            .into_iter()
            .filter_map(|vp| {
                if vp.kind != 2 {
                    return None;
                }
                let title = vp.content.trim();
                if title.is_empty() {
                    return None;
                }
                if !vp.from.is_finite() || !vp.to.is_finite() || vp.from < 0.0 || vp.to <= vp.from {
                    return None;
                }
                let from_ms = (vp.from * 1_000.0).round() as u64;
                let to_ms = (vp.to * 1_000.0).round() as u64;
                if to_ms <= from_ms {
                    return None;
                }
                let raw_img = if !vp.img_url.trim().is_empty() {
                    vp.img_url
                } else {
                    vp.img_url_snake
                };
                let normalized_img = normalize_image_url(raw_img);
                let img_url = (!normalized_img.is_empty()).then_some(normalized_img);
                Some(VideoChapter {
                    title: title.to_owned(),
                    from_ms,
                    to_ms,
                    img_url,
                })
            })
            .collect();
        chapters.sort_by_key(|chapter| (chapter.from_ms, chapter.to_ms));

        let cloud_progress = if data.last_play_time < 0 {
            Some(VideoCloudProgress {
                position_ms: 0,
                cid: (data.last_play_cid > 0).then_some(data.last_play_cid),
                finished: true,
            })
        } else if data.last_play_time > 0 {
            Some(VideoCloudProgress {
                position_ms: data.last_play_time as u64,
                cid: (data.last_play_cid > 0).then_some(data.last_play_cid),
                finished: false,
            })
        } else {
            None
        };
        let entry = PlayerV2CacheEntry {
            subtitles: SubtitleTracksPage {
                bvid: bvid_trimmed.unwrap_or("").to_owned(),
                cid,
                need_login: data.need_login_subtitle,
                tracks,
                chapters,
            },
            cloud_progress,
        };
        if let Ok(mut cache) = self.player_v2_cache.lock() {
            if !cache.entries.contains_key(&cache_key) {
                while cache.entries.len() >= PLAYER_V2_CACHE_MAX_ENTRIES {
                    let Some(oldest) = cache.order.pop_front() else {
                        break;
                    };
                    cache.entries.remove(&oldest);
                }
                cache.order.push_back(cache_key);
            }
            cache
                .entries
                .insert(cache_key, (Instant::now(), entry.clone()));
        }
        Ok(entry)
    }

    pub async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, BilibiliError> {
        Ok(self.fetch_player_v2_cached(bvid, aid, cid).await?.subtitles)
    }

    pub async fn video_chapters(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoChaptersPage, BilibiliError> {
        let meta = self.fetch_player_v2_cached(bvid, aid, cid).await?.subtitles;
        Ok(VideoChaptersPage {
            cid: meta.cid,
            chapters: meta.chapters,
        })
    }

    pub async fn video_cloud_progress(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<Option<VideoCloudProgress>, BilibiliError> {
        if self.session().is_none() || cid == 0 {
            return Ok(None);
        }
        let entry = self.fetch_player_v2_cached(bvid, aid, cid).await?;
        Ok(entry.cloud_progress)
    }

    pub async fn video_videoshot(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoShotData, BilibiliError> {
        if cid == 0 {
            return Ok(VideoShotData::default());
        }
        if let Ok(cache) = self.videoshot_cache.lock()
            && let Some((cached_at, cached)) = cache.entries.get(&cid)
            && cached_at.elapsed() < VIDEOSHOT_CACHE_TTL
        {
            return Ok(cached.clone());
        }

        let bvid_trimmed = bvid.map(str::trim).filter(|value| !value.is_empty());
        let mut params: Vec<(&str, String)> = vec![
            ("cid", cid.to_string()),
            ("index", "1".into()),
        ];
        if let Some(raw_bvid) = bvid_trimmed {
            if let Some(av_digits) = parse_av_id(raw_bvid) {
                params.push(("aid", av_digits.to_owned()));
            } else {
                params.push(("bvid", raw_bvid.to_owned()));
            }
        } else if let Some(aid) = aid.filter(|&value| value > 0) {
            params.push(("aid", aid.to_string()));
        } else {
            return Ok(VideoShotData::default());
        }

        let response: ApiResponse<Value> = self
            .client
            .get(self.api_url("/x/player/videoshot"))
            .query(&params)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let result = if response.code == 0 {
            response
                .data
                .and_then(|val| serde_json::from_value::<RawVideoshotData>(val).ok())
                .map(|raw| {
                    let images: Vec<String> = raw
                        .image
                        .into_iter()
                        .map(normalize_image_url)
                        .filter(|url| !url.is_empty())
                        .collect();
                    if images.is_empty() {
                        return VideoShotData::default();
                    }
                    let mut index = raw.index;
                    if index.len() >= 2 && index[0] == 0 && index[1] == 0 {
                        index.remove(0);
                    }
                    VideoShotData {
                        available: true,
                        img_x_len: if raw.img_x_len > 0 { raw.img_x_len } else { 10 },
                        img_y_len: if raw.img_y_len > 0 { raw.img_y_len } else { 10 },
                        img_x_size: if raw.img_x_size > 0 { raw.img_x_size } else { 160 },
                        img_y_size: if raw.img_y_size > 0 { raw.img_y_size } else { 90 },
                        images,
                        index,
                    }
                })
                .unwrap_or_default()
        } else {
            VideoShotData::default()
        };

        if let Ok(mut cache) = self.videoshot_cache.lock() {
            if !cache.entries.contains_key(&cid) {
                while cache.entries.len() >= VIDEOSHOT_CACHE_MAX_ENTRIES {
                    let Some(oldest) = cache.order.pop_front() else {
                        break;
                    };
                    cache.entries.remove(&oldest);
                }
                cache.order.push_back(cid);
            }
            cache.entries.insert(cid, (Instant::now(), result.clone()));
        }
        Ok(result)
    }

    pub async fn video_tags(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
    ) -> Result<Vec<VideoTag>, BilibiliError> {
        let bvid_trimmed = bvid.map(str::trim).filter(|value| !value.is_empty());
        let (param_key, param_val, cache_key) = if let Some(raw_bvid) = bvid_trimmed {
            if let Some(av_digits) = parse_av_id(raw_bvid) {
                ("aid", av_digits.to_owned(), format!("aid:{av_digits}"))
            } else {
                ("bvid", raw_bvid.to_owned(), format!("bvid:{raw_bvid}"))
            }
        } else if let Some(aid) = aid.filter(|&value| value > 0) {
            let aid_str = aid.to_string();
            ("aid", aid_str.clone(), format!("aid:{aid_str}"))
        } else {
            return Ok(Vec::new());
        };

        if let Ok(cache) = self.video_tags_cache.lock()
            && let Some((cached_at, cached)) = cache.entries.get(&cache_key)
            && cached_at.elapsed() < VIDEO_TAGS_CACHE_TTL
        {
            return Ok(cached.clone());
        }

        let response: ApiResponse<Value> = self
            .client
            .get(self.api_url("/x/tag/archive/tags"))
            .query(&[(param_key, param_val)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let tags = if response.code == 0 {
            let raw_tags: Vec<RawVideoTag> = response
                .data
                .and_then(|val| serde_json::from_value::<Vec<RawVideoTag>>(val).ok())
                .unwrap_or_default();
            let mut seen = HashSet::new();
            let mut deduped = Vec::with_capacity(raw_tags.len().min(MAX_VIDEO_TAGS));
            for raw in raw_tags {
                let name = raw.tag_name.trim();
                if name.is_empty() {
                    continue;
                }
                if seen.insert(name.to_lowercase()) {
                    deduped.push(VideoTag {
                        tag_id: raw.tag_id,
                        tag_name: name.to_owned(),
                    });
                    if deduped.len() >= MAX_VIDEO_TAGS {
                        break;
                    }
                }
            }
            deduped
        } else {
            Vec::new()
        };

        if let Ok(mut cache) = self.video_tags_cache.lock() {
            if !cache.entries.contains_key(&cache_key) {
                while cache.entries.len() >= VIDEO_TAGS_CACHE_MAX_ENTRIES {
                    let Some(oldest) = cache.order.pop_front() else {
                        break;
                    };
                    cache.entries.remove(&oldest);
                }
                cache.order.push_back(cache_key.clone());
            }
            cache.entries.insert(cache_key, (Instant::now(), tags.clone()));
        }
        Ok(tags)
    }

    pub async fn fetch_subtitle_cues(&self, raw_url: &str) -> Result<Vec<SubtitleCue>, BilibiliError> {
        let candidate = normalize_subtitle_fetch_url(raw_url);
        let parsed =
            reqwest::Url::parse(&candidate).map_err(|_| BilibiliError::InvalidSubtitleUrl)?;
        if !is_allowed_subtitle_url(&parsed, self.allowed_subtitle_test_origin.as_ref()) {
            return Err(BilibiliError::InvalidSubtitleUrl);
        }
        let response = self.subtitle_client.get(parsed).send().await?;
        if response.status().is_redirection() {
            return Err(BilibiliError::InvalidSubtitleUrl);
        }
        let response = response.error_for_status()?;
        if !is_allowed_subtitle_url(response.url(), self.allowed_subtitle_test_origin.as_ref()) {
            return Err(BilibiliError::InvalidSubtitleUrl);
        }
        let body: RawSubtitleBody = response.json().await?;
        Ok(parse_subtitle_cues(body.body))
    }

    pub async fn delete_comment(&self, aid: u64, rpid: u64) -> Result<(), BilibiliError> {
        self.delete_comment_typed(aid, 1, rpid).await
    }

    pub async fn delete_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
    ) -> Result<(), BilibiliError> {
        let reply_type = validate_reply_type(reply_type)?;
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("type", reply_type.to_string()),
            ("oid", oid.to_string()),
            ("rpid", rpid.to_string()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self.post_form("/x/v2/reply/del", &params).await?;
        response.check_ok()
    }

    pub async fn following_feed(
        &self,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let mut query = vec![
            ("type", "video".to_owned()),
            ("timezone_offset", "-480".to_owned()),
        ];
        if let Some(off) = offset.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("offset", off.to_owned()));
        }
        if let Some(mid) = host_mid.map(str::trim).filter(|value| !value.is_empty()) {
            query.push(("host_mid", mid.to_owned()));
        }
        let response: ApiResponse<DynamicFeedData> = self
            .client
            .get(self.api_url("/x/polymer/web-dynamic/v1/feed/all"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<FollowingVideoItem> = data
            .items
            .into_iter()
            .filter_map(map_dynamic_video_item)
            .collect();
        Ok(FollowingFeedPage {
            items,
            offset: data.offset,
            has_more: data.has_more,
        })
    }

    pub async fn following_portal(&self) -> Result<Vec<FollowingUp>, BilibiliError> {
        Ok(self.following_portal_full().await?.ups)
    }

    pub async fn following_portal_full(&self) -> Result<FollowingPortalResult, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<DynamicPortalData> = self
            .client
            .get(self.api_url("/x/polymer/web-dynamic/v1/portal"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let ups = data
            .up_list
            .into_iter()
            .filter(|up| !up.mid.trim().is_empty())
            .map(|up| FollowingUp {
                mid: up.mid,
                name: up.uname,
                avatar_url: normalize_image_url(up.face),
                has_update: up.has_update,
            })
            .collect();
        let live_users = data
            .live_users
            .map(|group| group.items)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|raw| {
                let mid = raw.mid.trim().to_owned();
                if mid.is_empty() || mid == "0" {
                    return None;
                }
                let room_id = if raw.room_id > 0 {
                    raw.room_id
                } else {
                    extract_live_room_id_from_url(&raw.jump_url).unwrap_or(0)
                };
                if room_id == 0 {
                    return None;
                }
                Some(FollowingLiveUser {
                    mid,
                    name: raw.uname.trim().to_owned(),
                    avatar_url: normalize_image_url(raw.face),
                    room_id,
                    title: strip_html(raw.title.trim()),
                })
            })
            .collect();
        Ok(FollowingPortalResult { ups, live_users })
    }

    async fn fetch_space_video_collection(
        &self,
        mid: &str,
        path: &str,
    ) -> Result<SpaceVideoCollectionPage, BilibiliError> {
        let mid = mid.trim();
        if mid.is_empty() || mid == "0" || !mid.bytes().all(|b| b.is_ascii_digit()) {
            return Err(BilibiliError::InvalidInput("UP 主 UID 格式无效".into()));
        }
        let response: ApiResponse<Value> = self
            .client
            .get(self.api_url(path))
            .header(REFERER, format!("https://space.bilibili.com/{mid}/"))
            .query(&[("vmid", mid)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 || response.code == -401 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if matches!(response.code, 53013 | 53014 | 53015 | 53001 | 53002) {
            return Ok(SpaceVideoCollectionPage {
                mid: mid.to_owned(),
                items: Vec::new(),
                privacy_hidden: true,
            });
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let raw_list: Vec<Value> = match response.data {
            Some(Value::Array(arr)) => arr,
            Some(Value::Object(mut obj)) => match obj.remove("list") {
                Some(Value::Array(arr)) => arr,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let items: Vec<VideoSummary> = raw_list
            .into_iter()
            .filter_map(|entry| serde_json::from_value::<RawSpaceCollectionVideo>(entry).ok())
            .filter_map(|raw| {
                let bvid = {
                    let trimmed = raw.bvid.trim();
                    if !trimmed.is_empty() {
                        trimmed.to_owned()
                    } else if raw.aid > 0 {
                        format!("av{}", raw.aid)
                    } else {
                        return None;
                    }
                };
                let owner = raw.owner.unwrap_or_default();
                let stat = raw.stat.unwrap_or_default();
                let author_id = {
                    let trimmed = owner.mid.trim();
                    (!trimmed.is_empty() && trimmed != "0").then(|| trimmed.to_owned())
                };
                let author_avatar = non_empty_trimmed(&owner.face).map(normalize_image_url);
                Some(VideoSummary {
                    bvid,
                    title: strip_html(raw.title.trim()),
                    creator: owner.name.trim().to_owned(),
                    duration_ms: raw.duration.saturating_mul(1_000),
                    play_count: stat.view,
                    cover_url: normalize_image_url(raw.pic),
                    aid: (raw.aid > 0).then_some(raw.aid),
                    author_id,
                    author_avatar,
                    danmaku_count: Some(stat.danmaku),
                    pubdate: (raw.pubdate > 0).then_some(raw.pubdate),
                    rcmd_reason: None,
                    editorial_note: None,
                })
            })
            .collect();
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items,
            privacy_hidden: false,
        })
    }

    pub async fn space_coined_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, BilibiliError> {
        self.fetch_space_video_collection(mid, "/x/space/coin/video")
            .await
    }

    pub async fn space_liked_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, BilibiliError> {
        self.fetch_space_video_collection(mid, "/x/space/like/video")
            .await
    }

    pub async fn watch_later_list(&self) -> Result<WatchLaterPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<ToViewData> = self
            .client
            .get(self.api_url("/x/v2/history/toview"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<WatchLaterItem> = data.list.into_iter().map(map_toview_item).collect();
        let total = if data.count > 0 {
            data.count
        } else {
            items.len() as u64
        };
        Ok(WatchLaterPage { total, items })
    }

    pub async fn watch_later_add(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
    ) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let mut params = Vec::with_capacity(2);
        if let Some(bvid) = bvid.map(str::trim).filter(|value| !value.is_empty()) {
            params.push(("bvid", bvid.to_owned()));
        } else if let Some(aid) = aid.filter(|&value| value > 0) {
            params.push(("aid", aid.to_string()));
        } else {
            return Err(BilibiliError::Api {
                code: -400,
                message: "bvid or aid is required for watch later".into(),
            });
        }
        params.push(("csrf", csrf));
        let response: ApiResponse<Value> = self
            .post_form("/x/v2/history/toview/add", &params)
            .await?;
        response.check_ok()
    }

    pub async fn watch_later_remove(&self, aid: u64) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("aid", aid.to_string()), ("csrf", csrf)];
        let response: ApiResponse<Value> = self
            .post_form("/x/v2/history/toview/del", &params)
            .await?;
        response.check_ok()
    }

    pub async fn watch_later_clear_viewed(&self) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("viewed", "true".to_owned()), ("csrf", csrf)];
        let response: ApiResponse<Value> = self
            .post_form("/x/v2/history/toview/del", &params)
            .await?;
        response.check_ok()
    }

    pub async fn watch_later_clear_all(&self) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("csrf", csrf)];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/v2/history/toview/clear",
                &params,
                Some("https://www.bilibili.com/list/watchlater"),
            )
            .await?;
        match response.code {
            0 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    pub async fn cloud_history_list(
        &self,
        max: Option<u64>,
        view_at: Option<u64>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, BilibiliError> {
        self.cloud_history_list_filtered("archive", max, view_at, None, page_size)
            .await
    }

    pub async fn cloud_history_list_filtered(
        &self,
        history_type: &str,
        max: Option<u64>,
        view_at: Option<u64>,
        cursor_business: Option<&str>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let target_type = match history_type.trim() {
            "archive" => "archive",
            "pgc" => "pgc",
            "live" => "live",
            _ => "all",
        };
        let ps = page_size.clamp(1, 30);
        let mut cur_max = max.filter(|&v| v > 0);
        let mut cur_view_at = view_at.filter(|&v| v > 0);
        let mut cur_biz = cursor_business
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut items: Vec<CloudHistoryItem> = Vec::new();
        let mut next_max: u64 = 0;
        let mut next_view_at: u64 = 0;
        let mut next_biz = String::new();
        let mut has_more = false;

        // Auto-backfill up to 2 extra pages (total <= 3 fetches) when filtering out
        // unsupported/non-target items leaves a page empty while server still has_more.
        for _attempt in 0..3 {
            let api_type = match target_type {
                "all" => "all",
                "live" => "live",
                _ => "archive",
            };
            let mut query = vec![("type", api_type.to_owned()), ("ps", ps.to_string())];
            match target_type {
                "all" => {
                    if let Some(ref biz) = cur_biz {
                        query.push(("business", biz.clone()));
                    }
                }
                "archive" => {
                    query.push((
                        "business",
                        cur_biz.clone().unwrap_or_else(|| "archive".to_owned()),
                    ));
                }
                "pgc" => {
                    query.push((
                        "business",
                        cur_biz.clone().unwrap_or_else(|| "pgc".to_owned()),
                    ));
                }
                "live" => {
                    query.push((
                        "business",
                        cur_biz.clone().unwrap_or_else(|| "live".to_owned()),
                    ));
                }
                _ => {}
            }
            if let Some(m) = cur_max {
                query.push(("max", m.to_string()));
            }
            if let Some(v) = cur_view_at {
                query.push(("view_at", v.to_string()));
            }
            let response: ApiResponse<CloudHistoryData> = self
                .client
                .get(self.api_url("/x/web-interface/history/cursor"))
                .query(&query)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let data = response.optional_data()?.unwrap_or_default();
            let raw_len = data.list.len();
            match data.cursor {
                Some(cursor) => {
                    next_max = cursor.max;
                    next_view_at = cursor.view_at;
                    next_biz = cursor.business;
                }
                None => {
                    next_max = 0;
                    next_view_at = 0;
                    next_biz.clear();
                }
            }
            for item in data
                .list
                .into_iter()
                .filter_map(|raw| map_cloud_history_item(raw, false))
            {
                if target_type == "all" || item.business == target_type {
                    items.push(item);
                }
            }
            has_more = raw_len > 0 && (next_max > 0 || next_view_at > 0);
            if !items.is_empty() || !has_more {
                break;
            }
            if cur_max == Some(next_max) && cur_view_at == Some(next_view_at) {
                break;
            }
            cur_max = (next_max > 0).then_some(next_max);
            cur_view_at = (next_view_at > 0).then_some(next_view_at);
            cur_biz = (!next_biz.trim().is_empty()).then(|| next_biz.clone());
        }

        Ok(CloudHistoryPage {
            items,
            max: next_max,
            view_at: next_view_at,
            cursor_business: next_biz,
            has_more,
        })
    }

    pub async fn cloud_history_search(
        &self,
        keyword: &str,
        business: &str,
        page: u32,
        page_size: u32,
    ) -> Result<CloudHistorySearchPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let trimmed = keyword.trim();
        if trimmed.is_empty() {
            return Err(BilibiliError::InvalidInput("搜索关键词不能为空".into()));
        }
        let biz = match business.trim() {
            "archive" => "archive",
            "pgc" => "pgc",
            "live" => "live",
            _ => "all",
        };
        let pn = page.max(1);
        let ps = page_size.clamp(1, 30);
        let response: ApiResponse<RawCloudHistorySearchData> = self
            .client
            .get(self.api_url("/x/web-interface/history/search"))
            .query(&[
                ("keyword", trimmed.to_owned()),
                ("pn", pn.to_string()),
                ("business", biz.to_owned()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let raw_len = data.list.len();
        let items: Vec<CloudHistoryItem> = data
            .list
            .into_iter()
            .filter_map(|raw| map_cloud_history_item(raw, true))
            .filter(|item| biz == "all" || item.business == biz)
            .collect();
        let page_has_more = data.page.as_ref().is_some_and(|p| {
            let eff_ps = if p.ps > 0 { p.ps } else { u64::from(ps) };
            u64::from(pn) * eff_ps < p.total && raw_len > 0
        });
        let has_more = data
            .has_more
            .unwrap_or_else(|| page_has_more || raw_len >= ps as usize);
        Ok(CloudHistorySearchPage {
            keyword: trimmed.to_owned(),
            business: biz.to_owned(),
            items,
            page: pn,
            has_more,
        })
    }

    pub async fn cloud_history_remove(&self, aid: u64) -> Result<(), BilibiliError> {
        self.cloud_history_remove_kid(&format!("archive_{aid}")).await
    }

    pub async fn cloud_history_remove_kid(&self, kid: &str) -> Result<(), BilibiliError> {
        let normalized_kid = normalize_history_kid(kid)?;
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("kid", normalized_kid), ("csrf", csrf)];
        let response: ApiResponse<Value> = self.post_form("/x/v2/history/delete", &params).await?;
        response.check_ok()
    }

    pub async fn cloud_history_clear(&self) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("csrf", csrf)];
        let response: ApiResponse<Value> = self.post_form("/x/v2/history/clear", &params).await?;
        response.check_ok()
    }

    pub async fn cloud_history_shadow_get(&self) -> Result<bool, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<Value> = self
            .client
            .get(self.api_url("/x/v2/history/shadow"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?;
        Ok(value_to_bool(data))
    }

    pub async fn cloud_history_shadow_set(&self, paused: bool) -> Result<bool, BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("switch", if paused { "true" } else { "false" }.to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> =
            self.post_form("/x/v2/history/shadow/set", &params).await?;
        response.check_ok()?;
        Ok(paused)
    }

    pub async fn space_followings(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<SpaceRelationsPage, BilibiliError> {
        let mid = validate_numeric_mid(mid)?;
        let pn = page.max(1);
        let ps = page_size.clamp(1, 50);
        let referer = format!("https://space.bilibili.com/{mid}/fans/follow");
        let kw = keyword.map(str::trim).filter(|s| !s.is_empty());
        let response: ApiResponse<RawSpaceRelationsData> = if let Some(name) = kw {
            if self.session().is_none() {
                return Err(BilibiliError::NotAuthenticated);
            }
            self.client
                .get(self.api_url("/x/relation/followings/search"))
                .header(REFERER, referer)
                .query(&[
                    ("vmid", mid.to_owned()),
                    ("name", name.to_owned()),
                    ("pn", pn.to_string()),
                    ("ps", ps.to_string()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        } else {
            self.client
                .get(self.api_url("/x/relation/followings"))
                .header(REFERER, referer)
                .query(&[
                    ("vmid", mid.to_owned()),
                    ("pn", pn.to_string()),
                    ("ps", ps.to_string()),
                    ("order", "desc".to_owned()),
                    ("order_type", String::new()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        };
        parse_space_relations_response(response, pn, ps, self.session().is_some())
    }

    pub async fn space_followers(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceRelationsPage, BilibiliError> {
        let mid = validate_numeric_mid(mid)?;
        let pn = page.max(1);
        let ps = page_size.clamp(1, 50);
        let referer = format!("https://space.bilibili.com/{mid}/fans/fans");
        let response: ApiResponse<RawSpaceRelationsData> = self
            .client
            .get(self.api_url("/x/relation/followers"))
            .header(REFERER, referer)
            .query(&[
                ("vmid", mid.to_owned()),
                ("pn", pn.to_string()),
                ("ps", ps.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        parse_space_relations_response(response, pn, ps, self.session().is_some())
    }

    pub async fn space_collections(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionsPage, BilibiliError> {
        let mid_trimmed = mid.trim();
        let page = page.max(1);
        let page_size = page_size.clamp(1, 50);
        self.ensure_buvid3().await;
        let response: ApiResponse<SpaceSeasonsSeriesData> = self
            .client
            .get(self.api_url("/x/polymer/web-space/seasons_series_list"))
            .header(REFERER, format!("https://space.bilibili.com/{mid_trimmed}/lists"))
            .header(ORIGIN, "https://space.bilibili.com")
            .query(&[
                ("mid", mid_trimmed.to_owned()),
                ("page_num", page.to_string()),
                ("page_size", page_size.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let lists = response
            .optional_data()?
            .and_then(|data| data.items_lists)
            .unwrap_or_default();
        let mut items = Vec::with_capacity(lists.seasons_list.len() + lists.series_list.len());
        for entry in lists.seasons_list {
            let meta = entry.meta;
            let raw_title = if !meta.title.trim().is_empty() {
                meta.title.trim().to_owned()
            } else {
                meta.name
                    .trim()
                    .strip_prefix("合集·")
                    .unwrap_or(meta.name.trim())
                    .to_owned()
            };
            let cover = {
                let direct = normalize_image_url(meta.cover);
                if !direct.is_empty() {
                    direct
                } else {
                    entry
                        .archives
                        .first()
                        .map(|arc| normalize_image_url(arc.pic.clone()))
                        .unwrap_or_default()
                }
            };
            let entry_mid = if !meta.mid.trim().is_empty() && meta.mid.trim() != "0" {
                meta.mid
            } else {
                mid_trimmed.to_owned()
            };
            items.push(SpaceCollectionSummary {
                kind: "season".into(),
                id: meta.season_id,
                mid: entry_mid,
                title: strip_html(&raw_title),
                cover_url: cover,
                description: meta.description.trim().to_owned(),
                total: meta.total,
                updated_at: meta.ptime,
            });
        }
        for entry in lists.series_list {
            let meta = entry.meta;
            let cover = {
                let direct = normalize_image_url(meta.cover);
                if !direct.is_empty() {
                    direct
                } else {
                    entry
                        .archives
                        .first()
                        .map(|arc| normalize_image_url(arc.pic.clone()))
                        .unwrap_or_default()
                }
            };
            let entry_mid = if !meta.mid.trim().is_empty() && meta.mid.trim() != "0" {
                meta.mid
            } else {
                mid_trimmed.to_owned()
            };
            items.push(SpaceCollectionSummary {
                kind: "series".into(),
                id: meta.series_id,
                mid: entry_mid,
                title: strip_html(meta.name.trim()),
                cover_url: cover,
                description: meta.description.trim().to_owned(),
                total: meta.total,
                updated_at: meta.mtime,
            });
        }
        let total = lists
            .page
            .as_ref()
            .map(|p| p.total)
            .filter(|&v| v > 0)
            .unwrap_or(items.len() as u64);
        let has_more = u64::from(page) * u64::from(page_size) < total && !items.is_empty();
        Ok(SpaceCollectionsPage {
            items,
            page,
            page_size,
            total,
            has_more,
        })
    }

    pub async fn space_collection_archives(
        &self,
        mid: &str,
        kind: &str,
        id: u64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionArchivesPage, BilibiliError> {
        let mid_trimmed = mid.trim();
        let page = page.max(1);
        let page_size = page_size.clamp(1, 50);
        let normalized_kind = if kind.eq_ignore_ascii_case("series") {
            "series"
        } else {
            "season"
        };
        self.ensure_buvid3().await;
        let response: ApiResponse<SpaceCollectionArchivesData> = if normalized_kind == "series" {
            self.client
                .get(self.api_url("/x/series/archives"))
                .header(REFERER, format!("https://space.bilibili.com/{mid_trimmed}/lists"))
                .header(ORIGIN, "https://space.bilibili.com")
                .query(&[
                    ("mid", mid_trimmed.to_owned()),
                    ("series_id", id.to_string()),
                    ("only_normal", "true".into()),
                    ("sort", "desc".into()),
                    ("pn", page.to_string()),
                    ("ps", page_size.to_string()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        } else {
            self.client
                .get(self.api_url("/x/polymer/web-space/seasons_archives_list"))
                .header(REFERER, format!("https://space.bilibili.com/{mid_trimmed}/lists"))
                .header(ORIGIN, "https://space.bilibili.com")
                .query(&[
                    ("mid", mid_trimmed.to_owned()),
                    ("season_id", id.to_string()),
                    ("sort_reverse", "false".into()),
                    ("page_num", page.to_string()),
                    ("page_size", page_size.to_string()),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?
        };
        let data = response.optional_data()?.unwrap_or_default();
        let title = data
            .meta
            .as_ref()
            .map(|m| {
                let t = if !m.title.trim().is_empty() {
                    m.title.trim()
                } else {
                    m.name.trim()
                };
                strip_html(t)
            })
            .unwrap_or_default();
        let items: Vec<VideoSummary> = data
            .archives
            .into_iter()
            .filter(|arc| !arc.bvid.trim().is_empty())
            .map(|arc| {
                let author_id = if !mid_trimmed.is_empty() {
                    Some(mid_trimmed.to_owned())
                } else {
                    None
                };
                VideoSummary {
                    bvid: arc.bvid,
                    title: strip_html(&arc.title),
                    creator: arc.author,
                    duration_ms: arc.duration * 1_000,
                    play_count: arc.stat.as_ref().map_or(0, |s| s.view),
                    cover_url: normalize_image_url(arc.pic),
                    aid: (arc.aid > 0).then_some(arc.aid),
                    author_id,
                    author_avatar: None,
                    danmaku_count: arc.stat.as_ref().map(|s| s.danmaku),
                    pubdate: (arc.pubdate > 0).then_some(arc.pubdate),
                    rcmd_reason: None,
                    editorial_note: None,
                }
            })
            .collect();
        let total = data
            .page
            .as_ref()
            .map(|p| p.total)
            .filter(|&v| v > 0)
            .unwrap_or(items.len() as u64);
        let has_more = u64::from(page) * u64::from(page_size) < total && !items.is_empty();
        Ok(SpaceCollectionArchivesPage {
            kind: normalized_kind.into(),
            id,
            title,
            items,
            page,
            page_size,
            total,
            has_more,
        })
    }

    pub async fn space_dynamics(
        &self,
        mid: &str,
        offset: Option<&str>,
    ) -> Result<DynamicFeedPage, BilibiliError> {
        let mid_trimmed = mid.trim();
        self.ensure_buvid3().await;
        let mut raw_params: Vec<(&str, &str)> = vec![
            ("host_mid", mid_trimmed),
            ("features", "itemOpusStyle"),
        ];
        let offset_clean = offset.map(str::trim).filter(|value| !value.is_empty());
        if let Some(off) = offset_clean {
            raw_params.push(("offset", off));
        }
        let query: Vec<(String, String)> = match self.get_wbi_signer().await {
            Ok(signer) => parse_signed_query(&signer.sign_at(&raw_params, unix_timestamp()?)),
            Err(_) => raw_params
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        };
        let response: ApiResponse<DynamicFeedData> = self
            .client
            .get(self.api_url("/x/polymer/web-dynamic/v1/feed/space"))
            .header(REFERER, format!("https://space.bilibili.com/{mid_trimmed}/dynamic"))
            .header(ORIGIN, "https://space.bilibili.com")
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<DynamicFeedItem> = data
            .items
            .into_iter()
            .filter_map(map_rich_dynamic_item)
            .collect();
        Ok(DynamicFeedPage {
            items,
            offset: data.offset,
            has_more: data.has_more,
        })
    }

    pub async fn following_dynamic_feed(
        &self,
        feed_type: &str,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<DynamicFeedPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let normalized_type = match feed_type.trim().to_ascii_lowercase().as_str() {
            "video" => "video",
            "draw" => "draw",
            _ => "all",
        };
        let upstream_type = if normalized_type == "video" {
            "video"
        } else {
            "all"
        };
        let max_attempts = if normalized_type == "draw" { 5 } else { 1 };
        let mut current_offset = offset
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let mut collected = Vec::new();
        let mut final_offset = String::new();
        let mut final_has_more = false;

        for _ in 0..max_attempts {
            let mut query = vec![
                ("type", upstream_type.to_owned()),
                ("features", "itemOpusStyle".into()),
                ("timezone_offset", "-480".into()),
                ("page", "1".into()),
            ];
            if let Some(ref off) = current_offset {
                query.push(("offset", off.clone()));
            }
            if let Some(mid) = host_mid.map(str::trim).filter(|value| !value.is_empty()) {
                query.push(("host_mid", mid.to_owned()));
            }
            let response: ApiResponse<DynamicFeedData> = self
                .client
                .get(self.api_url("/x/polymer/web-dynamic/v1/feed/all"))
                .query(&query)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let data = response.optional_data()?.unwrap_or_default();
            final_offset = data.offset;
            final_has_more = data.has_more;
            for item in data.items.into_iter().filter_map(map_rich_dynamic_item) {
                let keep = match normalized_type {
                    "video" => item.kind == "av" && item.video.is_some(),
                    "draw" => item.kind == "draw" || item.kind == "word",
                    _ => true,
                };
                if keep {
                    collected.push(item);
                }
            }
            if !collected.is_empty() || !final_has_more || final_offset.is_empty() {
                break;
            }
            current_offset = Some(final_offset.clone());
        }

        Ok(DynamicFeedPage {
            items: collected,
            offset: final_offset,
            has_more: final_has_more,
        })
    }

    pub async fn dynamic_like(&self, dynamic_id: &str, like: bool) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let dyn_id = dynamic_id.trim();
        let response: ApiResponse<Value> = self
            .client
            .post(self.api_url("/x/dynamic/feed/operate/like"))
            .query(&[("csrf", csrf)])
            .json(&serde_json::json!({
                "dyn_id_str": dyn_id,
                "up": if like { 1 } else { 2 }
            }))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        response.check_ok()
    }

    pub async fn messages_unread(&self) -> Result<MessagesUnread, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<RawMessagesUnreadData> = self
            .client
            .get(self.api_url("/x/msgfeed/unread"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(MessagesUnread {
            reply: data.reply,
            at: data.at,
            like: data.like,
            system: data.sys_msg,
            total: data.reply + data.at + data.like + data.sys_msg,
        })
    }

    pub async fn messages_reply(
        &self,
        cursor_id: Option<u64>,
        cursor_time: Option<u64>,
    ) -> Result<MessagesPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let mut query = vec![("build", "0".to_owned()), ("mobi_app", "web".to_owned())];
        if let Some(id) = cursor_id.filter(|&v| v > 0) {
            query.push(("id", id.to_string()));
        }
        if let Some(t) = cursor_time.filter(|&v| v > 0) {
            query.push(("reply_time", t.to_string()));
        }
        let response: ApiResponse<RawMsgFeedListData> = self
            .client
            .get(self.api_url("/x/msgfeed/reply"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<MessageItem> = data
            .items
            .into_iter()
            .map(|entry| {
                let user = entry.user.unwrap_or_default();
                let item = entry.item.unwrap_or_default();
                let content = strip_html(item.source_content.trim());
                let excerpt = {
                    let target_reply = strip_html(item.target_reply_content.trim());
                    if !target_reply.is_empty() {
                        Some(target_reply)
                    } else {
                        let t = strip_html(item.title.trim());
                        (!t.is_empty()).then_some(t)
                    }
                };
                let target = extract_message_target(&item, entry.like_state);
                MessageItem {
                    id: entry.id,
                    kind: "reply".into(),
                    actor_mid: non_empty_mid(user.mid),
                    actor_name: user.nickname,
                    actor_avatar_url: non_empty_image(user.avatar),
                    extra_actors_count: 0,
                    title: None,
                    content,
                    source_excerpt: excerpt,
                    time: entry.reply_time,
                    target,
                }
            })
            .collect();
        let cursor = data.cursor.unwrap_or_default();
        let has_more = !cursor.is_end && !items.is_empty();
        Ok(MessagesPage {
            read_cursor: None,
            items,
            cursor_id: (cursor.id > 0).then_some(cursor.id),
            cursor_time: (cursor.time > 0).then_some(cursor.time),
            has_more,
        })
    }

    pub async fn messages_at(
        &self,
        cursor_id: Option<u64>,
        cursor_time: Option<u64>,
    ) -> Result<MessagesPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let mut query = vec![("build", "0".to_owned()), ("mobi_app", "web".to_owned())];
        if let Some(id) = cursor_id.filter(|&v| v > 0) {
            query.push(("id", id.to_string()));
        }
        if let Some(t) = cursor_time.filter(|&v| v > 0) {
            query.push(("at_time", t.to_string()));
        }
        let response: ApiResponse<RawMsgFeedListData> = self
            .client
            .get(self.api_url("/x/msgfeed/at"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<MessageItem> = data
            .items
            .into_iter()
            .map(|entry| {
                let user = entry.user.unwrap_or_default();
                let item = entry.item.unwrap_or_default();
                let content = strip_html(item.source_content.trim());
                let excerpt = {
                    let t = strip_html(item.title.trim());
                    (!t.is_empty()).then_some(t)
                };
                let target = extract_message_target(&item, entry.like_state);
                MessageItem {
                    id: entry.id,
                    kind: "at".into(),
                    actor_mid: non_empty_mid(user.mid),
                    actor_name: user.nickname,
                    actor_avatar_url: non_empty_image(user.avatar),
                    extra_actors_count: 0,
                    title: None,
                    content,
                    source_excerpt: excerpt,
                    time: entry.at_time,
                    target,
                }
            })
            .collect();
        let cursor = data.cursor.unwrap_or_default();
        let has_more = !cursor.is_end && !items.is_empty();
        Ok(MessagesPage {
            read_cursor: None,
            items,
            cursor_id: (cursor.id > 0).then_some(cursor.id),
            cursor_time: (cursor.time > 0).then_some(cursor.time),
            has_more,
        })
    }

    pub async fn messages_like(
        &self,
        cursor_id: Option<u64>,
        cursor_time: Option<u64>,
    ) -> Result<MessagesPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let mut query = vec![("build", "0".to_owned()), ("mobi_app", "web".to_owned())];
        if let Some(id) = cursor_id.filter(|&v| v > 0) {
            query.push(("id", id.to_string()));
        }
        if let Some(t) = cursor_time.filter(|&v| v > 0) {
            query.push(("like_time", t.to_string()));
        }
        let response: ApiResponse<RawMsgFeedLikeData> = self
            .client
            .get(self.api_url("/x/msgfeed/like"))
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let latest_items = data.latest.map(|b| b.items).unwrap_or_default();
        let total_bucket = data.total.unwrap_or_default();
        let cursor = total_bucket.cursor.unwrap_or_default();
        let mut seen = HashSet::new();
        let mut items = Vec::with_capacity(latest_items.len() + total_bucket.items.len());
        for entry in latest_items.into_iter().chain(total_bucket.items.into_iter()) {
            if entry.id > 0 && !seen.insert(entry.id) {
                continue;
            }
            let primary_user = entry.users.into_iter().next().unwrap_or_default();
            let item = entry.item.unwrap_or_default();
            let title_clean = strip_html(item.title.trim());
            let target = extract_message_target(&item, 0);
            items.push(MessageItem {
                id: entry.id,
                kind: "like".into(),
                actor_mid: non_empty_mid(primary_user.mid),
                actor_name: primary_user.nickname,
                actor_avatar_url: non_empty_image(primary_user.avatar),
                extra_actors_count: entry.counts.saturating_sub(1),
                title: None,
                content: title_clean.clone(),
                source_excerpt: (!title_clean.is_empty()).then_some(title_clean),
                time: entry.like_time,
                target,
            });
        }
        let has_more = !cursor.is_end && !items.is_empty();
        Ok(MessagesPage {
            read_cursor: None,
            items,
            cursor_id: (cursor.id > 0).then_some(cursor.id),
            cursor_time: (cursor.time > 0).then_some(cursor.time),
            has_more,
        })
    }

    async fn system_notify_list(
        &self,
        path: &str,
        size: &str,
    ) -> Result<Vec<RawSystemNotifyItem>, BilibiliError> {
        let response: ApiResponse<RawSystemNotifyData> = self
            .client
            .get(self.message_url(path))
            .header(REFERER, "https://message.bilibili.com/")
            .header(ORIGIN, "https://message.bilibili.com")
            .query(&[("page_size", size), ("build", "0"), ("mobi_app", "web")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(response
            .optional_data()?
            .unwrap_or_default()
            .system_notify_list)
    }

    pub async fn messages_system(
        &self,
        cursor: Option<u64>,
    ) -> Result<MessagesPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let cursor = cursor.filter(|&v| v > 0);
        let (mut entries, complete) = if let Some(before) = cursor {
            let response: ApiResponse<Vec<RawSystemNotifyItem>> = self
                .client
                .get(self.message_url("/x/sys-msg/query_notify_list"))
                .header(REFERER, "https://message.bilibili.com/")
                .header(ORIGIN, "https://message.bilibili.com")
                .query(&[
                    ("cursor", before.to_string().as_str()),
                    ("data_type", "1"),
                    ("build", "0"),
                    ("mobi_app", "web"),
                ])
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            (response.optional_data()?.unwrap_or_default(), false)
        } else {
            let (unified, personal) = tokio::join!(
                self.system_notify_list("/x/sys-msg/query_unified_notify", "10"),
                self.system_notify_list("/x/sys-msg/query_user_notify", "20"),
            );
            match (unified, personal) {
                (Ok(mut a), Ok(b)) => {
                    a.extend(b);
                    (a, true)
                }
                // Keep the accessible notifications visible, but do not acknowledge unseen ones.
                (Ok(items), Err(_)) | (Err(_), Ok(items)) if !items.is_empty() => (items, false),
                (Err(e), _) | (_, Err(e)) => return Err(e),
            }
        };
        entries.sort_by_key(|item| std::cmp::Reverse(item.cursor));
        let mut seen = HashSet::new();
        entries.retain(|item| item.id == 0 || seen.insert(item.id));
        if let Some(before) = cursor {
            entries.retain(|item| item.cursor < before);
        }
        let next_cursor = entries.last().map(|item| item.cursor).filter(|&c| c > 0);
        let read_cursor = entries
            .first()
            .map(|item| item.cursor)
            .filter(|_| complete && next_cursor.is_some());
        let items: Vec<MessageItem> = entries
            .into_iter()
            .map(|entry| {
                let title_clean = strip_html(entry.title.trim());
                let content_clean = sanitize_system_notify_text(&entry.content);
                let time = parse_system_notify_time(&entry.time_at);
                MessageItem {
                    id: entry.id,
                    kind: "system".into(),
                    actor_mid: None,
                    actor_name: "系统通知".into(),
                    actor_avatar_url: None,
                    extra_actors_count: 0,
                    title: (!title_clean.is_empty()).then_some(title_clean),
                    content: content_clean,
                    source_excerpt: None,
                    time,
                    target: None,
                }
            })
            .collect();
        Ok(MessagesPage {
            read_cursor,
            cursor_id: next_cursor,
            cursor_time: None,
            has_more: next_cursor.is_some() && !items.is_empty(),
            items,
        })
    }

    pub async fn messages_read_system(&self, cursor: u64) -> Result<(), BilibiliError> {
        if cursor == 0 {
            return Err(BilibiliError::InvalidInput("missing system cursor".into()));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let response: ApiResponse<Value> = self
            .client
            .get(self.message_url("/x/sys-msg/update_cursor"))
            .header(REFERER, "https://message.bilibili.com/")
            .header(ORIGIN, "https://message.bilibili.com")
            .query(&[
                ("cursor", cursor.to_string().as_str()),
                ("has_up", "0"),
                ("build", "0"),
                ("mobi_app", "web"),
                ("csrf", &csrf),
                ("csrf_token", &csrf),
            ])
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(reqwest::Error::without_url)?
            .json()
            .await
            .map_err(reqwest::Error::without_url)?;
        response.check_ok()
    }

    pub async fn live_areas(&self) -> Result<Vec<LiveParentArea>, BilibiliError> {
        if let Ok(cache) = self.live_areas_cache.lock()
            && let Some((fetched_at, areas)) = cache.as_ref()
            && fetched_at.elapsed() < LIVE_AREAS_CACHE_TTL
        {
            return Ok(areas.clone());
        }
        self.ensure_buvid3().await;
        let response: ApiResponse<RawLiveWebAreaListData> = self
            .client
            .get(self.live_url("/xlive/web-interface/v1/index/getWebAreaList"))
            .header(REFERER, "https://live.bilibili.com/")
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&[("source_id", "2")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let areas: Vec<LiveParentArea> = data
            .data
            .into_iter()
            .filter_map(|raw| {
                let name = raw.name.trim().to_owned();
                if raw.id == 0 || name.is_empty() {
                    return None;
                }
                let parent_id = raw.id as u32;
                let mut hot_subs: Vec<LiveSubArea> = Vec::new();
                let mut normal_subs: Vec<LiveSubArea> = Vec::new();
                let mut seen_sub_ids = HashSet::new();
                for sub in raw.list {
                    let sub_name = sub.name.trim().to_owned();
                    if sub.id == 0 || sub_name.is_empty() || !seen_sub_ids.insert(sub.id) {
                        continue;
                    }
                    let sub_parent = if sub.parent_id > 0 {
                        sub.parent_id as u32
                    } else {
                        parent_id
                    };
                    let hot = sub.hot_status == 1;
                    let mapped = LiveSubArea {
                        id: sub.id as u32,
                        parent_id: sub_parent,
                        name: sub_name,
                        hot,
                    };
                    if hot {
                        hot_subs.push(mapped);
                    } else {
                        normal_subs.push(mapped);
                    }
                }
                hot_subs.extend(normal_subs);
                hot_subs.truncate(24);
                Some(LiveParentArea {
                    id: parent_id,
                    name,
                    sub_areas: hot_subs,
                })
            })
            .collect();
        if !areas.is_empty()
            && let Ok(mut cache) = self.live_areas_cache.lock()
        {
            *cache = Some((Instant::now(), areas.clone()));
        }
        Ok(areas)
    }

    pub async fn live_popular(&self, page: u32) -> Result<LiveRoomsPage, BilibiliError> {
        self.live_popular_by_area(page, 0).await
    }

    pub async fn live_popular_by_area(
        &self,
        page: u32,
        parent_area_id: u32,
    ) -> Result<LiveRoomsPage, BilibiliError> {
        self.live_popular_by_area_and_sub(page, parent_area_id, 0)
            .await
    }

    pub async fn live_popular_by_area_and_sub(
        &self,
        page: u32,
        parent_area_id: u32,
        area_id: u32,
    ) -> Result<LiveRoomsPage, BilibiliError> {
        let page = page.max(1);
        let effective_area_id = if parent_area_id == 0 { 0 } else { area_id };
        self.ensure_buvid3().await;
        let map_room = |r: RawLiveAreaRoomItem| {
            let cover = first_non_empty_image([r.cover, r.user_cover, r.system_cover, r.keyframe]);
            LiveRoomSummary {
                room_id: r.roomid,
                uid: r.uid,
                title: strip_html(r.title.trim()),
                uname: r.uname,
                avatar_url: normalize_image_url(r.face),
                cover_url: cover,
                online: r.online,
                area_name: r.area_name,
                parent_area_name: r.parent_name,
                live_status: 1,
            }
        };
        let primary = self
            .client
            .get(self.live_url("/room/v3/area/getRoomList"))
            .header(REFERER, "https://live.bilibili.com/")
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&[
                ("platform", "web".to_owned()),
                ("parent_area_id", parent_area_id.to_string()),
                ("area_id", effective_area_id.to_string()),
                ("page", page.to_string()),
                ("page_size", "20".to_owned()),
                ("sort_type", "online".to_owned()),
            ])
            .send()
            .await;

        // STRICT HONESTY RULE: when a specific parent_area_id > 0 or area_id > 0 is requested,
        // NEVER silently fall back to site-wide `getMoreRecList`!
        if parent_area_id > 0 || effective_area_id > 0 {
            let resp = primary?.error_for_status()?;
            let parsed: ApiResponse<RawLiveAreaRoomListData> = resp.json().await?;
            let data = parsed.optional_data()?.unwrap_or_default();
            let items: Vec<LiveRoomSummary> = data
                .list
                .into_iter()
                .filter(|r| r.roomid > 0)
                .map(map_room)
                .collect();
            let has_more = !items.is_empty() && (data.has_more != 0 || items.len() >= 20);
            return Ok(LiveRoomsPage {
                items,
                page,
                has_more,
            });
        }

        if let Ok(resp) = primary
            && let Ok(resp) = resp.error_for_status()
            && let Ok(parsed) = resp.json::<ApiResponse<RawLiveAreaRoomListData>>().await
            && let Ok(Some(data)) = parsed.optional_data()
            && !data.list.is_empty()
        {
            let items: Vec<LiveRoomSummary> = data
                .list
                .into_iter()
                .filter(|r| r.roomid > 0)
                .map(map_room)
                .collect();
            let has_more = data.has_more != 0 || items.len() >= 20;
            return Ok(LiveRoomsPage {
                items,
                page,
                has_more,
            });
        }

        let response: ApiResponse<RawLiveMoreRecData> = self
            .client
            .get(self.live_url("/xlive/web-interface/v1/webMain/getMoreRecList"))
            .header(REFERER, "https://live.bilibili.com/")
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&[("platform", "web")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<LiveRoomSummary> = data
            .recommend_room_list
            .into_iter()
            .filter(|r| r.roomid > 0)
            .map(|r| {
                let cover = first_non_empty_image([r.cover, r.user_cover, r.system_cover, r.keyframe]);
                LiveRoomSummary {
                    room_id: r.roomid,
                    uid: r.uid,
                    title: strip_html(r.title.trim()),
                    uname: r.uname,
                    avatar_url: normalize_image_url(r.face),
                    cover_url: cover,
                    online: r.online,
                    area_name: r.area_name,
                    parent_area_name: r.parent_name,
                    live_status: 1,
                }
            })
            .collect();
        Ok(LiveRoomsPage {
            items,
            page,
            has_more: false,
        })
    }

    pub async fn live_followed(&self, page: u32) -> Result<LiveRoomsPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let page = page.max(1);
        let response: ApiResponse<RawLiveFollowedData> = self
            .client
            .get(self.live_url("/xlive/web-ucenter/v1/xfetter/GetWebList"))
            .header(REFERER, "https://live.bilibili.com/")
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&[("page", page.to_string()), ("page_size", "20".to_owned())])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.optional_data()?.unwrap_or_default();
        let items: Vec<LiveRoomSummary> = data
            .rooms
            .into_iter()
            .filter(|r| r.room_id > 0)
            .map(|r| {
                let cover = first_non_empty_image([r.cover_from_user, r.keyframe, r.cover]);
                LiveRoomSummary {
                    room_id: r.room_id,
                    uid: r.uid,
                    title: strip_html(r.title.trim()),
                    uname: r.uname,
                    avatar_url: normalize_image_url(r.face),
                    cover_url: cover,
                    online: r.online,
                    area_name: r.area_v2_name,
                    parent_area_name: r.area_v2_parent_name,
                    live_status: r.live_status,
                }
            })
            .collect();
        let has_more = u64::from(page) * 20 < data.count && !items.is_empty();
        Ok(LiveRoomsPage {
            items,
            page,
            has_more,
        })
    }

    pub async fn live_room_detail(&self, room_id: u64) -> Result<LiveRoomDetail, BilibiliError> {
        self.ensure_buvid3().await;
        let response: ApiResponse<RawLiveRoomInfoData> = self
            .client
            .get(self.live_url("/room/v1/Room/get_info"))
            .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&[("room_id", room_id.to_string())])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let info = response.data()?;
        let has_uid = !info.uid.trim().is_empty() && info.uid.trim() != "0";
        let master_fut = async {
            if !has_uid {
                return None;
            }
            let master_resp = self
                .client
                .get(self.live_url("/live_user/v1/Master/info"))
                .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
                .header(ORIGIN, "https://live.bilibili.com")
                .query(&[("uid", info.uid.as_str())])
                .send()
                .await
                .ok()?;
            let master_resp = master_resp.error_for_status().ok()?;
            let parsed = master_resp
                .json::<ApiResponse<RawLiveMasterInfoData>>()
                .await
                .ok()?;
            let master = parsed.optional_data().ok()??;
            master.info
        };
        let follow_fut = async {
            if has_uid && self.session().is_some() {
                self.fetch_following_status(info.uid.trim()).await
            } else {
                None
            }
        };
        let (master_opt, following) = tokio::join!(master_fut, follow_fut);
        let (uname, avatar_url) = match master_opt {
            Some(m) => (m.uname, normalize_image_url(m.face)),
            None => (String::new(), String::new()),
        };
        let live_status = u8::try_from(info.live_status).unwrap_or(0);
        let live_start_ts = if live_status == 1 {
            let parsed_ts = parse_system_notify_time(&info.live_time);
            (parsed_ts > 0).then_some(parsed_ts)
        } else {
            None
        };
        let keyframe_url = non_empty_image(info.keyframe.clone());
        let cover_url = first_non_empty_image([info.user_cover, info.keyframe]);
        Ok(LiveRoomDetail {
            room_id: if info.room_id > 0 { info.room_id } else { room_id },
            short_id: info.short_id,
            uid: info.uid,
            title: strip_html(info.title.trim()),
            uname,
            avatar_url,
            cover_url,
            keyframe_url,
            area_name: info.area_name,
            online: info.online,
            live_status,
            description: strip_html(info.description.trim()),
            live_start_ts,
            following,
        })
    }

    pub async fn dynamic_detail(
        &self,
        dynamic_id: &str,
    ) -> Result<DynamicArticleDetail, BilibiliError> {
        let id = dynamic_id.trim();
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(BilibiliError::InvalidInput("动态 ID 格式无效".into()));
        }
        self.ensure_buvid3().await;

        // Step 1: Primary opus/detail path (works cleanly even when guest!)
        let opus_res: Result<Option<DynamicArticleDetail>, BilibiliError> = async {
            let features = "onlyfansVote,onlyfansAssetsV2,decorationCard,htmlTag,header";
            let query = match self.get_wbi_signer().await {
                Ok(signer) => {
                    let signed = signer.sign_at(&[("id", id), ("features", features)], unix_timestamp()?);
                    parse_signed_query(&signed)
                }
                Err(_) => vec![
                    ("id".into(), id.to_owned()),
                    ("features".into(), features.to_owned()),
                ],
            };
            let resp: ApiResponse<RawOpusDetailData> = self
                .client
                .get(self.api_url("/x/polymer/web-dynamic/v1/opus/detail"))
                .header(REFERER, format!("https://www.bilibili.com/opus/{id}"))
                .header(ORIGIN, "https://www.bilibili.com")
                .query(&query)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let Some(data) = resp.optional_data()? else {
                return Ok(None);
            };
            let Some(item) = data.item else {
                return Ok(None);
            };
            Ok(Some(map_opus_detail_item(id, item)))
        }
        .await;

        if let Ok(Some(detail)) = opus_res
            && (!detail.blocks.is_empty() || !detail.title.is_empty())
        {
            return Ok(detail);
        }

        // Step 2: Fallback web-dynamic/v1/detail?features=itemOpusStyle
        let fallback_query = match self.get_wbi_signer().await {
            Ok(signer) => {
                let signed = signer.sign_at(
                    &[("id", id), ("features", "itemOpusStyle")],
                    unix_timestamp()?,
                );
                parse_signed_query(&signed)
            }
            Err(_) => vec![
                ("id".into(), id.to_owned()),
                ("features".into(), "itemOpusStyle".to_owned()),
            ],
        };
        let resp: ApiResponse<RawDynamicDetailData> = self
            .client
            .get(self.api_url("/x/polymer/web-dynamic/v1/detail"))
            .header(REFERER, format!("https://t.bilibili.com/{id}"))
            .header(ORIGIN, "https://t.bilibili.com")
            .query(&fallback_query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = resp.optional_data()?.unwrap_or_default();
        let Some(item) = data.item else {
            return Err(BilibiliError::Api {
                code: -404,
                message: "原动态已不存在".into(),
            });
        };
        Ok(map_dynamic_detail_item(id, item))
    }

    pub async fn live_play_info(
        &self,
        room_id: u64,
        qn: Option<u32>,
    ) -> Result<LivePlayInfo, BilibiliError> {
        self.ensure_buvid3().await;
        let target_qn = qn.filter(|&v| v > 0).unwrap_or(10_000);
        let response: ApiResponse<RawLivePlayInfoData> = self
            .client
            .get(self.live_url("/xlive/web-room/v2/index/getRoomPlayInfo"))
            .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&[
                ("room_id", room_id.to_string()),
                ("protocol", "0,1".into()),
                ("format", "0,1,2".into()),
                ("codec", "0,1".into()),
                ("qn", target_qn.to_string()),
                ("platform", "web".into()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let real_room_id = if data.room_id > 0 { data.room_id } else { room_id };
        let Some(playurl) = data.playurl_info.and_then(|info| info.playurl) else {
            return Ok(LivePlayInfo {
                room_id: real_room_id,
                current_qn: target_qn,
                accept_qn: Vec::new(),
                stream_kind: "hls-fmp4".into(),
                urls: Vec::new(),
                candidates: Vec::new(),
            });
        };
        let mut qn_labels: HashMap<u32, String> = HashMap::new();
        for desc in playurl.g_qn_desc {
            if desc.qn > 0 && !desc.desc.trim().is_empty() {
                qn_labels.insert(desc.qn, desc.desc.trim().to_owned());
            }
        }

        struct Candidate {
            rank: u8,
            kind: &'static str,
            codec: String,
            current_qn: u32,
            accept_qn: Vec<u32>,
            urls: Vec<String>,
        }
        let mut candidates: Vec<Candidate> = Vec::new();
        for stream in playurl.stream {
            let proto = stream.protocol_name.trim().to_ascii_lowercase();
            for format in stream.format {
                let fmt = format.format_name.trim().to_ascii_lowercase();
                for codec in format.codec {
                    let codec_name = codec.codec_name.trim().to_ascii_lowercase();
                    let (rank, kind) = match (proto.as_str(), fmt.as_str(), codec_name.as_str()) {
                        ("http_hls", "fmp4", "avc") => (0, "hls-fmp4"),
                        ("http_hls", "ts", "avc") => (1, "hls-ts"),
                        ("http_hls", "fmp4", _) => (2, "hls-fmp4"),
                        ("http_hls", "ts", _) => (3, "hls-ts"),
                        ("http_stream", "flv", "avc") => (4, "flv"),
                        ("http_stream", "flv", _) => (5, "flv"),
                        _ => continue,
                    };
                    let mut seen = HashSet::new();
                    let mut urls = Vec::new();
                    for u in codec.url_info {
                        let raw = format!("{}{}{}", u.host.trim(), codec.base_url.trim(), u.extra.trim());
                        let normalized = normalize_image_url(raw);
                        if !normalized.is_empty() && seen.insert(normalized.clone()) {
                            urls.push(normalized);
                        }
                    }
                    if urls.is_empty() {
                        continue;
                    }
                    let normalized_codec = if codec_name.is_empty() {
                        "avc".to_owned()
                    } else {
                        codec_name
                    };
                    if let Some(existing) = candidates
                        .iter_mut()
                        .find(|c| c.kind == kind && c.codec == normalized_codec)
                    {
                        for url in urls {
                            if !existing.urls.contains(&url) {
                                existing.urls.push(url);
                            }
                        }
                    } else {
                        candidates.push(Candidate {
                            rank,
                            kind,
                            codec: normalized_codec,
                            current_qn: codec.current_qn,
                            accept_qn: codec.accept_qn,
                            urls,
                        });
                    }
                }
            }
        }
        candidates.sort_by_key(|c| c.rank);
        let Some(best) = candidates.first() else {
            return Ok(LivePlayInfo {
                room_id: real_room_id,
                current_qn: target_qn,
                accept_qn: Vec::new(),
                stream_kind: "hls-fmp4".into(),
                urls: Vec::new(),
                candidates: Vec::new(),
            });
        };
        let best_current_qn = if best.current_qn > 0 {
            best.current_qn
        } else {
            target_qn
        };
        let best_stream_kind = best.kind.to_owned();
        let best_urls = best.urls.clone();
        let accept_qn: Vec<LiveQualityOption> = best
            .accept_qn
            .iter()
            .copied()
            .map(|q| LiveQualityOption {
                qn: q,
                label: qn_labels
                    .get(&q)
                    .cloned()
                    .unwrap_or_else(|| default_live_qn_label(q).to_owned()),
            })
            .collect();
        let exported_candidates: Vec<LivePlayCandidate> = candidates
            .into_iter()
            .map(|c| LivePlayCandidate {
                stream_kind: c.kind.to_owned(),
                codec: c.codec,
                urls: c.urls,
            })
            .collect();
        Ok(LivePlayInfo {
            room_id: real_room_id,
            current_qn: best_current_qn,
            accept_qn,
            stream_kind: best_stream_kind,
            urls: best_urls,
            candidates: exported_candidates,
        })
    }

    pub async fn live_danmu_info(&self, room_id: u64) -> Result<LiveDanmuInfo, BilibiliError> {
        self.ensure_buvid3().await;
        let room_str = room_id.to_string();
        let params: Vec<(&str, &str)> = vec![("id", &room_str), ("type", "0")];
        let query: Vec<(String, String)> = match self.get_wbi_signer().await {
            Ok(signer) => parse_signed_query(&signer.sign_at(&params, unix_timestamp()?)),
            Err(_) => params
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        };
        let response: ApiResponse<RawLiveDanmuInfoData> = self
            .client
            .get(self.live_url("/xlive/web-room/v1/index/getDanmuInfo"))
            .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
            .header(ORIGIN, "https://live.bilibili.com")
            .query(&query)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let uid = self
            .cookie_value("DedeUserID")
            .and_then(|raw| raw.parse::<u64>().ok())
            .unwrap_or(0);
        let buvid = self.cookie_value("buvid3").unwrap_or_default();
        let hosts: Vec<LiveDanmuHost> = data
            .host_list
            .into_iter()
            .filter(|h| !h.host.trim().is_empty())
            .map(|h| LiveDanmuHost {
                host: h.host,
                port: if h.port > 0 { h.port } else { 2243 },
                wss_port: if h.wss_port > 0 { h.wss_port } else { 443 },
                ws_port: if h.ws_port > 0 { h.ws_port } else { 2244 },
            })
            .collect();
        Ok(LiveDanmuInfo {
            room_id,
            uid,
            token: data.token,
            buvid,
            hosts,
        })
    }

    pub async fn live_send_danmaku(
        &self,
        room_id: u64,
        msg: &str,
        color: Option<u32>,
        mode: Option<u8>,
    ) -> Result<(), BilibiliError> {
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let trimmed = msg.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 40 {
            return Err(BilibiliError::Api {
                code: -400,
                message: "live danmaku message must be 1..=40 characters".into(),
            });
        }
        let rnd = unix_timestamp()?.to_string();
        let params = vec![
            ("bubble", "0".to_owned()),
            ("msg", trimmed.to_owned()),
            ("color", color.unwrap_or(16_777_215).to_string()),
            ("mode", mode.unwrap_or(1).to_string()),
            ("fontsize", "25".to_owned()),
            ("rnd", rnd),
            ("roomid", room_id.to_string()),
            ("csrf", csrf.clone()),
            ("csrf_token", csrf),
        ];
        let body = {
            let mut serializer = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in &params {
                serializer.append_pair(k, v);
            }
            serializer.finish()
        };
        let response: ApiResponse<Value> = self
            .client
            .post(self.live_url("/msg/send"))
            .header(REFERER, format!("https://live.bilibili.com/{room_id}"))
            .header(ORIGIN, "https://live.bilibili.com")
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        response.check_ok()
    }

    pub async fn report_heartbeat(
        &self,
        bvid: &str,
        aid: Option<u64>,
        cid: u64,
        played_time_sec: i64,
        ended: bool,
    ) -> Result<bool, BilibiliError> {
        let Some(csrf) = self.csrf_token() else {
            return Ok(false);
        };
        let played_time = if ended { -1 } else { played_time_sec.max(0) };
        let realtime = played_time_sec.max(0);
        let mut params = vec![
            ("cid", cid.to_string()),
            ("played_time", played_time.to_string()),
            ("realtime", realtime.to_string()),
            ("dt", "2".to_owned()),
            ("play_type", "0".to_owned()),
            ("csrf", csrf),
        ];
        let bvid_trimmed = bvid.trim();
        if let Some(av_digits) = parse_av_id(bvid_trimmed) {
            params.push(("aid", av_digits.to_owned()));
        } else {
            if !bvid_trimmed.is_empty() {
                params.push(("bvid", bvid_trimmed.to_owned()));
            }
            if let Some(aid) = aid.filter(|&v| v > 0) {
                params.push(("aid", aid.to_string()));
            }
        }
        let response: ApiResponse<Value> = self
            .post_form("/x/click-interface/web/heartbeat", &params)
            .await?;
        response.check_ok()?;
        if let Ok(mut cache) = self.player_v2_cache.lock() {
            let mut to_remove: Vec<(u64, bool)> = vec![(cid, true)];
            if !bvid_trimmed.is_empty() {
                for (key, (_, entry)) in &cache.entries {
                    if key.1
                        && !entry.subtitles.bvid.is_empty()
                        && entry.subtitles.bvid.eq_ignore_ascii_case(bvid_trimmed)
                        && !to_remove.contains(key)
                    {
                        to_remove.push(*key);
                    }
                }
            }
            for key in &to_remove {
                cache.entries.remove(key);
            }
            cache.order.retain(|key| !to_remove.contains(key));
        }
        Ok(true)
    }

    pub async fn relation_tags(&self) -> Result<Vec<RelationTag>, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<Vec<RawRelationTag>> = self
            .client
            .get(self.api_url("/x/relation/tags"))
            .header(REFERER, "https://space.bilibili.com/")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let raw_tags = response.data.unwrap_or_default();
        Ok(raw_tags
            .into_iter()
            .map(|raw| RelationTag {
                tag_id: raw.tagid,
                name: raw.name.trim().to_owned(),
                count: raw.count,
                tip: raw.tip.trim().to_owned(),
                is_special: raw.tagid == -10,
                is_default: raw.tagid == 0,
            })
            .collect())
    }

    pub async fn relation_tag_members(
        &self,
        tag_id: i64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceRelationsPage, BilibiliError> {
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let mid = self.resolve_self_mid().await?;
        let pn = page.max(1);
        let ps = page_size.clamp(1, 50);
        let response: ApiResponse<Vec<RawSpaceRelationUser>> = self
            .client
            .get(self.api_url("/x/relation/tag"))
            .header(REFERER, format!("https://space.bilibili.com/{mid}/fans/follow"))
            .query(&[
                ("mid", mid),
                ("tagid", tag_id.to_string()),
                ("pn", pn.to_string()),
                ("ps", ps.to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let raw_users = response.data.unwrap_or_default();
        let items: Vec<SpaceRelationUser> = raw_users
            .into_iter()
            .filter(|raw| !raw.mid.trim().is_empty() && raw.mid.trim() != "0")
            .map(|raw| SpaceRelationUser {
                mid: raw.mid,
                name: raw.uname,
                avatar_url: normalize_image_url(raw.face),
                sign: raw.sign.trim().to_owned(),
                // `/x/relation/tag` exclusively queries the authenticated user's own
                // following-group members and omits `attribute` on live responses.
                following: true,
                mutual: raw.attribute == 6,
                mtime: raw.mtime,
            })
            .collect();
        let has_more = items.len() >= ps as usize;
        let total = if has_more {
            0
        } else {
            u64::from(pn.saturating_sub(1)) * u64::from(ps) + items.len() as u64
        };
        Ok(SpaceRelationsPage {
            items,
            page: pn,
            total,
            has_more,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }

    pub async fn relation_user_tags(&self, fid: &str) -> Result<Vec<i64>, BilibiliError> {
        let fid = validate_numeric_mid(fid)?;
        if fid == "0" {
            return Err(BilibiliError::InvalidInput("无效的用户 mid".into()));
        }
        if self.session().is_none() {
            return Err(BilibiliError::NotAuthenticated);
        }
        let response: ApiResponse<Value> = self
            .client
            .get(self.api_url("/x/relation/tag/user"))
            .header(REFERER, format!("https://space.bilibili.com/{fid}"))
            .query(&[("fid", fid)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if response.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let mut ids: Vec<i64> = Vec::new();
        if let Some(Value::Object(map)) = response.data {
            for key in map.keys() {
                if let Ok(id) = key.trim().parse::<i64>()
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    pub async fn relation_set_user_tags(
        &self,
        fid: &str,
        tag_ids: &[i64],
    ) -> Result<Vec<i64>, BilibiliError> {
        let fid = validate_numeric_mid(fid)?;
        if fid == "0" {
            return Err(BilibiliError::InvalidInput("无效的用户 mid".into()));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let mut normalized: Vec<i64> = Vec::new();
        for &id in tag_ids {
            if !normalized.contains(&id) {
                normalized.push(id);
            }
        }
        if normalized.len() > 1 && normalized.contains(&0) {
            normalized.retain(|&id| id != 0);
        }
        if normalized.is_empty() {
            normalized.push(0);
        }
        let csv = normalized
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let params = vec![
            ("fids", fid.to_owned()),
            ("tagids", csv),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/relation/tags/addUsers",
                &params,
                Some(&format!("https://space.bilibili.com/{fid}")),
            )
            .await?;
        match response.code {
            0 => Ok(normalized),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    pub async fn relation_create_tag(&self, name: &str) -> Result<RelationTag, BilibiliError> {
        let trimmed = name.trim();
        let len = trimmed.chars().count();
        if len == 0 || len > 16 {
            return Err(BilibiliError::InvalidInput(
                "分组名称需为 1 至 16 个字符".into(),
            ));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("tag", trimmed.to_owned()), ("csrf", csrf)];
        let response: ApiResponse<RawRelationTagCreateData> = self
            .post_form_with_referer(
                "/x/relation/tag/create",
                &params,
                Some("https://space.bilibili.com/"),
            )
            .await?;
        if response.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if response.code != 0 {
            return Err(BilibiliError::Api {
                code: response.code,
                message: response.message,
            });
        }
        let data = response.data.unwrap_or_default();
        Ok(RelationTag {
            tag_id: data.tagid,
            name: trimmed.to_owned(),
            count: 0,
            tip: String::new(),
            is_special: false,
            is_default: false,
        })
    }

    pub async fn relation_rename_tag(
        &self,
        tag_id: i64,
        name: &str,
    ) -> Result<(), BilibiliError> {
        if tag_id <= 0 {
            return Err(BilibiliError::InvalidInput("系统分组不可重命名".into()));
        }
        let trimmed = name.trim();
        let len = trimmed.chars().count();
        if len == 0 || len > 16 {
            return Err(BilibiliError::InvalidInput(
                "分组名称需为 1 至 16 个字符".into(),
            ));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![
            ("tagid", tag_id.to_string()),
            ("name", trimmed.to_owned()),
            ("csrf", csrf),
        ];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/relation/tag/update",
                &params,
                Some("https://space.bilibili.com/"),
            )
            .await?;
        match response.code {
            0 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    pub async fn relation_delete_tag(&self, tag_id: i64) -> Result<(), BilibiliError> {
        if tag_id <= 0 {
            return Err(BilibiliError::InvalidInput("系统分组不可删除".into()));
        }
        let csrf = self.csrf_token().ok_or(BilibiliError::NotAuthenticated)?;
        let params = vec![("tagid", tag_id.to_string()), ("csrf", csrf)];
        let response: ApiResponse<Value> = self
            .post_form_with_referer(
                "/x/relation/tag/del",
                &params,
                Some("https://space.bilibili.com/"),
            )
            .await?;
        match response.code {
            0 => Ok(()),
            -101 => Err(BilibiliError::NotAuthenticated),
            code => Err(BilibiliError::Api {
                code,
                message: response.message,
            }),
        }
    }

    fn live_url(&self, path: &str) -> String {
        format!("{}{path}", self.live_origin.trim_end_matches('/'))
    }

    fn api_url(&self, path: &str) -> String {
        format!("{}{path}", self.api_origin.trim_end_matches('/'))
    }

    fn passport_url(&self, path: &str) -> String {
        format!("{}{path}", self.passport_origin.trim_end_matches('/'))
    }

    fn suggest_url(&self, path: &str) -> String {
        format!("{}{path}", self.suggest_origin.trim_end_matches('/'))
    }

    fn message_url(&self, path: &str) -> String {
        format!("{}{path}", self.message_origin.trim_end_matches('/'))
    }
}

#[derive(Clone, Debug)]
pub struct WbiSigner {
    mixin_key: String,
}

impl WbiSigner {
    pub fn new(image_key: &str, sub_key: &str) -> Self {
        let source = format!("{image_key}{sub_key}");
        let mixin_key = MIXIN_KEY_ORDER
            .iter()
            .filter_map(|index| source.as_bytes().get(*index).copied())
            .take(32)
            .map(char::from)
            .collect();
        Self { mixin_key }
    }

    pub fn sign_at(&self, params: &[(&str, &str)], timestamp: u64) -> String {
        let mut sorted = BTreeMap::new();
        for (key, value) in params {
            let sanitized = value.replace(['!', '\'', '(', ')', '*'], "");
            sorted.insert((*key).to_owned(), sanitized);
        }
        sorted.insert("wts".into(), timestamp.to_string());
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(sorted.iter())
            .finish();
        let mut digest = Md5::new();
        digest.update(format!("{query}{}", self.mixin_key));
        let signature: String = digest
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!("{query}&w_rid={signature}")
    }
}

fn parse_signed_query(query: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

fn unix_timestamp() -> Result<u64, BilibiliError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|_| BilibiliError::InvalidSystemTime)
}

fn yyyymmdd_from_unix_secs(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}{m:02}{d:02}")
}

fn key_from_url(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    let filename = url.path_segments()?.next_back()?;
    filename
        .split('.')
        .next()
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
}

pub fn decompress_danmaku(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        let trimmed = text.trim_start();
        if trimmed.starts_with("<?xml") || trimmed.starts_with("<i") {
            return text.to_owned();
        }
    }
    let mut output = Vec::new();
    if DeflateDecoder::new(bytes).read_to_end(&mut output).is_ok() && !output.is_empty() {
        return String::from_utf8_lossy(&output).into_owned();
    }
    output.clear();
    if ZlibDecoder::new(bytes).read_to_end(&mut output).is_ok() && !output.is_empty() {
        return String::from_utf8_lossy(&output).into_owned();
    }
    output.clear();
    if GzDecoder::new(bytes).read_to_end(&mut output).is_ok() && !output.is_empty() {
        return String::from_utf8_lossy(&output).into_owned();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn parse_danmaku_xml(cid: u64, xml: &str) -> Vec<DanmakuItem> {
    let mut items = Vec::new();
    let mut cursor = 0usize;
    let mut index = 0usize;
    while let Some(rel_start) = xml[cursor..].find("<d ") {
        let tag_start = cursor + rel_start;
        let Some(rel_gt) = xml[tag_start..].find('>') else {
            break;
        };
        let attrs = &xml[tag_start + 3..tag_start + rel_gt];
        let content_start = tag_start + rel_gt + 1;
        let Some(rel_end) = xml[content_start..].find("</d>") else {
            break;
        };
        let raw_text = &xml[content_start..content_start + rel_end];
        cursor = content_start + rel_end + 4;

        let Some(p_attr) = extract_xml_attr(attrs, "p") else {
            continue;
        };
        let text = decode_xml_entities(raw_text).trim().to_owned();
        if text.is_empty() {
            continue;
        }
        let parts: Vec<&str> = p_attr.split(',').collect();
        let time_secs = parts
            .first()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let time_ms = if time_secs.is_finite() && time_secs >= 0.0 {
            (time_secs * 1000.0).round() as u64
        } else {
            0
        };
        let mode = parts.get(1).and_then(|v| v.parse::<u8>().ok()).unwrap_or(1);
        let font_size = parts
            .get(2)
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(25);
        let color_num = parts
            .get(3)
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0x00FF_FFFF);
        let color = format!("#{:06x}", color_num & 0x00FF_FFFF);
        let timestamp = parts.get(4).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let id = parts
            .get(7)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{cid}-{index}"));
        index += 1;
        items.push(DanmakuItem {
            id,
            time_ms,
            mode,
            font_size,
            color,
            timestamp,
            text,
        });
    }
    items.sort_by_key(|item| (item.time_ms, item.timestamp));
    items.truncate(MAX_DANMAKU_ITEMS);
    items
}

fn extract_xml_attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let double_pat = format!("{name}=\"");
    if let Some(pos) = attrs.find(&double_pat) {
        let rest = &attrs[pos + double_pat.len()..];
        let end = rest.find('"')?;
        return Some(&rest[..end]);
    }
    let single_pat = format!("{name}='");
    if let Some(pos) = attrs.find(&single_pat) {
        let rest = &attrs[pos + single_pat.len()..];
        let end = rest.find('\'')?;
        return Some(&rest[..end]);
    }
    None
}

fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        rest = &rest[amp_idx + 1..];
        if let Some(semi_idx) = rest.find(';') {
            let entity = &rest[..semi_idx];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &rest[semi_idx + 1..];
                continue;
            }
        }
        out.push('&');
    }
    out.push_str(rest);
    out
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_u64_lenient<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value_to_u64(value).unwrap_or(0))
}

fn deserialize_u32_lenient<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value_to_u64(value)
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0))
}

fn deserialize_opt_u64_lenient<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value_to_u64(value))
}

fn deserialize_string_or_u64<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::String(s)) => s,
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    })
}

fn value_to_u64(value: Option<Value>) -> Option<u64> {
    match value? {
        Value::Number(num) => num
            .as_u64()
            .or_else(|| num.as_i64().and_then(|v| u64::try_from(v).ok()))
            .or_else(|| num.as_f64().filter(|v| *v >= 0.0).map(|v| v as u64)),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn value_to_bool(value: Option<Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => flag,
        Some(Value::Number(num)) => num.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true"),
        _ => false,
    }
}

fn extract_rcmd_reason(value: Option<Value>) -> Option<String> {
    match value? {
        Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        Value::Object(map) => map
            .get("content")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

#[derive(Deserialize)]
struct ApiResponse<T> {
    code: i64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    message: String,
    data: Option<T>,
}

impl<T> ApiResponse<T> {
    fn data(self) -> Result<T, BilibiliError> {
        if self.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if self.code != 0 {
            return Err(BilibiliError::Api {
                code: self.code,
                message: self.message,
            });
        }
        self.data.ok_or(BilibiliError::Api {
            code: -1,
            message: "response data is missing".into(),
        })
    }

    fn data_allow(self, allowed_codes: &[i64]) -> Result<T, BilibiliError> {
        if self.code != 0 && !allowed_codes.contains(&self.code) {
            return Err(BilibiliError::Api {
                code: self.code,
                message: self.message,
            });
        }
        self.data.ok_or(BilibiliError::Api {
            code: -1,
            message: "response data is missing".into(),
        })
    }

    fn check_ok(self) -> Result<(), BilibiliError> {
        if self.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if self.code != 0 {
            return Err(BilibiliError::Api {
                code: self.code,
                message: self.message,
            });
        }
        Ok(())
    }

    fn optional_data(self) -> Result<Option<T>, BilibiliError> {
        if self.code == -101 {
            return Err(BilibiliError::NotAuthenticated);
        }
        if self.code != 0 {
            return Err(BilibiliError::Api {
                code: self.code,
                message: self.message,
            });
        }
        Ok(self.data)
    }
}

#[derive(Deserialize)]
struct QrGenerateData {
    url: String,
    qrcode_key: String,
}

#[derive(Deserialize)]
struct QrPollData {
    code: i64,
    url: Option<String>,
}

#[derive(Default, Deserialize)]
struct SearchData {
    #[serde(rename = "numResults", default, deserialize_with = "deserialize_u64_lenient")]
    num_results: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    result: Vec<SearchVideo>,
    #[serde(default)]
    v_voucher: Option<String>,
}

#[derive(Deserialize)]
struct SearchVideo {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    author: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    mid: Option<u64>,
    #[serde(default)]
    upic: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    duration: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    play: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    video_review: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pubdate: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
}

#[derive(Deserialize)]
struct NavData {
    #[serde(default, rename = "isLogin")]
    is_login: bool,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    mid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    wbi_img: Option<WbiImage>,
}

#[derive(Deserialize)]
struct WbiImage {
    img_url: String,
    sub_url: String,
}

#[derive(Deserialize)]
struct ViewData {
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    desc: String,
    pic: String,
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pubdate: Option<u64>,
    stat: ViewStat,
    owner: ViewOwner,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pages: Vec<ViewPage>,
    #[serde(default)]
    ugc_season: Option<RawUgcSeason>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    redirect_url: String,
    #[serde(default)]
    is_upower_exclusive: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    staff: Vec<RawViewStaffMember>,
}

#[derive(Default, Deserialize)]
struct RawViewStaffMember {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    follower: u64,
}

#[derive(Deserialize)]
struct ViewStat {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    view: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    danmaku: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    reply: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    favorite: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    coin: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    share: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    like: u64,
}

#[derive(Deserialize)]
struct ViewOwner {
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    mid: Option<u64>,
    name: String,
    #[serde(default)]
    face: Option<String>,
}

#[derive(Deserialize)]
struct ViewPage {
    cid: u64,
    page: u32,
    part: String,
    duration: u64,
}

#[derive(Deserialize)]
struct PlayUrlData {
    #[serde(default)]
    quality: u32,
    dash: Option<DashData>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    durl: Vec<ProgressiveStream>,
}

#[derive(Deserialize)]
struct ProgressiveStream {
    url: String,
    #[serde(rename = "backup_url", default, deserialize_with = "deserialize_null_default")]
    backup_url: Vec<String>,
}

#[derive(Deserialize)]
struct DashData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    video: Vec<DashStream>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    audio: Vec<DashStream>,
    #[serde(default)]
    flac: Option<DashFlac>,
    // Intentionally do NOT ingest `dolby`: multi-channel E-AC-3/AC-3 breaks decode.ts stereo invariant.
}

#[derive(Deserialize)]
struct DashFlac {
    #[serde(default)]
    #[allow(dead_code)]
    display: bool,
    #[serde(default)]
    audio: Option<DashStream>,
}

#[derive(Deserialize)]
struct DashStream {
    #[serde(default)]
    id: u32,
    // Live Bilibili sends BOTH camelCase (`baseUrl`, `backupUrl`, `frameRate`, `mimeType`) AND
    // snake_case (`base_url`, `backup_url`, `frame_rate`, `mime_type`) keys in the SAME JSON
    // object. Separate fields avoid serde's "duplicate field" error while supporting either form.
    #[serde(rename = "baseUrl", default, deserialize_with = "deserialize_null_default")]
    base_url: String,
    #[serde(rename = "base_url", default, deserialize_with = "deserialize_null_default")]
    base_url_snake: String,
    #[serde(rename = "backupUrl", default, deserialize_with = "deserialize_null_default")]
    backup_url: Vec<String>,
    #[serde(rename = "backup_url", default, deserialize_with = "deserialize_null_default")]
    backup_url_snake: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    codecs: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    width: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    height: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    bandwidth: u64,
    #[serde(rename = "frameRate", default, deserialize_with = "deserialize_null_default")]
    frame_rate: String,
    #[serde(rename = "frame_rate", default, deserialize_with = "deserialize_null_default")]
    frame_rate_snake: String,
    #[serde(rename = "mimeType", default, deserialize_with = "deserialize_null_default")]
    mime_type: String,
    #[serde(rename = "mime_type", default, deserialize_with = "deserialize_null_default")]
    mime_type_snake: String,
}

impl DashStream {
    fn resolved_base_url(&self) -> &str {
        if !self.base_url.trim().is_empty() {
            &self.base_url
        } else {
            &self.base_url_snake
        }
    }
}

#[derive(Deserialize)]
struct RcmdFeedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    item: Vec<ArchiveItem>,
}

#[derive(Deserialize)]
struct PopularFeedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<ArchiveItem>,
    #[serde(default)]
    no_more: bool,
}

#[derive(Deserialize)]
struct RegionFeedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    archives: Vec<ArchiveItem>,
    #[serde(default)]
    page: Option<RegionPageInfo>,
}

#[derive(Deserialize)]
struct RegionPageInfo {
    #[serde(default)]
    size: u32,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
}

#[derive(Deserialize)]
struct RankingFeedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<ArchiveItem>,
}

#[derive(Deserialize)]
struct NewlistRankData {
    #[serde(rename = "numResults", default, deserialize_with = "deserialize_u64_lenient")]
    num_results: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    result: Vec<NewlistRankItem>,
}

#[derive(Deserialize)]
struct NewlistRankItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    id: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    author: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    mid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    play: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    video_review: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    senddate: Option<u64>,
}

impl From<NewlistRankItem> for VideoSummary {
    fn from(value: NewlistRankItem) -> Self {
        Self {
            bvid: value.bvid,
            title: strip_html(&value.title),
            creator: value.author,
            duration_ms: value.duration * 1_000,
            play_count: value.play,
            cover_url: normalize_image_url(value.pic),
            aid: value.id,
            author_id: value.mid.filter(|&mid| mid > 0).map(|mid| mid.to_string()),
            author_avatar: None,
            danmaku_count: value.video_review,
            pubdate: value.senddate,
            rcmd_reason: None,
            editorial_note: None,
        }
    }
}

#[derive(Deserialize)]
struct FingerSpiData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    b_3: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    b_4: String,
}

#[derive(Deserialize)]
struct WeeklySeriesListData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<WeeklySeriesEntry>,
}

#[derive(Deserialize)]
struct WeeklySeriesEntry {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    number: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    subject: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    name: String,
}

#[derive(Deserialize)]
struct WeeklySeriesOneData {
    #[serde(default)]
    config: Option<WeeklySeriesConfig>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<ArchiveItem>,
}

#[derive(Deserialize)]
struct WeeklySeriesConfig {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    label: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    subject: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RankingRegionData {
    List(Vec<RankingRegionItem>),
    Wrapped {
        #[serde(default, deserialize_with = "deserialize_null_default")]
        list: Vec<RankingRegionItem>,
    },
}

impl RankingRegionData {
    fn into_items(self) -> Vec<RankingRegionItem> {
        match self {
            Self::List(items) => items,
            Self::Wrapped { list } => list,
        }
    }
}

#[derive(Deserialize)]
struct RankingRegionItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    author: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    mid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default)]
    duration: Option<Value>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    play: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    video_review: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pubdate: Option<u64>,
}

impl From<RankingRegionItem> for VideoSummary {
    fn from(value: RankingRegionItem) -> Self {
        Self {
            bvid: value.bvid,
            title: strip_html(&value.title),
            creator: value.author,
            duration_ms: parse_duration_value_ms(value.duration.as_ref()),
            play_count: value.play,
            cover_url: normalize_image_url(value.pic),
            aid: value.aid,
            author_id: value.mid.filter(|&mid| mid > 0).map(|mid| mid.to_string()),
            author_avatar: None,
            danmaku_count: value.video_review,
            pubdate: value.pubdate,
            rcmd_reason: None,
            editorial_note: None,
        }
    }
}

#[derive(Deserialize)]
struct ArchiveItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    tid: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    id: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pubdate: Option<u64>,
    #[serde(default)]
    owner: Option<ArchiveOwner>,
    #[serde(default)]
    stat: Option<ArchiveStat>,
    #[serde(default)]
    rcmd_reason: Option<Value>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    achievement: String,
}

#[derive(Deserialize)]
struct ArchiveOwner {
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    mid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default)]
    face: Option<String>,
}

#[derive(Deserialize)]
struct ArchiveStat {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    view: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    danmaku: Option<u64>,
}

#[derive(Deserialize)]
struct HasCoinsData {
    #[serde(default)]
    multiply: u32,
}

#[derive(Deserialize)]
struct FavouredData {
    #[serde(default)]
    favoured: bool,
}

#[derive(Deserialize)]
struct RelationData {
    #[serde(default)]
    attribute: u32,
}

#[derive(Deserialize)]
struct CoinAddData {
    #[serde(default)]
    like: Option<bool>,
}

#[derive(Deserialize)]
struct TripleData {
    #[serde(default)]
    like: bool,
    #[serde(default)]
    coin: bool,
    #[serde(default)]
    fav: bool,
    #[serde(default)]
    multiply: Option<u32>,
}

#[derive(Deserialize)]
struct ReplyMainData {
    #[serde(default)]
    cursor: Option<ReplyCursor>,
    #[serde(default)]
    upper: Option<ReplyUpper>,
    #[serde(default)]
    top: Option<ReplyTop>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    top_replies: Vec<RawReply>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    replies: Vec<RawReply>,
}

#[derive(Deserialize)]
struct ReplyCursor {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    all_count: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    next: u64,
    #[serde(default)]
    is_end: bool,
    #[serde(default)]
    pagination_reply: Option<ReplyPagination>,
}

#[derive(Deserialize)]
struct ReplyPagination {
    #[serde(default)]
    next_offset: Option<String>,
}

#[derive(Deserialize)]
struct ReplyUpper {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
}

#[derive(Deserialize)]
struct ReplyTop {
    #[serde(default)]
    upper: Option<RawReply>,
}

#[derive(Deserialize)]
struct ReplySubData {
    #[serde(default)]
    page: Option<ReplySubPage>,
    #[serde(default)]
    upper: Option<ReplyUpper>,
    #[serde(default)]
    root: Option<RawReply>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    replies: Vec<RawReply>,
}

#[derive(Deserialize)]
struct ReplySubPage {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
}

#[derive(Deserialize)]
struct ReplyAddData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    rpid: u64,
    #[serde(default)]
    reply: Option<RawReply>,
}

#[derive(Deserialize)]
struct RawReply {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    rpid: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    root: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    parent: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    like: u64,
    #[serde(default)]
    action: i64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    rcount: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    ctime: u64,
    #[serde(default)]
    member: Option<RawReplyMember>,
    #[serde(default)]
    content: Option<RawReplyContent>,
    #[serde(default)]
    reply_control: Option<RawReplyControl>,
    #[serde(default)]
    up_action: Option<RawReplyUpAction>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    replies: Vec<RawReply>,
}

#[derive(Deserialize, Default)]
struct RawReplyUpAction {
    #[serde(default)]
    like: bool,
}

#[derive(Deserialize)]
struct RawReplyMember {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    avatar: String,
    #[serde(default)]
    level_info: Option<LevelInfo>,
}

#[derive(Deserialize)]
struct LevelInfo {
    #[serde(default)]
    current_level: u32,
}

#[derive(Deserialize)]
struct RawReplyContent {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    message: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    emote: HashMap<String, RawReplyEmote>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pictures: Vec<RawReplyPicture>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    members: Vec<RawReplyMentionMember>,
}

#[derive(Default, Deserialize)]
struct RawReplyMentionMember {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
}

#[derive(Deserialize)]
struct RawReplyEmote {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    text: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    url: String,
    #[serde(default)]
    meta: Option<RawReplyEmoteMeta>,
}

#[derive(Deserialize, Default)]
struct RawReplyEmoteMeta {
    #[serde(default)]
    size: u8,
}

#[derive(Deserialize, Default)]
struct RawVideoshotData {
    #[serde(default)]
    img_x_len: u32,
    #[serde(default)]
    img_y_len: u32,
    #[serde(default)]
    img_x_size: u32,
    #[serde(default)]
    img_y_size: u32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    image: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    index: Vec<u32>,
}

#[derive(Deserialize, Default)]
struct RawVideoTag {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    tag_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    tag_name: String,
}

#[derive(Deserialize)]
struct RawReplyPicture {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    img_src: String,
    #[serde(default, alias = "width", deserialize_with = "deserialize_u32_lenient")]
    img_width: u32,
    #[serde(
        default,
        alias = "height",
        deserialize_with = "deserialize_u32_lenient"
    )]
    img_height: u32,
}

#[derive(Deserialize)]
struct RawReplyControl {
    #[serde(default)]
    location: Option<String>,
}

#[derive(Deserialize)]
struct CardResponseData {
    card: CardDetail,
    #[serde(default)]
    space: Option<CardSpace>,
    #[serde(default)]
    following: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    archive_count: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    follower: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    like_num: u64,
}

#[derive(Deserialize)]
struct CardDetail {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    sign: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    fans: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    friend: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    attention: u64,
    #[serde(default)]
    level_info: Option<LevelInfo>,
}

#[derive(Deserialize)]
struct CardSpace {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    l_img: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    s_img: String,
}

#[derive(Deserialize)]
struct SpaceArcSearchData {
    #[serde(default)]
    list: Option<SpaceArcList>,
    #[serde(default)]
    page: Option<SpaceArcPage>,
}

#[derive(Deserialize)]
struct SpaceArcList {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    vlist: Vec<SpaceVideoItem>,
}

#[derive(Deserialize)]
struct SpaceArcPage {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
}

#[derive(Deserialize)]
struct SpaceVideoItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    author: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    mid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    length: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    play: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    video_review: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    created: Option<u64>,
}

#[derive(Deserialize)]
struct SearchSquareData {
    #[serde(default)]
    trending: Option<SearchTrending>,
}

#[derive(Deserialize)]
struct SearchTrending {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawHotSearchItem>,
}

#[derive(Deserialize)]
struct RawHotSearchItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    keyword: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    show_name: String,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    position: Option<u32>,
}

fn map_hot_search(data: SearchSquareData) -> Vec<HotSearchItem> {
    data.trending
        .map(|t| t.list)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .filter(|(_, item)| !item.keyword.trim().is_empty())
        .map(|(idx, item)| {
            let show_name = if item.show_name.trim().is_empty() {
                item.keyword.clone()
            } else {
                item.show_name
            };
            let icon = item
                .icon
                .filter(|url| !url.trim().is_empty())
                .map(normalize_image_url);
            HotSearchItem {
                keyword: item.keyword,
                show_name,
                icon,
                position: item.position.unwrap_or((idx + 1) as u32),
            }
        })
        .collect()
}

fn map_reply_main_page(oid: u64, reply_type: u32, data: ReplyMainData) -> CommentsPage {
    let upper_mid = data
        .upper
        .as_ref()
        .map(|upper| upper.mid.clone())
        .filter(|mid| !mid.is_empty());
    let pinned_raw = data
        .top
        .and_then(|top| top.upper)
        .or_else(|| data.top_replies.into_iter().next());
    let pinned = pinned_raw.map(|reply| map_raw_reply(reply, upper_mid.as_deref(), true));
    let items: Vec<CommentItem> = data
        .replies
        .into_iter()
        .map(|reply| map_raw_reply(reply, upper_mid.as_deref(), false))
        .collect();
    let cursor = data.cursor;
    let total = cursor.as_ref().map_or(items.len() as u64, |c| c.all_count);
    let next = cursor.as_ref().map_or(0, |c| c.next);
    let next_offset = cursor
        .as_ref()
        .and_then(|c| c.pagination_reply.as_ref())
        .and_then(|p| p.next_offset.as_ref())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let is_end = cursor
        .as_ref()
        .map(|c| c.is_end)
        .unwrap_or_else(|| items.is_empty());
    CommentsPage {
        aid: oid,
        oid_str: oid.to_string(),
        reply_type,
        total,
        next,
        next_offset,
        is_end,
        pinned,
        items,
    }
}

fn map_raw_reply(reply: RawReply, upper_mid: Option<&str>, is_pinned: bool) -> CommentItem {
    let (member_mid, member_name, member_avatar, member_level) = match reply.member {
        Some(member) => (
            member.mid,
            member.uname,
            normalize_image_url(member.avatar),
            member.level_info.map_or(0, |info| info.current_level),
        ),
        None => (String::new(), String::new(), String::new(), 0),
    };
    let is_up = upper_mid.is_some_and(|up| !up.is_empty() && up == member_mid);
    let (message, emotes, pictures, mentions) = match reply.content {
        Some(content) => {
            let mut emotes: Vec<CommentEmote> = content
                .emote
                .into_iter()
                .filter_map(|(key, emote)| {
                    let url = normalize_image_url(emote.url);
                    if url.is_empty() {
                        return None;
                    }
                    let text = if emote.text.is_empty() {
                        key
                    } else {
                        emote.text
                    };
                    let size = match emote.meta.map(|meta| meta.size) {
                        Some(2) => 2,
                        _ => 1,
                    };
                    Some(CommentEmote { text, url, size })
                })
                .collect();
            emotes.sort_by(|a, b| a.text.cmp(&b.text));
            let pictures: Vec<DynamicImage> = content
                .pictures
                .into_iter()
                .filter_map(|pic| {
                    let url = normalize_image_url(pic.img_src);
                    (!url.is_empty()).then(|| DynamicImage {
                        url,
                        width: pic.img_width,
                        height: pic.img_height,
                    })
                })
                .collect();
            let mut mentions = BTreeMap::new();
            for member in content.members {
                let uname = member.uname.trim();
                let mid = member.mid.trim();
                if !uname.is_empty()
                    && !mid.is_empty()
                    && mid != "0"
                    && mid.bytes().all(|b| b.is_ascii_digit())
                {
                    mentions
                        .entry(uname.to_owned())
                        .or_insert_with(|| mid.to_owned());
                }
            }
            (content.message, emotes, pictures, mentions)
        }
        None => (String::new(), Vec::new(), Vec::new(), BTreeMap::new()),
    };
    let location = reply
        .reply_control
        .and_then(|control| control.location)
        .map(|loc| loc.trim().to_owned())
        .filter(|loc| !loc.is_empty());
    let up_liked = reply.up_action.map(|action| action.like).unwrap_or(false);
    let replies_preview = reply
        .replies
        .into_iter()
        .map(|sub| map_raw_reply(sub, upper_mid, false))
        .collect();
    CommentItem {
        rpid: reply.rpid,
        root: reply.root,
        parent: reply.parent,
        member_mid,
        member_name,
        member_avatar,
        member_level,
        is_up,
        is_pinned,
        message,
        emotes,
        pictures,
        mentions,
        like_count: reply.like,
        liked: reply.action == 1,
        up_liked,
        reply_count: reply.rcount.max(reply.count),
        ctime: reply.ctime,
        location,
        replies_preview,
    }
}

impl From<DashStream> for MediaStream {
    fn from(value: DashStream) -> Self {
        let url = if !value.base_url.trim().is_empty() {
            value.base_url
        } else {
            value.base_url_snake
        };
        let backup_urls = if !value.backup_url.is_empty() {
            value.backup_url
        } else {
            value.backup_url_snake
        };
        let frame_rate = if !value.frame_rate.trim().is_empty() {
            value.frame_rate
        } else {
            value.frame_rate_snake
        };
        let mime_type = if !value.mime_type.trim().is_empty() {
            value.mime_type
        } else {
            value.mime_type_snake
        };
        Self {
            quality: value.id,
            url,
            backup_urls,
            codecs: value.codecs,
            width: value.width.min(u64::from(u32::MAX)) as u32,
            height: value.height.min(u64::from(u32::MAX)) as u32,
            bandwidth: value.bandwidth,
            frame_rate,
            mime_type,
        }
    }
}

impl From<SearchVideo> for VideoSummary {
    fn from(value: SearchVideo) -> Self {
        Self {
            bvid: value.bvid,
            title: strip_html(&value.title),
            creator: value.author,
            duration_ms: parse_duration_ms(&value.duration),
            play_count: value.play,
            cover_url: normalize_image_url(value.pic),
            aid: value.aid,
            author_id: value.mid.filter(|&mid| mid > 0).map(|mid| mid.to_string()),
            author_avatar: value
                .upic
                .filter(|url| !url.trim().is_empty())
                .map(normalize_image_url),
            danmaku_count: value.video_review,
            pubdate: value.pubdate,
            rcmd_reason: None,
            editorial_note: None,
        }
    }
}

impl From<ArchiveItem> for VideoSummary {
    fn from(value: ArchiveItem) -> Self {
        let (creator, author_id, author_avatar) = match value.owner {
            Some(owner) => (
                owner.name,
                owner.mid.filter(|&mid| mid > 0).map(|mid| mid.to_string()),
                owner
                    .face
                    .filter(|face| !face.trim().is_empty())
                    .map(normalize_image_url),
            ),
            None => (String::new(), None, None),
        };
        let (play_count, danmaku_count) = match value.stat {
            Some(stat) => (stat.view, stat.danmaku),
            None => (0, None),
        };
        Self {
            bvid: value.bvid,
            title: strip_html(&value.title),
            creator,
            duration_ms: value.duration * 1_000,
            play_count,
            cover_url: normalize_image_url(value.pic),
            aid: value.aid.or(value.id),
            author_id,
            author_avatar,
            danmaku_count,
            pubdate: value.pubdate,
            rcmd_reason: extract_rcmd_reason(value.rcmd_reason),
            editorial_note: {
                let note = strip_html(value.achievement.trim());
                (!note.is_empty()).then_some(note)
            },
        }
    }
}

impl From<SpaceVideoItem> for VideoSummary {
    fn from(value: SpaceVideoItem) -> Self {
        Self {
            bvid: value.bvid,
            title: strip_html(&value.title),
            creator: value.author,
            duration_ms: parse_duration_ms(&value.length),
            play_count: value.play,
            cover_url: normalize_image_url(value.pic),
            aid: value.aid,
            author_id: value.mid.filter(|&mid| mid > 0).map(|mid| mid.to_string()),
            author_avatar: None,
            danmaku_count: value.video_review,
            pubdate: value.created,
            rcmd_reason: None,
            editorial_note: None,
        }
    }
}

pub fn normalize_image_url(value: String) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else if let Some(path) = trimmed.strip_prefix("http://") {
        format!("https://{path}")
    } else {
        trimmed.to_owned()
    }
}

fn strip_html(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut inside_tag = false;
    for character in value.chars() {
        match character {
            '<' => inside_tag = true,
            '>' => inside_tag = false,
            _ if !inside_tag => result.push(character),
            _ => {}
        }
    }
    result
}

fn parse_av_id(video_id: &str) -> Option<&str> {
    let trimmed = video_id.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() > 2
        && bytes[0].eq_ignore_ascii_case(&b'a')
        && bytes[1].eq_ignore_ascii_case(&b'v')
        && bytes[2..].iter().all(u8::is_ascii_digit)
    {
        Some(&trimmed[2..])
    } else {
        None
    }
}

fn parse_duration_value_ms(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::Number(num)) => num
            .as_u64()
            .or_else(|| num.as_i64().and_then(|v| u64::try_from(v).ok()))
            .unwrap_or(0)
            .saturating_mul(1_000),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if let Ok(secs) = trimmed.parse::<u64>() {
                secs.saturating_mul(1_000)
            } else {
                parse_duration_ms(trimmed)
            }
        }
        _ => 0,
    }
}

fn parse_duration_ms(value: &str) -> u64 {
    let parts: Vec<u64> = value
        .split(':')
        .filter_map(|part| part.trim().parse().ok())
        .collect();
    let seconds = match parts.as_slice() {
        [minutes, seconds] => minutes * 60 + seconds,
        [hours, minutes, seconds] => hours * 3600 + minutes * 60 + seconds,
        _ => 0,
    };
    seconds * 1_000
}

#[derive(Default, Deserialize)]
struct SearchUsersData {
    #[serde(rename = "numResults", default, deserialize_with = "deserialize_u64_lenient")]
    num_results: u64,
    #[serde(rename = "numPages", default, deserialize_with = "deserialize_u64_lenient")]
    num_pages: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    result: Vec<SearchUserRaw>,
    #[serde(default)]
    v_voucher: Option<String>,
}

#[derive(Deserialize)]
struct SearchUserRaw {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    upic: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    usign: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    fans: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    videos: u64,
    #[serde(default)]
    level: u32,
    #[serde(default)]
    is_live: i32,
    #[serde(default)]
    official_verify: Option<OfficialVerifyRaw>,
    #[serde(default)]
    is_follow: Option<Value>,
    #[serde(default)]
    is_following: Option<Value>,
}

#[derive(Deserialize)]
struct OfficialVerifyRaw {
    #[serde(rename = "type", default)]
    verify_type: i32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    desc: String,
}

impl From<SearchUserRaw> for SearchUserItem {
    fn from(raw: SearchUserRaw) -> Self {
        let official_desc = raw
            .official_verify
            .filter(|verify| verify.verify_type >= 0 && !verify.desc.trim().is_empty())
            .map(|verify| verify.desc.trim().to_owned());
        Self {
            mid: raw.mid,
            name: strip_html(&raw.uname),
            avatar_url: normalize_image_url(raw.upic),
            sign: raw.usign,
            fans: raw.fans,
            videos: raw.videos,
            level: raw.level,
            official_desc,
            is_live: raw.is_live == 1,
            is_following: value_to_bool(raw.is_following.or(raw.is_follow)),
        }
    }
}

#[derive(Default, Deserialize)]
struct CloudFavFoldersData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<CloudFavFolderRaw>,
}

#[derive(Default, Deserialize)]
struct RawSpaceFavListData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    has_more: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<CloudFavFolderRaw>,
}

#[derive(Deserialize)]
struct CloudFavFolderRaw {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    fid: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    attr: u32,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    intro: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    media_count: u64,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    fav_state: i32,
}

#[derive(Default, Deserialize)]
struct CloudFavResourcesData {
    #[serde(default)]
    info: Option<CloudFavInfoRaw>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    medias: Vec<CloudFavMediaRaw>,
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    has_more: bool,
}

#[derive(Deserialize)]
struct CloudFavInfoRaw {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    intro: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    media_count: u64,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    fav_state: i32,
}

#[derive(Deserialize)]
struct CloudFavMediaRaw {
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    id: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bv_id: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default)]
    upper: Option<CloudFavUpperRaw>,
    #[serde(default)]
    cnt_info: Option<CloudFavCntInfoRaw>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pubtime: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    fav_time: Option<u64>,
    #[serde(default)]
    attr: i32,
}

#[derive(Deserialize)]
struct CloudFavUpperRaw {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default)]
    face: Option<String>,
}

#[derive(Deserialize)]
struct CloudFavCntInfoRaw {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    play: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    danmaku: Option<u64>,
}

impl From<CloudFavMediaRaw> for CloudFavoriteVideo {
    fn from(raw: CloudFavMediaRaw) -> Self {
        let bvid = if !raw.bvid.trim().is_empty() {
            raw.bvid
        } else {
            raw.bv_id
        };
        let invalid =
            raw.attr != 0 || raw.title.trim() == "已失效视频" || bvid.trim().is_empty();
        let (creator, author_id, author_avatar) = match raw.upper {
            Some(upper) => (
                upper.name,
                (!upper.mid.trim().is_empty() && upper.mid.trim() != "0").then_some(upper.mid),
                upper
                    .face
                    .map(normalize_image_url)
                    .filter(|url| !url.is_empty()),
            ),
            None => (String::new(), None, None),
        };
        let (play_count, danmaku_count) = match raw.cnt_info {
            Some(cnt) => (cnt.play, cnt.danmaku),
            None => (0, None),
        };
        Self {
            summary: VideoSummary {
                bvid,
                title: raw.title,
                creator,
                duration_ms: raw.duration * 1_000,
                play_count,
                cover_url: normalize_image_url(raw.cover),
                aid: raw.id,
                author_id,
                author_avatar,
                danmaku_count,
                pubdate: raw.pubtime,
                rcmd_reason: None,
                editorial_note: None,
            },
            invalid,
            fav_time: raw.fav_time,
        }
    }
}

#[derive(Default, Deserialize)]
struct CloudFavDealData {
    #[serde(default)]
    prompt: bool,
}

#[derive(Default, Deserialize)]
struct DanmakuPostData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    dmid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    dmid_str: String,
}

pub fn normalize_subtitle_fetch_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

fn subtitle_host_matches(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub fn is_allowed_subtitle_url(url: &reqwest::Url, test_origin: Option<&reqwest::Url>) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if let Some(origin) = test_origin
        && url.scheme() == origin.scheme()
        && url.host_str() == origin.host_str()
        && url.port_or_known_default() == origin.port_or_known_default()
    {
        return true;
    }
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    subtitle_host_matches(&lower, "hdslb.com")
        || subtitle_host_matches(&lower, "bilibili.com")
        || subtitle_host_matches(&lower, "bilivideo.com")
}

fn parse_subtitle_cues(raw_cues: Vec<RawSubtitleCue>) -> Vec<SubtitleCue> {
    let mut cues: Vec<(u64, u64, String)> = raw_cues
        .into_iter()
        .filter_map(|raw| {
            let text = raw.content.trim().to_owned();
            if text.is_empty() {
                return None;
            }
            let from_secs = if raw.from.is_finite() && raw.from >= 0.0 {
                raw.from
            } else {
                0.0
            };
            let to_secs = if raw.to.is_finite() && raw.to >= from_secs {
                raw.to
            } else {
                from_secs
            };
            let from_ms = (from_secs * 1_000.0).round() as u64;
            let to_ms = (to_secs * 1_000.0).round() as u64;
            Some((from_ms, to_ms, text))
        })
        .collect();
    cues.sort_by_key(|(from_ms, to_ms, _)| (*from_ms, *to_ms));
    cues.into_iter()
        .enumerate()
        .map(|(index, (from_ms, to_ms, text))| SubtitleCue {
            index,
            from_ms,
            to_ms,
            text,
        })
        .collect()
}

#[derive(Default, Deserialize)]
struct PlayerV2Data {
    #[serde(default)]
    need_login_subtitle: bool,
    #[serde(default)]
    subtitle: Option<PlayerV2Subtitle>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    view_points: Vec<RawViewPoint>,
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    last_play_time: i64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    last_play_cid: u64,
}

#[derive(Default, Deserialize)]
struct RawViewPoint {
    #[serde(default, rename = "type", deserialize_with = "deserialize_i32_lenient")]
    kind: i32,
    #[serde(default, deserialize_with = "deserialize_f64_lenient")]
    from: f64,
    #[serde(default, deserialize_with = "deserialize_f64_lenient")]
    to: f64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    content: String,
    #[serde(default, rename = "imgUrl", deserialize_with = "deserialize_null_default")]
    img_url: String,
    #[serde(default, rename = "img_url", deserialize_with = "deserialize_null_default")]
    img_url_snake: String,
}

#[derive(Default, Deserialize)]
struct PlayerV2Subtitle {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    subtitles: Vec<RawSubtitleTrack>,
}

#[derive(Deserialize)]
struct RawSubtitleTrack {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    id_str: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    lan: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    lan_doc: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    subtitle_url: String,
    #[serde(default)]
    ai_type: i32,
    #[serde(default)]
    ai_status: i32,
}

#[derive(Default, Deserialize)]
struct RawSubtitleBody {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    body: Vec<RawSubtitleCue>,
}

#[derive(Deserialize)]
struct RawSubtitleCue {
    #[serde(default)]
    from: f64,
    #[serde(default)]
    to: f64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    content: String,
}

pub fn parse_cn_count(raw: &str) -> u64 {
    let trimmed = raw.trim().replace(',', "");
    if trimmed.is_empty() || trimmed == "-" || trimmed == "--" {
        return 0;
    }
    if let Some(prefix) = trimmed.strip_suffix('亿') {
        return prefix
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| (v * 100_000_000.0).round() as u64)
            .unwrap_or(0);
    }
    if let Some(prefix) = trimmed.strip_suffix('万') {
        return prefix
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| (v * 10_000.0).round() as u64)
            .unwrap_or(0);
    }
    trimmed.parse::<u64>().unwrap_or_else(|_| {
        trimmed
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| v.round() as u64)
            .unwrap_or(0)
    })
}

fn compute_watch_progress(progress_secs: i64, duration_ms: u64) -> (u64, u8, bool) {
    if progress_secs < 0 {
        return (duration_ms, 100, true);
    }
    if progress_secs == 0 {
        return (0, 0, false);
    }
    let raw_ms = (progress_secs as u64).saturating_mul(1_000);
    let progress_ms = if duration_ms > 0 {
        raw_ms.min(duration_ms)
    } else {
        raw_ms
    };
    let progress_percent = if duration_ms > 0 {
        ((progress_ms.saturating_mul(100)) / duration_ms).min(100) as u8
    } else {
        0
    };
    let watched = progress_percent >= 95;
    (progress_ms, progress_percent, watched)
}

fn deserialize_i64_lenient<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(num)) => num
            .as_i64()
            .or_else(|| num.as_u64().and_then(|v| i64::try_from(v).ok()))
            .or_else(|| num.as_f64().map(|v| v as i64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    })
}

fn deserialize_f64_lenient<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(num)) => num.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    })
}

fn deserialize_i32_lenient<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(num)) => num
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<i32>().unwrap_or(0),
        _ => 0,
    })
}

#[derive(Deserialize)]
struct RawUgcSeason {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default)]
    cover: Option<String>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    ep_count: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    sections: Vec<RawSeasonSection>,
}

#[derive(Deserialize)]
struct RawSeasonSection {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    episodes: Vec<RawSeasonEpisode>,
}

#[derive(Deserialize)]
struct RawSeasonEpisode {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    aid: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    cid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default)]
    arc: Option<RawSeasonEpisodeArc>,
    #[serde(default)]
    page: Option<RawSeasonEpisodePage>,
}

#[derive(Deserialize)]
struct RawSeasonEpisodeArc {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
}

#[derive(Deserialize)]
struct RawSeasonEpisodePage {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    cid: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
}

fn map_ugc_season(raw: RawUgcSeason) -> Option<VideoSeason> {
    let sections: Vec<VideoSeasonSection> = raw
        .sections
        .into_iter()
        .filter_map(|section| {
            let episodes: Vec<VideoSeasonEpisode> = section
                .episodes
                .into_iter()
                .filter(|ep| !ep.bvid.trim().is_empty())
                .map(|ep| {
                    let page_cid = ep.page.as_ref().map_or(0, |p| p.cid);
                    let page_dur = ep.page.as_ref().map_or(0, |p| p.duration);
                    let (arc_pic, arc_dur) = match ep.arc {
                        Some(arc) => (normalize_image_url(arc.pic), arc.duration),
                        None => (String::new(), 0),
                    };
                    let cid = if ep.cid > 0 { ep.cid } else { page_cid };
                    let duration_ms = arc_dur.max(page_dur).saturating_mul(1_000);
                    VideoSeasonEpisode {
                        ep_id: ep.id,
                        aid: ep.aid,
                        bvid: ep.bvid,
                        cid,
                        title: ep.title,
                        duration_ms,
                        cover_url: arc_pic,
                        badge: None,
                        is_pgc: false,
                    }
                })
                .collect();
            (!episodes.is_empty()).then_some(VideoSeasonSection {
                section_id: section.id,
                title: section.title,
                episodes,
            })
        })
        .collect();
    if sections.is_empty() {
        return None;
    }
    let total_eps: u64 = sections.iter().map(|s| s.episodes.len() as u64).sum();
    let ep_count = if raw.ep_count > 0 {
        raw.ep_count
    } else {
        total_eps
    };
    let cover_url = raw
        .cover
        .map(normalize_image_url)
        .filter(|url| !url.is_empty());
    Some(VideoSeason {
        season_id: raw.id,
        title: raw.title,
        cover_url,
        ep_count,
        sections,
    })
}

#[derive(Default, Deserialize)]
struct DynamicFeedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    items: Vec<RawDynamicItem>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    offset: String,
    #[serde(default)]
    has_more: bool,
}

#[derive(Default, Deserialize)]
struct RawDynamicBasic {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    comment_id_str: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    comment_type: u64,
}

#[derive(Deserialize)]
struct RawDynamicItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    id_str: String,
    #[serde(rename = "type", default, deserialize_with = "deserialize_null_default")]
    dyn_type: String,
    #[serde(default)]
    basic: Option<RawDynamicBasic>,
    #[serde(default)]
    modules: Option<RawDynamicModules>,
    #[serde(default)]
    orig: Option<Box<RawDynamicItem>>,
}

#[derive(Default, Deserialize)]
struct RawDynamicModules {
    #[serde(default)]
    module_author: Option<RawDynamicAuthor>,
    #[serde(default)]
    module_dynamic: Option<RawDynamicBody>,
    #[serde(default)]
    module_stat: Option<RawDynamicStat>,
}

#[derive(Default, Deserialize)]
struct RawDynamicAuthor {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    pub_ts: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub_time: String,
    #[serde(default)]
    following: Option<bool>,
}

#[derive(Default, Deserialize)]
struct RawDynamicStat {
    #[serde(default)]
    forward: Option<RawDynamicStatCount>,
    #[serde(default)]
    comment: Option<RawDynamicStatCount>,
    #[serde(default)]
    like: Option<RawDynamicStatLike>,
}

#[derive(Default, Deserialize)]
struct RawDynamicStatCount {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
}

#[derive(Default, Deserialize)]
struct RawDynamicStatLike {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
    #[serde(default)]
    status: bool,
}

#[derive(Default, Deserialize)]
struct RawDynamicBody {
    #[serde(default)]
    desc: Option<RawDynamicDesc>,
    #[serde(default)]
    major: Option<RawDynamicMajor>,
}

#[derive(Default, Deserialize)]
struct RawDynamicDesc {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    text: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    rich_text_nodes: Vec<RawRichTextNode>,
}

#[derive(Default, Deserialize)]
struct RawRichTextNode {
    #[serde(default)]
    emoji: Option<RawDynamicEmoji>,
}

#[derive(Default, Deserialize)]
struct RawDynamicEmoji {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    text: String,
    #[serde(default, alias = "url", deserialize_with = "deserialize_null_default")]
    icon_url: String,
    #[serde(default)]
    size: u8,
}

#[derive(Default, Deserialize)]
struct RawDynamicMajor {
    #[serde(rename = "type", default, deserialize_with = "deserialize_string_or_u64")]
    major_type: String,
    #[serde(default)]
    archive: Option<RawDynamicArchive>,
    #[serde(default)]
    draw: Option<RawDynamicDraw>,
    #[serde(default)]
    opus: Option<RawDynamicOpus>,
    #[serde(default)]
    live_rcmd: Option<RawDynamicLiveRcmd>,
    #[serde(default)]
    pgc: Option<RawDynamicPgc>,
    #[serde(default)]
    none: Option<RawDynamicNone>,
}

#[derive(Default, Deserialize)]
struct RawDynamicLiveRcmd {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    content: String,
}

#[derive(Default, Deserialize)]
struct RawLiveRcmdPayload {
    #[serde(default)]
    live_play_info: Option<RawLiveRcmdPlayInfo>,
}

#[derive(Default, Deserialize)]
struct RawLiveRcmdPlayInfo {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    room_id: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    area_name: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    live_status: i32,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    online: u64,
    #[serde(default)]
    watched_show: Option<RawLiveWatchedShow>,
}

#[derive(Default, Deserialize)]
struct RawLiveWatchedShow {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    text_large: String,
}

#[derive(Default, Deserialize)]
struct RawDynamicPgc {
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    epid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    season_id: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    cover: String,
    #[serde(default)]
    badge: Option<RawDynamicPgcBadge>,
    #[serde(default)]
    stat: Option<RawDynamicArchiveStat>,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    duration_text: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    jump_url: String,
}

#[derive(Default, Deserialize)]
struct RawDynamicPgcBadge {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    text: String,
}

#[derive(Default, Deserialize)]
struct RawDynamicDraw {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    items: Vec<RawDynamicDrawItem>,
}

#[derive(Default, Deserialize)]
struct RawDynamicDrawItem {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    src: String,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    width: u32,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    height: u32,
}

#[derive(Default, Deserialize)]
struct RawDynamicOpus {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    fold_action: String,
    #[serde(default)]
    summary: Option<RawDynamicDesc>,
    #[serde(default)]
    content: Option<RawOpusContentModule>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pics: Vec<RawDynamicOpusPic>,
}

#[derive(Default, Deserialize)]
struct RawDynamicOpusPic {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    url: String,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    width: u32,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    height: u32,
}

#[derive(Default, Deserialize)]
struct RawDynamicDetailData {
    #[serde(default)]
    item: Option<RawDynamicItem>,
}

#[derive(Default, Deserialize)]
struct RawOpusDetailData {
    #[serde(default)]
    item: Option<RawOpusDetailItem>,
}

#[derive(Default, Deserialize)]
struct RawOpusDetailItem {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    id_str: String,
    #[serde(default)]
    basic: Option<RawDynamicBasic>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    modules: Vec<RawOpusModule>,
}

#[derive(Default, Deserialize)]
struct RawOpusModule {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    module_type: String,
    #[serde(default)]
    module_top: Option<RawOpusTopModule>,
    #[serde(default)]
    module_title: Option<RawOpusTitleModule>,
    #[serde(default)]
    module_author: Option<RawOpusAuthorModule>,
    #[serde(default)]
    module_content: Option<RawOpusContentModule>,
    #[serde(default)]
    module_stat: Option<RawDynamicStat>,
}

#[derive(Default, Deserialize)]
struct RawOpusTopModule {
    #[serde(default)]
    display: Option<RawOpusTopDisplay>,
}

#[derive(Default, Deserialize)]
struct RawOpusTopDisplay {
    #[serde(default)]
    album: Option<RawOpusTopAlbum>,
}

#[derive(Default, Deserialize)]
struct RawOpusTopAlbum {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pics: Vec<RawOpusParaPicItem>,
}

#[derive(Default, Deserialize)]
struct RawOpusTitleModule {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    text: String,
}

#[derive(Default, Deserialize)]
struct RawOpusAuthorModule {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    pub_time: String,
    #[serde(default)]
    following: Option<bool>,
}

#[derive(Default, Deserialize)]
struct RawOpusContentModule {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    paragraphs: Vec<RawOpusParagraph>,
}

#[derive(Default, Deserialize)]
struct RawOpusParagraph {
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    para_type: i32,
    #[serde(default)]
    text: Option<RawOpusText>,
    #[serde(default)]
    pic: Option<RawOpusPicPara>,
    #[serde(default)]
    list: Option<RawOpusListPara>,
    #[serde(default)]
    code: Option<RawOpusCodePara>,
    #[serde(default)]
    heading: Option<RawOpusHeadingPara>,
}

#[derive(Default, Deserialize)]
struct RawOpusHeadingPara {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    nodes: Vec<RawOpusTextNode>,
}

#[derive(Default, Deserialize)]
struct RawOpusText {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    nodes: Vec<RawOpusTextNode>,
}

#[derive(Default, Deserialize)]
struct RawOpusTextNode {
    #[serde(default, alias = "type", deserialize_with = "deserialize_string_or_u64")]
    node_type: String,
    #[serde(default)]
    word: Option<RawOpusWordNode>,
    #[serde(default)]
    rich: Option<RawOpusRichNode>,
    #[serde(default)]
    emoji: Option<RawDynamicEmoji>,
    #[serde(default)]
    formula: Option<RawOpusFormulaNode>,
}

#[derive(Default, Deserialize)]
struct RawOpusWordNode {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    words: String,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    font_size: u32,
}

#[derive(Default, Deserialize)]
struct RawOpusRichNode {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    text: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    orig_text: String,
    #[serde(default)]
    emoji: Option<RawDynamicEmoji>,
}

#[derive(Default, Deserialize)]
struct RawOpusFormulaNode {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    latex_content: String,
}

#[derive(Default, Deserialize)]
struct RawOpusPicPara {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pics: Vec<RawOpusParaPicItem>,
}

#[derive(Default, Deserialize)]
struct RawOpusParaPicItem {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    url: String,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    width: u32,
    #[serde(default, deserialize_with = "deserialize_u32_lenient")]
    height: u32,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    alt: String,
}

#[derive(Default, Deserialize)]
struct RawOpusListPara {
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    style: i32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    items: Vec<RawOpusListItem>,
}

#[derive(Default, Deserialize)]
struct RawOpusListItem {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    nodes: Vec<RawOpusTextNode>,
}

#[derive(Default, Deserialize)]
struct RawOpusCodePara {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    lang: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    content: String,
}

#[derive(Default, Deserialize)]
struct RawDynamicNone {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    tips: String,
}

#[derive(Deserialize)]
struct RawDynamicArchive {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    duration_text: String,
    #[serde(default)]
    stat: Option<RawDynamicArchiveStat>,
}

#[derive(Default, Deserialize)]
struct RawDynamicArchiveStat {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    play: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    danmaku: String,
}

fn map_dynamic_video_item(raw: RawDynamicItem) -> Option<FollowingVideoItem> {
    let modules = raw.modules?;
    let archive = modules.module_dynamic?.major?.archive?;
    if archive.bvid.trim().is_empty() {
        return None;
    }
    let author = modules.module_author.unwrap_or_default();
    let stat = archive.stat.unwrap_or_default();
    let author_id = (!author.mid.trim().is_empty() && author.mid.trim() != "0")
        .then_some(author.mid);
    let author_avatar = {
        let normalized = normalize_image_url(author.face);
        (!normalized.is_empty()).then_some(normalized)
    };
    let pub_ts = author.pub_ts;
    let summary = VideoSummary {
        bvid: archive.bvid,
        title: strip_html(&archive.title),
        creator: author.name,
        duration_ms: parse_duration_ms(&archive.duration_text),
        play_count: parse_cn_count(&stat.play),
        cover_url: normalize_image_url(archive.cover),
        aid: archive.aid.filter(|&value| value > 0),
        author_id,
        author_avatar,
        danmaku_count: Some(parse_cn_count(&stat.danmaku)),
        pubdate: (pub_ts > 0).then_some(pub_ts),
        rcmd_reason: None,
        editorial_note: None,
    };
    Some(FollowingVideoItem {
        summary,
        dynamic_id: raw.id_str,
        pub_ts,
        pub_time_label: author.pub_time,
    })
}

#[derive(Default, Deserialize)]
struct DynamicPortalData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    up_list: Vec<RawPortalUp>,
    #[serde(default)]
    live_users: Option<RawPortalLiveUsers>,
}

#[derive(Default, Deserialize)]
struct RawPortalLiveUsers {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    items: Vec<RawPortalLiveUser>,
}

#[derive(Default, Deserialize)]
struct RawPortalLiveUser {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    room_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    jump_url: String,
}

#[derive(Deserialize)]
struct RawPortalUp {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default)]
    has_update: bool,
}

#[derive(Default, Deserialize)]
struct ToViewData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawToViewItem>,
}

#[derive(Deserialize)]
struct RawToViewItem {
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    aid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    cid: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pubdate: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    add_at: u64,
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    progress: i64,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    state: i32,
    #[serde(default)]
    owner: Option<ArchiveOwner>,
    #[serde(default)]
    stat: Option<ArchiveStat>,
}

fn map_toview_item(raw: RawToViewItem) -> WatchLaterItem {
    let duration_ms = raw.duration.saturating_mul(1_000);
    let (progress_ms, progress_percent, watched) =
        compute_watch_progress(raw.progress, duration_ms);
    let invalid = raw.state < 0 || raw.bvid.trim().is_empty();
    let (creator, author_id, author_avatar) = match raw.owner {
        Some(owner) => (
            owner.name,
            owner.mid.filter(|&mid| mid > 0).map(|mid| mid.to_string()),
            owner
                .face
                .map(normalize_image_url)
                .filter(|url| !url.is_empty()),
        ),
        None => (String::new(), None, None),
    };
    let (play_count, danmaku_count) = match raw.stat {
        Some(stat) => (stat.view, stat.danmaku),
        None => (0, None),
    };
    let part_id = raw.cid.filter(|&cid| cid > 0).map(|cid| cid.to_string());
    let summary = VideoSummary {
        bvid: raw.bvid,
        title: raw.title,
        creator,
        duration_ms,
        play_count,
        cover_url: normalize_image_url(raw.pic),
        aid: raw.aid.filter(|&value| value > 0),
        author_id,
        author_avatar,
        danmaku_count,
        pubdate: raw.pubdate,
        rcmd_reason: None,
        editorial_note: None,
    };
    WatchLaterItem {
        summary,
        part_id,
        progress_ms,
        progress_percent,
        watched,
        add_at: raw.add_at,
        invalid,
    }
}

#[derive(Default, Deserialize)]
struct CloudHistoryData {
    #[serde(default)]
    cursor: Option<RawCloudHistoryCursor>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawCloudHistoryItem>,
}

#[derive(Default, Deserialize)]
struct RawCloudHistoryCursor {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    max: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    view_at: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    business: String,
}

#[derive(Default, Deserialize)]
struct RawCloudHistorySearchData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawCloudHistoryItem>,
    #[serde(default, deserialize_with = "deserialize_opt_bool_lenient")]
    has_more: Option<bool>,
    #[serde(default)]
    page: Option<RawCloudHistorySearchPageMeta>,
}

#[derive(Default, Deserialize)]
struct RawCloudHistorySearchPageMeta {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    ps: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
}

#[derive(Deserialize)]
struct RawCloudHistoryItem {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_opt_string_vec_lenient")]
    covers: Vec<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    author_name: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    author_mid: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    progress: i64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    view_at: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    badge: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    show_title: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    live_status: i32,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    kid: String,
    #[serde(default)]
    history: Option<RawCloudHistoryMeta>,
}

#[derive(Default, Deserialize)]
struct RawCloudHistoryMeta {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    oid: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    epid: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    cid: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    business: String,
}

fn format_history_kid(biz: &str, raw_kid: &str, fallback_id: u64) -> String {
    let trimmed = raw_kid.trim();
    let prefix = format!("{biz}_");
    if let Some(rest) = trimmed.strip_prefix(&prefix)
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return trimmed.to_owned();
    }
    if !trimmed.is_empty()
        && trimmed != "0"
        && trimmed.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("{prefix}{trimmed}");
    }
    format!("{prefix}{fallback_id}")
}

fn map_cloud_history_item(raw: RawCloudHistoryItem, clean_html: bool) -> Option<CloudHistoryItem> {
    let meta = raw.history?;
    let biz = if meta.business.trim().is_empty() {
        "archive"
    } else {
        meta.business.trim()
    };
    let title = if clean_html {
        clean_search_html(&raw.title)
    } else {
        raw.title.trim().to_owned()
    };
    let cover_url = non_empty_trimmed(&raw.cover)
        .or_else(|| {
            raw.covers
                .iter()
                .filter_map(|c| c.as_deref())
                .find_map(non_empty_trimmed)
        })
        .map(normalize_image_url)
        .unwrap_or_default();
    let author_id = (!raw.author_mid.trim().is_empty() && raw.author_mid.trim() != "0")
        .then_some(raw.author_mid);

    match biz {
        "archive" => {
            let bvid_trimmed = meta.bvid.trim();
            if bvid_trimmed.is_empty() && meta.oid == 0 {
                return None;
            }
            let video_id = if !bvid_trimmed.is_empty() {
                bvid_trimmed.to_owned()
            } else {
                format!("av{}", meta.oid)
            };
            let kid = format_history_kid("archive", &raw.kid, meta.oid);
            let duration_ms = raw.duration.saturating_mul(1_000);
            let (position_ms, progress_percent, finished) =
                compute_watch_progress(raw.progress, duration_ms);
            let part_id = (meta.cid > 0).then(|| meta.cid.to_string());
            Some(CloudHistoryItem {
                video_id,
                aid: meta.oid,
                business: "archive".into(),
                kid,
                part_id,
                title,
                author_name: raw.author_name,
                author_id,
                cover_url,
                duration_ms,
                position_ms,
                progress_percent,
                finished,
                watched_at: raw.view_at,
                ep_id: None,
                season_id: None,
                room_id: None,
                live_status: None,
                badge: non_empty_trimmed(&raw.badge),
                show_title: non_empty_trimmed(&raw.show_title),
            })
        }
        "pgc" => {
            let ep_id = (meta.epid > 0).then_some(meta.epid);
            let season_id = (meta.oid > 0).then_some(meta.oid);
            let video_id = ep_id
                .map(|id| format!("ep{id}"))
                .or_else(|| season_id.map(|id| format!("ss{id}")))?;
            let kid = format_history_kid("pgc", &raw.kid, meta.oid);
            let duration_ms = raw.duration.saturating_mul(1_000);
            let (position_ms, progress_percent, finished) =
                compute_watch_progress(raw.progress, duration_ms);
            let part_id = (meta.cid > 0).then(|| meta.cid.to_string());
            Some(CloudHistoryItem {
                video_id,
                aid: meta.oid,
                business: "pgc".into(),
                kid,
                part_id,
                title,
                author_name: raw.author_name,
                author_id,
                cover_url,
                duration_ms,
                position_ms,
                progress_percent,
                finished,
                watched_at: raw.view_at,
                ep_id,
                season_id,
                room_id: None,
                live_status: None,
                badge: non_empty_trimmed(&raw.badge).or_else(|| Some("番剧".into())),
                show_title: non_empty_trimmed(&raw.show_title),
            })
        }
        "live" => {
            let room_id = (meta.oid > 0).then_some(meta.oid)?;
            let kid = format_history_kid("live", &raw.kid, room_id);
            let live_status = if raw.live_status == 1 { 1 } else { 0 };
            let badge = non_empty_trimmed(&raw.badge).or_else(|| {
                Some(if live_status == 1 {
                    "直播中".into()
                } else {
                    "未开播".into()
                })
            });
            Some(CloudHistoryItem {
                video_id: format!("live_{room_id}"),
                aid: 0,
                business: "live".into(),
                kid,
                part_id: None,
                title,
                author_name: raw.author_name,
                author_id,
                cover_url,
                duration_ms: 0,
                position_ms: 0,
                progress_percent: 0,
                finished: false,
                watched_at: raw.view_at,
                ep_id: None,
                season_id: None,
                room_id: Some(room_id),
                live_status: Some(live_status),
                badge,
                show_title: None,
            })
        }
        _ => None,
    }
}

fn detect_view_playback_hint(redirect_url: &str, is_upower_exclusive: bool) -> Option<&'static str> {
    let lower = redirect_url.trim().to_ascii_lowercase();
    if lower.contains("/cheese/play/") {
        return Some("PLAYBACK_CHEESE_UNSUPPORTED");
    }
    if is_upower_exclusive {
        return Some("PLAYBACK_VIP_OR_CHARGING_REQUIRED");
    }
    None
}

fn map_playback_api_error(code: i64, message: String, hint: Option<&'static str>) -> BilibiliError {
    if code == -101 {
        return BilibiliError::NotAuthenticated;
    }
    let trimmed = message.trim();
    if let Some(prefix) = hint
        && matches!(code, -404 | -10403 | 62002 | 62004 | 87007 | 87008 | -10400 | 10002)
    {
        return BilibiliError::Api {
            code,
            message: if trimmed.is_empty() {
                prefix.to_owned()
            } else {
                format!("{prefix}: {trimmed}")
            },
        };
    }
    let prefix = if code == -10403 {
        Some("PLAYBACK_REGION_RESTRICTED")
    } else if matches!(code, 87007 | 87008 | -10400 | 10002)
        || trimmed.contains("充电")
        || trimmed.contains("大会员")
        || trimmed.contains("付费")
        || trimmed.contains("专属")
    {
        Some("PLAYBACK_VIP_OR_CHARGING_REQUIRED")
    } else if trimmed.contains("课堂") || trimmed.contains("课程") {
        Some("PLAYBACK_CHEESE_UNSUPPORTED")
    } else if trimmed.contains("番剧")
        || trimmed.contains("影视")
        || trimmed.to_ascii_uppercase().contains("PGC")
    {
        Some("PLAYBACK_PGC_UNSUPPORTED")
    } else if matches!(code, -404 | 62002 | 62004) {
        Some("PLAYBACK_VIDEO_UNAVAILABLE")
    } else {
        None
    };
    let formatted = match prefix {
        Some(tag) if !trimmed.starts_with(tag) => {
            if trimmed.is_empty() {
                tag.to_owned()
            } else {
                format!("{tag}: {trimmed}")
            }
        }
        _ => message,
    };
    BilibiliError::Api {
        code,
        message: formatted,
    }
}

fn map_missing_stream_error(hint: Option<&'static str>, fallback: &str) -> BilibiliError {
    let prefix = hint.unwrap_or("PLAYBACK_VIDEO_UNAVAILABLE");
    BilibiliError::Api {
        code: -1,
        message: format!("{prefix}: {fallback}"),
    }
}

#[derive(Default, Deserialize)]
struct SpaceSeasonsSeriesData {
    #[serde(default)]
    items_lists: Option<SpaceSeasonsSeriesLists>,
}

#[derive(Default, Deserialize)]
struct SpaceSeasonsSeriesLists {
    #[serde(default)]
    page: Option<SpaceListPageMeta>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    seasons_list: Vec<RawSpaceSeasonEntry>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    series_list: Vec<RawSpaceSeriesEntry>,
}

#[derive(Default, Deserialize)]
struct SpaceListPageMeta {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
}

#[derive(Default, Deserialize)]
struct RawSpaceSeasonEntry {
    #[serde(default)]
    meta: RawSpaceSeasonMeta,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    archives: Vec<RawSpaceCollectionArchive>,
}

#[derive(Default, Deserialize)]
struct RawSpaceSeasonMeta {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_id: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    description: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    ptime: u64,
}

#[derive(Default, Deserialize)]
struct RawSpaceSeriesEntry {
    #[serde(default)]
    meta: RawSpaceSeriesMeta,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    archives: Vec<RawSpaceCollectionArchive>,
}

#[derive(Default, Deserialize)]
struct RawSpaceSeriesMeta {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    series_id: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    description: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    mtime: u64,
}

#[derive(Default, Deserialize)]
struct SpaceCollectionArchivesData {
    #[serde(default)]
    page: Option<SpaceListPageMeta>,
    #[serde(default)]
    meta: Option<RawSpaceArchiveMetaTitle>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    archives: Vec<RawSpaceCollectionArchive>,
}

#[derive(Default, Deserialize)]
struct RawSpaceArchiveMetaTitle {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
}

#[derive(Default, Deserialize)]
struct RawSpaceCollectionArchive {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    aid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    author: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    pubdate: u64,
    #[serde(default)]
    stat: Option<RawSpaceArchiveStat>,
}

#[derive(Default, Deserialize)]
struct RawSpaceArchiveStat {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    view: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    danmaku: u64,
}

#[derive(Default, Deserialize)]
struct RawMessagesUnreadData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    reply: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    at: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    like: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    sys_msg: u64,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedCursor {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    time: u64,
    #[serde(default)]
    is_end: bool,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedListData {
    #[serde(default)]
    cursor: Option<RawMsgFeedCursor>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    items: Vec<RawMsgFeedEntry>,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedEntry {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default)]
    user: Option<RawMsgFeedUser>,
    #[serde(default)]
    item: Option<RawMsgFeedTarget>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    reply_time: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    at_time: u64,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    like_state: i32,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedLikeData {
    #[serde(default)]
    latest: Option<RawMsgFeedLikeBucket>,
    #[serde(default)]
    total: Option<RawMsgFeedLikeBucket>,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedLikeBucket {
    #[serde(default)]
    cursor: Option<RawMsgFeedCursor>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    items: Vec<RawMsgFeedLikeEntry>,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedLikeEntry {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    users: Vec<RawMsgFeedUser>,
    #[serde(default)]
    item: Option<RawMsgFeedTarget>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    counts: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    like_time: u64,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedUser {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    nickname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    avatar: String,
}

#[derive(Default, Deserialize)]
struct RawMsgFeedTarget {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    subject_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    root_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    source_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    item_id: u64,
    #[allow(dead_code)]
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    target_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    business_id: u64,
    #[serde(default, rename = "type", deserialize_with = "deserialize_string_or_u64")]
    item_type: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    business: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    image: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    uri: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    native_uri: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    source_content: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    target_reply_content: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    like_state: i32,
}

#[derive(Default, Deserialize)]
struct RawSystemNotifyData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    system_notify_list: Vec<RawSystemNotifyItem>,
}

#[derive(Default, Deserialize)]
struct RawSystemNotifyItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    cursor: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    content: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    time_at: String,
}

fn collect_dynamic_emotes(nodes: &[RawRichTextNode], out: &mut Vec<CommentEmote>) {
    let mut seen: HashSet<String> = out.iter().map(|e| e.text.clone()).collect();
    for node in nodes {
        let Some(emoji) = node.emoji.as_ref() else {
            continue;
        };
        let text = emoji.text.trim();
        let url = normalize_image_url(emoji.icon_url.clone());
        if text.is_empty() || url.is_empty() {
            continue;
        }
        if seen.insert(text.to_owned()) {
            let size = if emoji.size == 2 { 2 } else { 1 };
            out.push(CommentEmote {
                text: text.to_owned(),
                url,
                size,
            });
        }
    }
}

fn extract_dynamic_video(
    archive: Option<RawDynamicArchive>,
    author: &RawDynamicAuthor,
) -> Option<VideoSummary> {
    let archive = archive?;
    if archive.bvid.trim().is_empty() {
        return None;
    }
    let stat = archive.stat.unwrap_or_default();
    let author_id = (!author.mid.trim().is_empty() && author.mid.trim() != "0")
        .then(|| author.mid.clone());
    let author_avatar = non_empty_image(author.face.clone());
    let pub_ts = author.pub_ts;
    Some(VideoSummary {
        bvid: archive.bvid,
        title: strip_html(&archive.title),
        creator: author.name.clone(),
        duration_ms: parse_duration_ms(&archive.duration_text),
        play_count: parse_cn_count(&stat.play),
        cover_url: normalize_image_url(archive.cover),
        aid: archive.aid.filter(|&value| value > 0),
        author_id,
        author_avatar,
        danmaku_count: Some(parse_cn_count(&stat.danmaku)),
        pubdate: (pub_ts > 0).then_some(pub_ts),
        rcmd_reason: None,
        editorial_note: None,
    })
}

#[derive(Default)]
struct ExtractedDynamicBody {
    text: String,
    emotes: Vec<CommentEmote>,
    title: Option<String>,
    video: Option<VideoSummary>,
    images: Vec<DynamicImage>,
    live: Option<DynamicLiveCard>,
    pgc: Option<DynamicPgcCard>,
    is_opus_major: bool,
    has_fold_action: bool,
    deleted_tips: Option<String>,
    opus_paragraphs: Vec<RawOpusParagraph>,
}

fn extract_dynamic_live(live_rcmd: Option<RawDynamicLiveRcmd>) -> Option<DynamicLiveCard> {
    let raw = live_rcmd?;
    let content = raw.content.trim();
    if content.is_empty() {
        return None;
    }
    let parsed: RawLiveRcmdPayload = serde_json::from_str(content).ok()?;
    let info = parsed.live_play_info?;
    if info.room_id == 0 {
        return None;
    }
    let watched_text = info
        .watched_show
        .map(|w| w.text_large.trim().to_owned())
        .unwrap_or_default();
    Some(DynamicLiveCard {
        room_id: info.room_id,
        title: strip_html(info.title.trim()),
        cover_url: normalize_image_url(info.cover),
        area_name: strip_html(info.area_name.trim()),
        live_status: if info.live_status == 1 { 1 } else { 0 },
        online: info.online,
        watched_text,
    })
}

fn extract_dynamic_pgc(pgc: Option<RawDynamicPgc>) -> Option<DynamicPgcCard> {
    let raw = pgc?;
    let mut ep_id = raw.epid.filter(|&v| v > 0);
    let mut season_id = raw.season_id.filter(|&v| v > 0);
    if (ep_id.is_none() || season_id.is_none())
        && let Some(pgc_id) = extract_pgc_id_from_str(&raw.jump_url)
    {
        if let Some(digits) = pgc_id.strip_prefix("ep")
            && ep_id.is_none()
        {
            ep_id = digits.parse::<u64>().ok().filter(|&v| v > 0);
        } else if let Some(digits) = pgc_id.strip_prefix("ss")
            && season_id.is_none()
        {
            season_id = digits.parse::<u64>().ok().filter(|&v| v > 0);
        }
    }
    let title = strip_html(raw.title.trim());
    if ep_id.is_none() && season_id.is_none() && title.is_empty() {
        return None;
    }
    let badge = raw
        .badge
        .map(|b| strip_html(b.text.trim()))
        .unwrap_or_default();
    let play_text = raw
        .stat
        .map(|s| s.play.trim().to_owned())
        .unwrap_or_default();
    Some(DynamicPgcCard {
        ep_id,
        season_id,
        title,
        cover_url: normalize_image_url(raw.cover),
        badge,
        play_text,
        duration_text: raw.duration_text.trim().to_owned(),
    })
}

fn extract_dynamic_body(
    body: Option<RawDynamicBody>,
    author: &RawDynamicAuthor,
) -> ExtractedDynamicBody {
    let Some(body) = body else {
        return ExtractedDynamicBody::default();
    };
    let mut out = ExtractedDynamicBody::default();
    if let Some(desc) = body.desc {
        out.text = desc.text.trim().to_owned();
        collect_dynamic_emotes(&desc.rich_text_nodes, &mut out.emotes);
    }
    if let Some(major) = body.major {
        if let Some(none_data) = major.none {
            let tips = none_data.tips.trim();
            out.deleted_tips = Some(if tips.is_empty() {
                "原动态已失效".into()
            } else {
                tips.to_owned()
            });
        } else if major.major_type == "MAJOR_TYPE_NONE" {
            out.deleted_tips = Some("原动态已失效".into());
        }
        out.is_opus_major = major.major_type == "MAJOR_TYPE_OPUS";
        out.video = extract_dynamic_video(major.archive, author);
        out.live = extract_dynamic_live(major.live_rcmd);
        out.pgc = extract_dynamic_pgc(major.pgc);
        if let Some(opus) = major.opus {
            let opus_title = strip_html(opus.title.trim());
            if !opus_title.is_empty() {
                out.title = Some(opus_title);
            }
            out.has_fold_action = !opus.fold_action.trim().is_empty();
            if let Some(content) = opus.content {
                out.opus_paragraphs = content.paragraphs;
            }
            if let Some(summary) = opus.summary {
                if out.text.is_empty() {
                    out.text = summary.text.trim().to_owned();
                }
                collect_dynamic_emotes(&summary.rich_text_nodes, &mut out.emotes);
            }
            for pic in opus.pics {
                let url = normalize_image_url(pic.url);
                if !url.is_empty() {
                    out.images.push(DynamicImage {
                        url,
                        width: pic.width,
                        height: pic.height,
                    });
                }
            }
        }
        if out.images.is_empty()
            && let Some(draw) = major.draw
        {
            for item in draw.items {
                let url = normalize_image_url(item.src);
                if !url.is_empty() {
                    out.images.push(DynamicImage {
                        url,
                        width: item.width,
                        height: item.height,
                    });
                }
            }
        }
    }
    out
}

fn compute_has_full_article(dyn_type: &str, body: &ExtractedDynamicBody) -> bool {
    if dyn_type == "DYNAMIC_TYPE_ARTICLE" {
        return true;
    }
    if body.is_opus_major {
        let trimmed = body.text.trim();
        return body.title.is_some()
            || body.has_fold_action
            || trimmed.ends_with("...")
            || trimmed.ends_with('…')
            || trimmed.chars().count() >= 120;
    }
    false
}

fn push_dynamic_emote(emoji: &RawDynamicEmoji, out: &mut Vec<CommentEmote>) {
    let text = emoji.text.trim();
    let url = normalize_image_url(emoji.icon_url.clone());
    if text.is_empty() || url.is_empty() {
        return;
    }
    if !out.iter().any(|e| e.text == text) {
        let size = if emoji.size == 2 { 2 } else { 1 };
        out.push(CommentEmote {
            text: text.to_owned(),
            url,
            size,
        });
    }
}

fn concat_opus_text_nodes(
    nodes: &[RawOpusTextNode],
    emotes: &mut Vec<CommentEmote>,
) -> (String, bool) {
    let mut text = String::new();
    let mut is_heading_size = false;
    for node in nodes {
        match node.node_type.as_str() {
            "TEXT_NODE_TYPE_WORD" => {
                if let Some(word) = node.word.as_ref() {
                    if word.font_size >= 20 {
                        is_heading_size = true;
                    }
                    text.push_str(&word.words);
                }
            }
            "TEXT_NODE_TYPE_RICH" => {
                if let Some(rich) = node.rich.as_ref() {
                    if let Some(emoji) = rich.emoji.as_ref() {
                        push_dynamic_emote(emoji, emotes);
                    }
                    let piece = if !rich.text.is_empty() {
                        &rich.text
                    } else if !rich.orig_text.is_empty() {
                        &rich.orig_text
                    } else if let Some(emoji) = rich.emoji.as_ref() {
                        &emoji.text
                    } else {
                        ""
                    };
                    text.push_str(piece);
                }
            }
            "TEXT_NODE_TYPE_FORMULA" => {
                if let Some(formula) = node.formula.as_ref() {
                    text.push_str(&formula.latex_content);
                }
            }
            _ => {
                if let Some(emoji) = node.emoji.as_ref() {
                    push_dynamic_emote(emoji, emotes);
                    text.push_str(&emoji.text);
                } else if let Some(word) = node.word.as_ref() {
                    if word.font_size >= 20 {
                        is_heading_size = true;
                    }
                    text.push_str(&word.words);
                } else if let Some(rich) = node.rich.as_ref() {
                    if let Some(emoji) = rich.emoji.as_ref() {
                        push_dynamic_emote(emoji, emotes);
                    }
                    let piece = if !rich.text.is_empty() {
                        &rich.text
                    } else if !rich.orig_text.is_empty() {
                        &rich.orig_text
                    } else if let Some(emoji) = rich.emoji.as_ref() {
                        &emoji.text
                    } else {
                        ""
                    };
                    text.push_str(piece);
                }
            }
        }
    }
    (strip_html(text.trim()), is_heading_size)
}

fn parse_opus_paragraphs(
    paragraphs: Vec<RawOpusParagraph>,
    emotes: &mut Vec<CommentEmote>,
) -> Vec<DynamicArticleBlock> {
    let mut blocks = Vec::new();
    for para in paragraphs {
        match para.para_type {
            1 => {
                if let Some(text_node) = para.text {
                    let (joined, is_heading) = concat_opus_text_nodes(&text_node.nodes, emotes);
                    if !joined.is_empty() {
                        if is_heading {
                            blocks.push(DynamicArticleBlock::Heading { text: joined });
                        } else {
                            blocks.push(DynamicArticleBlock::Paragraph { text: joined });
                        }
                    }
                }
            }
            2 => {
                if let Some(pic_para) = para.pic {
                    for pic in pic_para.pics {
                        let url = normalize_image_url(pic.url);
                        if !url.is_empty() {
                            let caption = non_empty_trimmed(&strip_html(&pic.alt));
                            blocks.push(DynamicArticleBlock::Image {
                                url,
                                width: pic.width,
                                height: pic.height,
                                caption,
                            });
                        }
                    }
                }
            }
            3 => {
                blocks.push(DynamicArticleBlock::Divider);
            }
            4 => {
                if let Some(text_node) = para.text {
                    let (joined, _) = concat_opus_text_nodes(&text_node.nodes, emotes);
                    if !joined.is_empty() {
                        blocks.push(DynamicArticleBlock::Quote { text: joined });
                    }
                }
            }
            5 => {
                if let Some(list_para) = para.list {
                    let items: Vec<String> = list_para
                        .items
                        .iter()
                        .filter_map(|item| {
                            let (joined, _) = concat_opus_text_nodes(&item.nodes, emotes);
                            (!joined.is_empty()).then_some(joined)
                        })
                        .collect();
                    if !items.is_empty() {
                        blocks.push(DynamicArticleBlock::List {
                            ordered: list_para.style == 1,
                            items,
                        });
                    }
                }
            }
            7 => {
                if let Some(code_para) = para.code {
                    let content = code_para.content.trim_end().to_owned();
                    if !content.is_empty() {
                        blocks.push(DynamicArticleBlock::Code {
                            lang: code_para.lang.trim().to_owned(),
                            content,
                        });
                    }
                }
            }
            8 => {
                if let Some(heading_para) = para.heading {
                    let (joined, _) = concat_opus_text_nodes(&heading_para.nodes, emotes);
                    if !joined.is_empty() {
                        blocks.push(DynamicArticleBlock::Heading { text: joined });
                    }
                } else if let Some(text_node) = para.text {
                    let (joined, _) = concat_opus_text_nodes(&text_node.nodes, emotes);
                    if !joined.is_empty() {
                        blocks.push(DynamicArticleBlock::Heading { text: joined });
                    }
                }
            }
            _ => {
                if let Some(text_node) = para.text {
                    let (joined, _) = concat_opus_text_nodes(&text_node.nodes, emotes);
                    if !joined.is_empty() {
                        blocks.push(DynamicArticleBlock::Paragraph { text: joined });
                    }
                }
            }
        }
    }
    blocks
}

fn map_opus_detail_item(fallback_id: &str, item: RawOpusDetailItem) -> DynamicArticleDetail {
    let id = if item.id_str.trim().is_empty() {
        fallback_id.to_owned()
    } else {
        item.id_str.trim().to_owned()
    };
    let mut title = String::new();
    let mut author_mid = String::new();
    let mut author_name = String::new();
    let mut author_avatar_url = String::new();
    let mut pub_time_label = String::new();
    let mut following = None;
    let mut top_pics = Vec::new();
    let mut blocks = Vec::new();
    let mut emotes = Vec::new();
    let mut comment_count = 0;
    let mut like_count = 0;
    let mut liked = false;
    let mut forward_count = 0;

    for module in item.modules {
        match module.module_type.as_str() {
            "MODULE_TYPE_TOP" => {
                if let Some(pics) = module
                    .module_top
                    .and_then(|t| t.display)
                    .and_then(|d| d.album)
                    .map(|a| a.pics)
                {
                    for pic in pics {
                        let url = normalize_image_url(pic.url);
                        if !url.is_empty() {
                            let caption = non_empty_trimmed(&strip_html(&pic.alt));
                            top_pics.push(DynamicArticleBlock::Image {
                                url,
                                width: pic.width,
                                height: pic.height,
                                caption,
                            });
                        }
                    }
                }
            }
            "MODULE_TYPE_TITLE" => {
                if let Some(m) = module.module_title {
                    title = strip_html(m.text.trim());
                }
            }
            "MODULE_TYPE_AUTHOR" => {
                if let Some(m) = module.module_author {
                    author_mid = m.mid;
                    author_name = m.name;
                    author_avatar_url = normalize_image_url(m.face);
                    pub_time_label = m.pub_time;
                    following = m.following;
                }
            }
            "MODULE_TYPE_CONTENT" => {
                if let Some(m) = module.module_content {
                    blocks.extend(parse_opus_paragraphs(m.paragraphs, &mut emotes));
                }
            }
            "MODULE_TYPE_STAT" => {
                if let Some(stat) = module.module_stat {
                    comment_count = stat.comment.map_or(0, |s| s.count);
                    forward_count = stat.forward.map_or(0, |s| s.count);
                    if let Some(l) = stat.like {
                        like_count = l.count;
                        liked = l.status;
                    }
                }
            }
            _ => {}
        }
    }

    if !top_pics.is_empty() {
        let existing_urls: HashSet<String> = blocks
            .iter()
            .filter_map(|b| match b {
                DynamicArticleBlock::Image { url, .. } => Some(url.clone()),
                _ => None,
            })
            .collect();
        for pic in top_pics {
            if let DynamicArticleBlock::Image { ref url, .. } = pic
                && !existing_urls.contains(url)
            {
                blocks.push(pic);
            }
        }
    }

    let comment_id_str = item
        .basic
        .as_ref()
        .map(|b| b.comment_id_str.trim().to_owned())
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .or_else(|| id.bytes().all(|b| b.is_ascii_digit()).then(|| id.clone()));
    let comment_type = item
        .basic
        .as_ref()
        .map(|b| b.comment_type)
        .filter(|&t| (1..=64).contains(&t))
        .map(|t| t as u32)
        .or(Some(17));

    DynamicArticleDetail {
        id,
        title,
        author_mid,
        author_name,
        author_avatar_url,
        pub_time_label,
        blocks,
        comment_id_str,
        comment_type,
        comment_count,
        like_count,
        liked,
        forward_count,
        following,
        emotes,
        video: None,
        live: None,
        pgc: None,
        orig: None,
    }
}

fn map_dynamic_detail_item(fallback_id: &str, raw: RawDynamicItem) -> DynamicArticleDetail {
    let id = if raw.id_str.trim().is_empty() {
        fallback_id.to_owned()
    } else {
        raw.id_str.trim().to_owned()
    };
    let modules = raw.modules.unwrap_or_default();
    let author = modules.module_author.unwrap_or_default();
    let stat = modules.module_stat.unwrap_or_default();
    let mut body = extract_dynamic_body(modules.module_dynamic, &author);
    let orig = raw.orig.map(|inner| Box::new(map_dynamic_origin_item(*inner)));

    let mut blocks = if !body.opus_paragraphs.is_empty() {
        parse_opus_paragraphs(body.opus_paragraphs, &mut body.emotes)
    } else {
        Vec::new()
    };
    if blocks.is_empty() {
        for line in body.text.split('\n') {
            let trimmed = strip_html(line.trim());
            if !trimmed.is_empty() {
                blocks.push(DynamicArticleBlock::Paragraph { text: trimmed });
            }
        }
        for img in body.images {
            blocks.push(DynamicArticleBlock::Image {
                url: img.url,
                width: img.width,
                height: img.height,
                caption: None,
            });
        }
    }

    let comment_id_str = raw
        .basic
        .as_ref()
        .map(|b| b.comment_id_str.trim().to_owned())
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .or_else(|| id.bytes().all(|b| b.is_ascii_digit()).then(|| id.clone()));
    let comment_type = raw
        .basic
        .as_ref()
        .map(|b| b.comment_type)
        .filter(|&t| (1..=64).contains(&t))
        .map(|t| t as u32)
        .or(Some(17));

    DynamicArticleDetail {
        id,
        title: body.title.unwrap_or_default(),
        author_mid: author.mid,
        author_name: author.name,
        author_avatar_url: normalize_image_url(author.face),
        pub_time_label: author.pub_time,
        blocks,
        comment_id_str,
        comment_type,
        comment_count: stat.comment.map_or(0, |s| s.count),
        like_count: stat.like.as_ref().map_or(0, |s| s.count),
        liked: stat.like.as_ref().is_some_and(|s| s.status),
        forward_count: stat.forward.map_or(0, |s| s.count),
        following: author.following,
        emotes: body.emotes,
        video: body.video,
        live: body.live,
        pgc: body.pgc,
        orig,
    }
}

fn map_dynamic_origin_item(raw: RawDynamicItem) -> DynamicOriginItem {
    let modules = raw.modules.unwrap_or_default();
    let author = modules.module_author.unwrap_or_default();
    let body = extract_dynamic_body(modules.module_dynamic, &author);
    let is_deleted = raw.dyn_type == "DYNAMIC_TYPE_NONE"
        || body.deleted_tips.is_some()
        || (author.name.trim().is_empty()
            && body.text.is_empty()
            && body.title.is_none()
            && body.video.is_none()
            && body.live.is_none()
            && body.pgc.is_none()
            && body.images.is_empty());
    if is_deleted {
        return DynamicOriginItem {
            deleted: true,
            deleted_reason: Some(body.deleted_tips.unwrap_or_else(|| "原动态已失效".into())),
            id: raw.id_str,
            kind: "word".into(),
            author_mid: String::new(),
            author_name: String::new(),
            text: String::new(),
            emotes: Vec::new(),
            video: None,
            images: Vec::new(),
            live: None,
            pgc: None,
            has_full_article: false,
        };
    }
    let has_full_article = compute_has_full_article(&raw.dyn_type, &body);
    let kind = if body.video.is_some() || raw.dyn_type == "DYNAMIC_TYPE_AV" {
        "av"
    } else if body.live.is_some() && raw.dyn_type == "DYNAMIC_TYPE_LIVE_RCMD" {
        "live"
    } else if body.pgc.is_some()
        && matches!(raw.dyn_type.as_str(), "DYNAMIC_TYPE_PGC" | "DYNAMIC_TYPE_PGC_UNION")
    {
        "pgc"
    } else if body.live.is_some() {
        "live"
    } else if body.pgc.is_some() {
        "pgc"
    } else if !body.images.is_empty() || raw.dyn_type == "DYNAMIC_TYPE_DRAW" {
        "draw"
    } else {
        "word"
    };
    let combined_text = if body.text.is_empty() {
        body.title.unwrap_or_default()
    } else {
        body.text
    };
    DynamicOriginItem {
        deleted: false,
        deleted_reason: None,
        id: raw.id_str,
        kind: kind.into(),
        author_mid: author.mid,
        author_name: author.name,
        text: combined_text,
        emotes: body.emotes,
        video: body.video,
        images: body.images,
        live: body.live,
        pgc: body.pgc,
        has_full_article,
    }
}

fn map_rich_dynamic_item(raw: RawDynamicItem) -> Option<DynamicFeedItem> {
    let id = raw.id_str.trim().to_owned();
    if id.is_empty() {
        return None;
    }
    let modules = raw.modules.unwrap_or_default();
    let author = modules.module_author.unwrap_or_default();
    let stat = modules.module_stat.unwrap_or_default();
    let body = extract_dynamic_body(modules.module_dynamic, &author);
    let has_full_article = compute_has_full_article(&raw.dyn_type, &body);
    let orig = raw.orig.map(|inner| Box::new(map_dynamic_origin_item(*inner)));
    let kind = if orig.is_some() || raw.dyn_type == "DYNAMIC_TYPE_FORWARD" {
        "forward"
    } else if body.video.is_some() || raw.dyn_type == "DYNAMIC_TYPE_AV" {
        if body.video.is_none() {
            return None;
        }
        "av"
    } else if body.live.is_some()
        && (raw.dyn_type == "DYNAMIC_TYPE_LIVE_RCMD" || body.live.is_some())
    {
        "live"
    } else if body.pgc.is_some()
        && (matches!(raw.dyn_type.as_str(), "DYNAMIC_TYPE_PGC" | "DYNAMIC_TYPE_PGC_UNION")
            || body.pgc.is_some())
    {
        "pgc"
    } else if !body.images.is_empty() || raw.dyn_type == "DYNAMIC_TYPE_DRAW" {
        "draw"
    } else if matches!(
        raw.dyn_type.as_str(),
        "DYNAMIC_TYPE_WORD" | "DYNAMIC_TYPE_ARTICLE"
    ) || !body.text.is_empty()
        || body.title.is_some()
    {
        "word"
    } else {
        return None;
    };
    let (comment_id_str, comment_type) = {
        let basic_oid = raw
            .basic
            .as_ref()
            .map(|b| b.comment_id_str.trim().to_owned())
            .filter(|s| !s.is_empty() && s.bytes().all(|byte| byte.is_ascii_digit()));
        let basic_type = raw
            .basic
            .as_ref()
            .map(|b| b.comment_type)
            .filter(|&t| (1..=64).contains(&t))
            .map(|t| t as u32);
        if let (Some(oid), Some(rtype)) = (basic_oid, basic_type) {
            (Some(oid), Some(rtype))
        } else if matches!(kind, "forward" | "word" | "live" | "pgc")
            && id.bytes().all(|byte| byte.is_ascii_digit())
        {
            (Some(id.clone()), Some(17))
        } else if kind == "av"
            && let Some(aid) = body.video.as_ref().and_then(|v| v.aid).filter(|&a| a > 0)
        {
            (Some(aid.to_string()), Some(1))
        } else {
            (None, None)
        }
    };
    Some(DynamicFeedItem {
        id,
        kind: kind.into(),
        author_mid: author.mid,
        author_name: author.name,
        author_avatar_url: normalize_image_url(author.face),
        pub_ts: author.pub_ts,
        pub_time_label: author.pub_time,
        text: body.text,
        emotes: body.emotes,
        title: body.title,
        video: body.video,
        images: body.images,
        live: body.live,
        pgc: body.pgc,
        has_full_article,
        forward_count: stat.forward.map_or(0, |s| s.count),
        comment_count: stat.comment.map_or(0, |s| s.count),
        like_count: stat.like.as_ref().map_or(0, |s| s.count),
        liked: stat.like.as_ref().is_some_and(|s| s.status),
        orig,
        comment_id_str,
        comment_type,
    })
}

fn non_empty_mid(mid: String) -> Option<String> {
    let trimmed = mid.trim();
    (!trimmed.is_empty() && trimmed != "0").then(|| trimmed.to_owned())
}

fn non_empty_image(url: String) -> Option<String> {
    let normalized = normalize_image_url(url);
    (!normalized.is_empty()).then_some(normalized)
}

fn extract_bvid_from_str(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    if bytes.len() < 12 {
        return None;
    }
    for i in 0..=(bytes.len() - 12) {
        if &bytes[i..i + 3] == b"BV1"
            && bytes[i + 3..i + 12]
                .iter()
                .all(|b| b.is_ascii_alphanumeric())
        {
            return Some(raw[i..i + 12].to_owned());
        }
    }
    None
}

fn extract_pgc_id_from_str(raw: &str) -> Option<String> {
    let marker = "/bangumi/play/";
    let pos = raw.find(marker)?;
    let tail = &raw[pos + marker.len()..];
    let prefix = if tail.starts_with("ep") || tail.starts_with("EP") {
        "ep"
    } else if tail.starts_with("ss") || tail.starts_with("SS") {
        "ss"
    } else {
        return None;
    };
    let digits: String = tail[2..].chars().take_while(|c| c.is_ascii_digit()).collect();
    (!digits.is_empty()).then(|| format!("{prefix}{digits}"))
}

fn extract_dynamic_id_from_str(raw: &str) -> Option<String> {
    for marker in ["t.bilibili.com/", "/opus/"] {
        if let Some(pos) = raw.find(marker) {
            let tail = &raw[pos + marker.len()..];
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 6 {
                return Some(digits);
            }
        }
    }
    None
}

fn extract_reply_hash_rpid(raw: &str) -> Option<u64> {
    let marker = "#reply";
    let pos = raw.find(marker)?;
    let tail = &raw[pos + marker.len()..];
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok().filter(|&v| v > 0)
}

fn extract_message_target(item: &RawMsgFeedTarget, entry_like_state: i32) -> Option<MessageTarget> {
    let video_id = extract_bvid_from_str(&item.uri)
        .or_else(|| extract_bvid_from_str(&item.native_uri))
        .or_else(|| extract_pgc_id_from_str(&item.uri))
        .or_else(|| extract_pgc_id_from_str(&item.native_uri))
        .or_else(|| (item.business_id == 1 && item.subject_id > 0).then(|| format!("av{}", item.subject_id)));

    let is_dynamic = video_id.is_none()
        && (matches!(item.business_id, 11 | 17)
            || item.uri.contains("t.bilibili.com")
            || item.native_uri.contains("t.bilibili.com")
            || item.uri.contains("/opus/")
            || item.native_uri.contains("/opus/")
            || item.business.trim().eq_ignore_ascii_case("dynamic"));

    let uri_dynamic_id = extract_dynamic_id_from_str(&item.uri)
        .or_else(|| extract_dynamic_id_from_str(&item.native_uri));
    let (kind, bvid, aid, oid_str, dynamic_id, reply_type) = if let Some(vid) = video_id {
        let oid_str = (item.subject_id > 0).then(|| item.subject_id.to_string());
        let reply_type = Some(
            u32::try_from(item.business_id)
                .ok()
                .filter(|&v| v > 0)
                .unwrap_or(1),
        );
        (
            "video",
            Some(vid),
            (item.subject_id > 0).then_some(item.subject_id),
            oid_str,
            None,
            reply_type,
        )
    } else if is_dynamic {
        let oid_str = if item.subject_id > 0 {
            Some(item.subject_id.to_string())
        } else if item.item_type.trim().eq_ignore_ascii_case("dynamic") && item.item_id > 0 {
            Some(item.item_id.to_string())
        } else {
            uri_dynamic_id.clone()
        };
        let reply_type = if matches!(item.business_id, 11 | 17) {
            Some(item.business_id as u32)
        } else if oid_str.as_ref().is_some_and(|s| s.len() >= 17) {
            Some(17)
        } else {
            None
        };
        // For reply_type == 11 (draw/album dynamics), subject_id is the album
        // rid used as the comment oid, NOT the dynamicId. Prefer the dynamicId
        // parsed from uri/native_uri, falling back to oid_str only for type 17
        // or long snowflake dynamic IDs.
        let dynamic_id = uri_dynamic_id.or_else(|| {
            if reply_type == Some(17) || oid_str.as_ref().is_some_and(|s| s.len() >= 17) {
                oid_str.clone()
            } else {
                None
            }
        });
        ("dynamic", None, None, oid_str, dynamic_id, reply_type)
    } else {
        let oid_str = (item.subject_id > 0).then(|| item.subject_id.to_string());
        let reply_type = u32::try_from(item.business_id).ok().filter(|&v| v > 0);
        (
            "other",
            None,
            (item.subject_id > 0).then_some(item.subject_id),
            oid_str,
            None,
            reply_type,
        )
    };

    let rpid = if item.source_id > 0 {
        Some(item.source_id)
    } else if item.item_type.trim().eq_ignore_ascii_case("reply") && item.item_id > 0 {
        Some(item.item_id)
    } else {
        extract_reply_hash_rpid(&item.uri).or_else(|| extract_reply_hash_rpid(&item.native_uri))
    };
    let root_rpid = (item.root_id > 0).then_some(item.root_id);

    let title = strip_html(item.title.trim());
    let cover_url = non_empty_image(item.image.clone());
    let uri = {
        let trimmed = item.uri.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    if bvid.is_none()
        && oid_str.is_none()
        && dynamic_id.is_none()
        && title.is_empty()
        && cover_url.is_none()
        && uri.is_none()
    {
        return None;
    }
    Some(MessageTarget {
        kind: kind.into(),
        bvid,
        aid,
        oid_str,
        dynamic_id,
        reply_type,
        rpid,
        root_rpid,
        title,
        cover_url,
        uri,
        liked: item.like_state == 1 || entry_like_state == 1,
    })
}

/// Safely converts Bilibili `#{label}{"url"}` markup to plain `label` text and strips any HTML.
fn sanitize_system_notify_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("#{") {
        out.push_str(&rest[..start]);
        let after_hash = &rest[start + 2..];
        if let Some(close_label) = after_hash.find('}') {
            let label = &after_hash[..close_label];
            let after_label = &after_hash[close_label + 1..];
            if let Some(after_open_meta) = after_label.strip_prefix('{')
                && let Some(close_meta) = after_open_meta.find('}')
            {
                out.push_str(label);
                rest = &after_open_meta[close_meta + 1..];
                continue;
            }
        }
        out.push_str("#{");
        rest = after_hash;
    }
    out.push_str(rest);
    strip_html(out.trim())
}

fn parse_system_notify_time(raw: &str) -> u64 {
    let trimmed = raw.trim();
    if let Ok(ts) = trimmed.parse::<u64>() {
        return ts;
    }
    // Parse "YYYY-MM-DD HH:MM:SS" (Bilibili CST / UTC+8) cleanly without extra crates.
    let mut parts = trimmed.split_whitespace();
    let Some(date_part) = parts.next() else {
        return 0;
    };
    let Some(time_part) = parts.next() else {
        return 0;
    };
    let d: Vec<i64> = date_part
        .split('-')
        .filter_map(|p| p.parse::<i64>().ok())
        .collect();
    let t: Vec<i64> = time_part
        .split(':')
        .filter_map(|p| p.parse::<i64>().ok())
        .collect();
    if d.len() != 3 || t.len() < 2 {
        return 0;
    }
    let (year, month, day) = (d[0], d[1], d[2]);
    let (hour, min, sec) = (t[0], t[1], t.get(2).copied().unwrap_or(0));
    if !(1970..=2200).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=59).contains(&sec)
    {
        return 0;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hour * 3_600 + min * 60 + sec - 8 * 3_600;
    u64::try_from(secs).unwrap_or(0)
}

#[derive(Default, Deserialize)]
struct PreciousFeedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<ArchiveItem>,
}

#[derive(Default, Deserialize)]
struct RawLiveAreaRoomListData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawLiveAreaRoomItem>,
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    has_more: i64,
}

#[derive(Default, Deserialize)]
struct RawLiveMoreRecData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    recommend_room_list: Vec<RawLiveAreaRoomItem>,
}

#[derive(Default, Deserialize)]
struct RawLiveAreaRoomItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    roomid: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    uid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    user_cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    system_cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    keyframe: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    online: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    area_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    parent_name: String,
}

#[derive(Default, Deserialize)]
struct RawLiveFollowedData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    rooms: Vec<RawLiveFollowedRoomItem>,
}

#[derive(Default, Deserialize)]
struct RawLiveFollowedRoomItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    room_id: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    uid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover_from_user: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    keyframe: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    online: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    area_v2_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    area_v2_parent_name: String,
    #[serde(default)]
    live_status: u8,
}

#[derive(Default, Deserialize)]
struct RawLiveRoomInfoData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    room_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    short_id: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    uid: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    description: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    user_cover: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    keyframe: String,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    area_name: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    online: u64,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    live_status: i32,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    live_time: String,
}

#[derive(Default, Deserialize)]
struct RawLiveMasterInfoData {
    #[serde(default)]
    info: Option<RawLiveMasterInfo>,
}

#[derive(Default, Deserialize)]
struct RawLiveMasterInfo {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
}

#[derive(Default, Deserialize)]
struct RawLivePlayInfoData {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    room_id: u64,
    #[serde(default)]
    playurl_info: Option<RawLivePlayUrlInfoWrap>,
}

#[derive(Default, Deserialize)]
struct RawLivePlayUrlInfoWrap {
    #[serde(default)]
    playurl: Option<RawLivePlayUrl>,
}

#[derive(Default, Deserialize)]
struct RawLivePlayUrl {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    g_qn_desc: Vec<RawLiveQnDesc>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    stream: Vec<RawLiveStream>,
}

#[derive(Default, Deserialize)]
struct RawLiveQnDesc {
    #[serde(default)]
    qn: u32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    desc: String,
}

#[derive(Default, Deserialize)]
struct RawLiveStream {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    protocol_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    format: Vec<RawLiveFormat>,
}

#[derive(Default, Deserialize)]
struct RawLiveFormat {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    format_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    codec: Vec<RawLiveCodec>,
}

#[derive(Default, Deserialize)]
struct RawLiveCodec {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    codec_name: String,
    #[serde(default)]
    current_qn: u32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    accept_qn: Vec<u32>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    base_url: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    url_info: Vec<RawLiveUrlInfo>,
}

#[derive(Default, Deserialize)]
struct RawLiveUrlInfo {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    host: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    extra: String,
}

#[derive(Default, Deserialize)]
struct RawLiveDanmuInfoData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    token: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    host_list: Vec<RawLiveDanmuHost>,
}

#[derive(Default, Deserialize)]
struct RawLiveDanmuHost {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    host: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    wss_port: u16,
    #[serde(default)]
    ws_port: u16,
}

fn first_non_empty_image<const N: usize>(candidates: [String; N]) -> String {
    for raw in candidates {
        let norm = normalize_image_url(raw);
        if !norm.is_empty() {
            return norm;
        }
    }
    String::new()
}

fn default_live_qn_label(qn: u32) -> &'static str {
    match qn {
        10_000 => "原画",
        400 => "蓝光",
        250 => "超清",
        150 => "高清",
        80 => "流畅",
        _ => "默认",
    }
}



pub fn parse_pgc_ep_id(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() > 2
        && bytes[0].eq_ignore_ascii_case(&b'e')
        && bytes[1].eq_ignore_ascii_case(&b'p')
        && bytes[2] != b'0'
        && bytes[2..].iter().all(u8::is_ascii_digit)
    {
        trimmed[2..].parse::<u64>().ok().filter(|&v| v > 0)
    } else {
        None
    }
}

pub fn parse_pgc_season_id(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() > 2
        && bytes[0].eq_ignore_ascii_case(&b's')
        && bytes[1].eq_ignore_ascii_case(&b's')
        && bytes[2] != b'0'
        && bytes[2..].iter().all(u8::is_ascii_digit)
    {
        trimmed[2..].parse::<u64>().ok().filter(|&v| v > 0)
    } else {
        None
    }
}

pub fn parse_redirect_pgc_target(redirect_url: &str) -> Option<(Option<u64>, Option<u64>)> {
    let trimmed = redirect_url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let marker = "/bangumi/play/";
    let pos = lower.find(marker)?;
    let rest = &trimmed[pos + marker.len()..];
    let token = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    if let Some(ep_id) = parse_pgc_ep_id(token) {
        return Some((Some(ep_id), None));
    }
    if let Some(season_id) = parse_pgc_season_id(token) {
        return Some((None, Some(season_id)));
    }
    None
}

fn non_empty_trimmed(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn pgc_default_publisher(season_type: u32) -> &'static str {
    match season_type {
        1 => "哔哩哔哩番剧",
        2 => "哔哩哔哩电影",
        3 => "哔哩哔哩纪录片",
        4 => "哔哩哔哩国创",
        5 => "哔哩哔哩电视剧",
        7 => "哔哩哔哩综艺",
        _ => "哔哩哔哩影视",
    }
}

fn format_pgc_ep_label(ep_title: &str, season_type: u32) -> String {
    let trimmed = ep_title.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let is_numeric = trimmed
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'.')
        && trimmed.bytes().any(|b| b.is_ascii_digit());
    if is_numeric {
        let unit = if season_type == 1 || season_type == 4 {
            "话"
        } else {
            "集"
        };
        format!("第{trimmed}{unit}")
    } else {
        trimmed.to_owned()
    }
}

fn format_pgc_display_title(
    season_title: &str,
    ep_title: &str,
    long_title: &str,
    main_ep_count: usize,
    season_type: u32,
) -> String {
    let season_t = season_title.trim();
    let ep_t = ep_title.trim();
    let long_t = long_title.trim();
    if (main_ep_count <= 1 && season_type == 2)
        || ep_t == season_t
        || (ep_t.is_empty() && long_t.is_empty())
    {
        return season_t.to_owned();
    }
    let ep_label = format_pgc_ep_label(ep_t, season_type);
    let show_long = !long_t.is_empty()
        && long_t != ep_t
        && long_t != ep_label
        && long_t != season_t;
    match (season_t.is_empty(), ep_label.is_empty(), show_long) {
        (false, false, true) => format!("《{season_t}》{ep_label} {long_t}"),
        (false, false, false) => format!("《{season_t}》{ep_label}"),
        (false, true, true) => format!("《{season_t}》{long_t}"),
        (false, true, false) => season_t.to_owned(),
        (true, false, true) => format!("{ep_label} {long_t}"),
        (true, false, false) => ep_label,
        (true, true, true) => long_t.to_owned(),
        (true, true, false) => String::new(),
    }
}

fn map_created_cloud_folder(raw: CloudFavFolderRaw, fallback_mid: &str) -> CloudFavoriteFolder {
    let mid = if raw.mid.trim().is_empty() {
        fallback_mid.to_owned()
    } else {
        raw.mid
    };
    let cover_url = non_empty_image(raw.cover);
    let intro = non_empty_trimmed(&raw.intro);
    CloudFavoriteFolder {
        id: raw.id,
        fid: raw.fid,
        mid,
        title: raw.title,
        intro,
        cover_url,
        media_count: raw.media_count,
        attr: raw.attr,
        is_private: (raw.attr & 1) == 1,
        is_default: ((raw.attr >> 1) & 1) == 0,
        fav_state: raw.fav_state == 1,
        ownership: "created".into(),
        owner_name: None,
    }
}

fn deserialize_bool_lenient<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(value_to_bool(Option::<Value>::deserialize(deserializer)?))
}

fn deserialize_opt_bool_lenient<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        other => Ok(Some(value_to_bool(other))),
    }
}

fn deserialize_opt_string_vec_lenient<'de, D>(
    deserializer: D,
) -> Result<Vec<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        Some(Value::Array(items)) => Ok(items
            .into_iter()
            .map(|entry| match entry {
                Value::String(s) => Some(s),
                _ => None,
            })
            .collect()),
        _ => Ok(Vec::new()),
    }
}

#[derive(Deserialize)]
struct PgcApiResponse<T> {
    code: i64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    message: String,
    #[serde(default)]
    result: Option<T>,
}

#[derive(Deserialize)]
struct PgcTimelineApiResponse {
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    code: i64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    message: String,
    #[serde(default)]
    result: Option<Vec<RawPgcTimelineDay>>,
    #[serde(default)]
    data: Option<Vec<RawPgcTimelineDay>>,
}

#[derive(Default, Deserialize)]
struct RawPgcTimelineDay {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    date: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    date_ts: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    day_of_week: u64,
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    is_today: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    episodes: Vec<RawPgcTimelineEpisode>,
}

#[derive(Default, Deserialize)]
struct RawPgcTimelineEpisode {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_id: u64,
    #[serde(default, alias = "ep_id", deserialize_with = "deserialize_u64_lenient")]
    episode_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    square_cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    ep_cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub_time: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    pub_ts: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub_index: String,
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    published: bool,
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    delay: bool,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    delay_index: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    delay_reason: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    follows: String,
}

#[derive(Default, Deserialize)]
struct RawPgcSeason {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    media_id: u64,
    #[serde(rename = "type", default)]
    season_type: u32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    season_title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    evaluate: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    horizontal_cover_169: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    horizontal_cover_1610: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
    #[serde(default)]
    new_ep: Option<RawPgcNewEp>,
    #[serde(default)]
    publish: Option<RawPgcPublish>,
    #[serde(default)]
    rating: Option<RawPgcRating>,
    #[serde(default)]
    stat: Option<RawPgcStat>,
    #[serde(default)]
    up_info: Option<RawPgcUpInfo>,
    #[serde(default)]
    user_status: Option<RawPgcUserStatus>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    episodes: Vec<RawPgcEpisode>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    section: Vec<RawPgcSection>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    seasons: Vec<RawPgcRelatedSeason>,
}

#[derive(Default, Deserialize)]
struct RawPgcRelatedSeason {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    season_title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    badge: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
}

#[derive(Default, Deserialize)]
struct RawPgcNewEp {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    desc: String,
}

#[derive(Default, Deserialize)]
struct RawPgcPublish {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub_time_show: String,
}

#[derive(Default, Deserialize)]
struct RawPgcRating {
    #[serde(default, deserialize_with = "deserialize_f64_lenient")]
    score: f64,
}

#[derive(Default, Deserialize)]
struct RawPgcStat {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    views: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    likes: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    coins: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    favorites: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    reply: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    danmakus: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    share: u64,
}

#[derive(Default, Deserialize)]
struct RawPgcUpInfo {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    mid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    avatar: String,
}

#[derive(Clone, Default, Deserialize)]
struct RawPgcUserStatus {
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    follow: i32,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    follow_status: u64,
    #[serde(default)]
    progress: Option<RawPgcProgress>,
}

#[derive(Clone, Default, Deserialize)]
struct RawPgcProgress {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    last_ep_id: u64,
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    last_time: i64,
}

#[derive(Clone, Default, Deserialize)]
struct RawPgcEpisode {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    aid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    cid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    long_title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    show_title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_opt_u64_lenient")]
    pub_time: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    badge: String,
}

#[derive(Default, Deserialize)]
struct RawPgcSection {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    episodes: Vec<RawPgcEpisode>,
}

#[derive(Default, Deserialize)]
struct PgcPlayUrlResult {
    #[serde(default)]
    quality: u32,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    is_preview: i32,
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    is_drm: bool,
    #[serde(default)]
    dash: Option<DashData>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    durl: Vec<ProgressiveStream>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    durls: Vec<RawPgcDurlGroup>,
}

#[derive(Default, Deserialize)]
struct RawPgcDurlGroup {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    durl: Vec<ProgressiveStream>,
}

#[derive(Default, Deserialize)]
struct CloudFavCollectedData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<CloudFavCollectedRaw>,
}

#[derive(Deserialize)]
struct CloudFavCollectedRaw {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    fid: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default)]
    attr: u32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default)]
    cover: Option<String>,
    #[serde(default)]
    intro: Option<String>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    media_count: u64,
    #[serde(rename = "type", default)]
    folder_type: u32,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    state: i32,
    #[serde(default)]
    upper: Option<CloudFavCollectedUpper>,
}

#[derive(Deserialize)]
struct CloudFavCollectedUpper {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
}


fn validate_reply_type(reply_type: u32) -> Result<u32, BilibiliError> {
    if (1..=64).contains(&reply_type) {
        Ok(reply_type)
    } else {
        Err(BilibiliError::InvalidInput(format!(
            "reply_type out of range 1..=64: {reply_type}"
        )))
    }
}

fn clean_search_html(raw: &str) -> String {
    decode_xml_entities(&strip_html(raw)).trim().to_owned()
}

fn same_origin_url(url: &reqwest::Url, origin: &reqwest::Url) -> bool {
    url.scheme() == origin.scheme()
        && url.host_str() == origin.host_str()
        && url.port_or_known_default() == origin.port_or_known_default()
        && url.username().is_empty()
        && url.password().is_none()
}

fn validate_common_short_link_parts(url: &reqwest::Url) -> Result<String, BilibiliError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(BilibiliError::InvalidShortLink("仅支持 http/https 短链".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(BilibiliError::InvalidShortLink("禁止携带认证信息的链接".into()));
    }
    if let Some(port) = url.port()
        && !matches!(port, 80 | 443)
    {
        return Err(BilibiliError::InvalidShortLink("不允许非标准端口".into()));
    }
    match url.host() {
        Some(url::Host::Domain(domain)) => {
            let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
            if normalized.is_empty() || normalized == "localhost" {
                return Err(BilibiliError::InvalidShortLink("禁止访问本地或空主机".into()));
            }
            Ok(normalized)
        }
        Some(url::Host::Ipv4(_) | url::Host::Ipv6(_)) | None => {
            Err(BilibiliError::InvalidShortLink("禁止访问 IP 地址链接".into()))
        }
    }
}

pub fn validate_short_link_entry(url: &reqwest::Url) -> Result<(), BilibiliError> {
    let host = validate_common_short_link_parts(url)?;
    if matches!(host.as_str(), "b23.tv" | "www.b23.tv" | "bili2233.cn") {
        Ok(())
    } else {
        Err(BilibiliError::InvalidShortLink(format!(
            "仅支持 b23.tv / bili2233.cn 短链（拒绝 {host}）"
        )))
    }
}

pub fn validate_hop_url(url: &reqwest::Url) -> Result<(), BilibiliError> {
    let host = validate_common_short_link_parts(url)?;
    let allowed = matches!(
        host.as_str(),
        "b23.tv" | "www.b23.tv" | "bili2233.cn" | "bilibili.com"
    ) || host.ends_with(".bilibili.com");
    if allowed {
        Ok(())
    } else {
        Err(BilibiliError::InvalidShortLink(format!(
            "短链跳转目标不在 B 站白名单内（拒绝 {host}）"
        )))
    }
}

fn validate_short_link_entry_with_test(
    url: &reqwest::Url,
    test_origin: Option<&reqwest::Url>,
) -> Result<(), BilibiliError> {
    if let Some(origin) = test_origin
        && same_origin_url(url, origin)
    {
        return Ok(());
    }
    validate_short_link_entry(url)
}

fn validate_hop_url_with_test(
    url: &reqwest::Url,
    test_origin: Option<&reqwest::Url>,
) -> Result<(), BilibiliError> {
    if let Some(origin) = test_origin
        && same_origin_url(url, origin)
    {
        return Ok(());
    }
    validate_hop_url(url)
}

fn is_short_link_hop_host(url: &reqwest::Url, test_origin: Option<&reqwest::Url>) -> bool {
    if let Some(origin) = test_origin
        && same_origin_url(url, origin)
    {
        return true;
    }
    url.host_str()
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        .is_some_and(|h| matches!(h.as_str(), "b23.tv" | "www.b23.tv" | "bili2233.cn"))
}

fn parse_time_param_seconds(raw: &str) -> Option<u64> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(sec) = trimmed.parse::<u64>() {
        return Some(sec);
    }
    if let Ok(sec_f) = trimmed.parse::<f64>()
        && sec_f.is_finite()
        && sec_f >= 0.0
    {
        return Some(sec_f.floor() as u64);
    }
    // Support 1h2m3s / 1m23s / 45s
    let mut total: u64 = 0;
    let mut current: u64 = 0;
    let mut any_unit = false;
    let mut has_digits = false;
    for ch in trimmed.chars() {
        if let Some(d) = ch.to_digit(10) {
            current = current.saturating_mul(10).saturating_add(u64::from(d));
            has_digits = true;
        } else {
            if !has_digits {
                return None;
            }
            match ch {
                'h' => total = total.saturating_add(current.saturating_mul(3600)),
                'm' => total = total.saturating_add(current.saturating_mul(60)),
                's' => total = total.saturating_add(current),
                _ => return None,
            }
            current = 0;
            has_digits = false;
            any_unit = true;
        }
    }
    if has_digits && any_unit {
        total = total.saturating_add(current);
    } else if has_digits {
        return None;
    }
    any_unit.then_some(total)
}

pub fn classify_bilibili_url(final_url: &reqwest::Url) -> ResolvedShortLink {
    let mut page: Option<u32> = None;
    let mut start_seconds: Option<u64> = None;
    for (k, v) in final_url.query_pairs() {
        match k.as_ref() {
            "p" => {
                if page.is_none() {
                    page = v.trim().parse::<u32>().ok().filter(|&n| n > 0);
                }
            }
            "t" => {
                if start_seconds.is_none() {
                    start_seconds = parse_time_param_seconds(&v);
                }
            }
            _ => {}
        }
    }

    let mut clean = final_url.clone();
    clean.set_fragment(None);
    clean.set_query(None);
    {
        let mut qp = clean.query_pairs_mut();
        if let Some(p) = page {
            qp.append_pair("p", &p.to_string());
        }
        if let Some(t) = start_seconds {
            qp.append_pair("t", &t.to_string());
        }
    }
    if clean.query().is_some_and(str::is_empty) {
        clean.set_query(None);
    }
    let resolved_url = clean.to_string();

    let host = final_url
        .host_str()
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        .unwrap_or_default();
    let segments: Vec<&str> = final_url
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    // 1. Live room: live.bilibili.com/{room_id} or /h5/{room_id} or /blanc/{room_id}
    if host == "live.bilibili.com" {
        let room_str = match segments.as_slice() {
            [first, ..] if first.bytes().all(|b| b.is_ascii_digit()) => Some(*first),
            ["h5" | "blanc", second, ..] if second.bytes().all(|b| b.is_ascii_digit()) => {
                Some(*second)
            }
            _ => None,
        };
        if let Some(room_id) = room_str.and_then(|s| s.parse::<u64>().ok()).filter(|&v| v > 0) {
            return ResolvedShortLink {
                resolved_url,
                target_kind: "live".into(),
                video_id: None,
                ep_id: None,
                season_id: None,
                room_id: Some(room_id),
                mid: None,
                page: None,
                start_seconds: None,
            };
        }
    }

    // 2. Space: space.bilibili.com/{mid} or m.bilibili.com/space/{mid}
    if host == "space.bilibili.com" {
        if let Some(first) = segments.first()
            && !first.starts_with('0')
            && first.bytes().all(|b| b.is_ascii_digit())
        {
            return ResolvedShortLink {
                resolved_url,
                target_kind: "space".into(),
                video_id: None,
                ep_id: None,
                season_id: None,
                room_id: None,
                mid: Some((*first).to_owned()),
                page: None,
                start_seconds: None,
            };
        }
    } else if host == "m.bilibili.com"
        && segments.len() >= 2
        && segments[0].eq_ignore_ascii_case("space")
        && !segments[1].starts_with('0')
        && segments[1].bytes().all(|b| b.is_ascii_digit())
    {
        return ResolvedShortLink {
            resolved_url,
            target_kind: "space".into(),
            video_id: None,
            ep_id: None,
            season_id: None,
            room_id: None,
            mid: Some(segments[1].to_owned()),
            page: None,
            start_seconds: None,
        };
    }

    // 3. Video: /video/(BV1...|av...)
    if segments.len() >= 2 && segments[0].eq_ignore_ascii_case("video") {
        let candidate = segments[1];
        let is_valid_bvid = candidate.len() >= 12
            && candidate.len() <= 14
            && candidate.starts_with("BV1")
            && candidate[3..].bytes().all(|b| b.is_ascii_alphanumeric());
        let valid_av = parse_av_id(candidate)
            .filter(|digits| !digits.starts_with('0'))
            .map(|digits| format!("av{digits}"));
        if is_valid_bvid || valid_av.is_some() {
            let video_id = if is_valid_bvid {
                candidate.to_owned()
            } else {
                valid_av.unwrap()
            };
            return ResolvedShortLink {
                resolved_url,
                target_kind: "video".into(),
                video_id: Some(video_id),
                ep_id: None,
                season_id: None,
                room_id: None,
                mid: None,
                page,
                start_seconds,
            };
        }
    }

    // 4. PGC: /bangumi/play/(ep...|ss...)
    if segments.len() >= 3
        && segments[0].eq_ignore_ascii_case("bangumi")
        && segments[1].eq_ignore_ascii_case("play")
    {
        let token = segments[2];
        if let Some(ep_id) = parse_pgc_ep_id(token) {
            return ResolvedShortLink {
                resolved_url,
                target_kind: "pgc".into(),
                video_id: None,
                ep_id: Some(ep_id),
                season_id: None,
                room_id: None,
                mid: None,
                page: None,
                start_seconds,
            };
        }
        if let Some(season_id) = parse_pgc_season_id(token) {
            return ResolvedShortLink {
                resolved_url,
                target_kind: "pgc".into(),
                video_id: None,
                ep_id: None,
                season_id: Some(season_id),
                room_id: None,
                mid: None,
                page: None,
                start_seconds,
            };
        }
    }

    ResolvedShortLink {
        resolved_url,
        target_kind: "unsupported".into(),
        video_id: None,
        ep_id: None,
        season_id: None,
        room_id: None,
        mid: None,
        page: None,
        start_seconds: None,
    }
}

#[derive(Default, Deserialize)]
struct SearchPgcData {
    #[serde(default)]
    v_voucher: Option<String>,
    #[serde(rename = "numResults", default, deserialize_with = "deserialize_u64_lenient")]
    num_results: u64,
    #[serde(rename = "numPages", default, deserialize_with = "deserialize_u64_lenient")]
    num_pages: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    result: Vec<RawSearchPgcItem>,
}

#[derive(Default, Deserialize)]
struct RawSearchPgcBadge {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    text: String,
}

#[derive(Default, Deserialize)]
struct RawSearchPgcScore {
    #[serde(default, deserialize_with = "deserialize_f64_lenient")]
    score: f64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    user_count: u64,
}

#[derive(Default, Deserialize)]
struct RawSearchPgcItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    media_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    org_title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_type: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    season_type_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    areas: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    styles: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    pubtime: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    index_show: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    ep_size: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    eps: Vec<Value>,
    #[serde(default)]
    media_score: Option<RawSearchPgcScore>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    desc: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    badges: Vec<RawSearchPgcBadge>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    angle_title: String,
}

fn map_search_pgc_item(raw: RawSearchPgcItem) -> SearchPgcItem {
    let ep_count = (raw.ep_size as u32).max(raw.eps.len() as u32);
    let mut index_show = clean_search_html(&raw.index_show);
    if index_show.is_empty() && ep_count > 0 {
        index_show = format!("共{ep_count}集");
    }
    let styles: Vec<String> = raw
        .styles
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(2)
        .map(str::to_owned)
        .collect();
    let (score, score_users) = match raw.media_score {
        Some(ms) if ms.score.is_finite() && ms.score > 0.0 => {
            (Some(format!("{:.1}", ms.score)), ms.user_count)
        }
        Some(ms) => (None, ms.user_count),
        None => (None, 0),
    };
    let badge = raw
        .badges
        .into_iter()
        .find_map(|b| non_empty_trimmed(&b.text))
        .or_else(|| non_empty_trimmed(&raw.angle_title));
    SearchPgcItem {
        season_id: raw.season_id,
        media_id: raw.media_id,
        title: clean_search_html(&raw.title),
        org_title: clean_search_html(&raw.org_title),
        cover_url: normalize_image_url(raw.cover),
        season_type: raw.season_type as u32,
        season_type_name: raw.season_type_name.trim().to_owned(),
        areas: raw.areas.trim().to_owned(),
        styles,
        pubtime: raw.pubtime,
        index_show,
        ep_count,
        score,
        score_users,
        desc: clean_search_html(&raw.desc),
        badge,
    }
}

#[derive(Default, Deserialize)]
struct RawPgcFollowData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawPgcFollowItem>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
}

#[derive(Default, Deserialize)]
struct RawPgcFollowArea {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
}

#[derive(Default, Deserialize)]
struct RawPgcFollowNewEp {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    index_show: String,
}

#[derive(Default, Deserialize)]
struct RawPgcFollowFirstEp {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
}

#[derive(Default, Deserialize)]
struct RawPgcFollowItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    media_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    season_type: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    season_type_name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    areas: Vec<RawPgcFollowArea>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    badge: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    is_finish: i32,
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    total_count: i64,
    #[serde(default)]
    new_ep: Option<RawPgcFollowNewEp>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    progress: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    first_ep: u64,
    #[serde(default)]
    first_ep_info: Option<RawPgcFollowFirstEp>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    follow_status: u64,
}

fn map_pgc_follow_item(raw: RawPgcFollowItem) -> PgcFollowItem {
    let areas: Vec<String> = raw
        .areas
        .into_iter()
        .filter_map(|area| non_empty_trimmed(&area.name))
        .collect();
    let first_ep_id = raw
        .first_ep_info
        .map(|info| info.id)
        .filter(|&v| v > 0)
        .or_else(|| (raw.first_ep > 0).then_some(raw.first_ep));
    let index_show = raw
        .new_ep
        .and_then(|ep| non_empty_trimmed(&ep.index_show))
        .unwrap_or_default();
    PgcFollowItem {
        season_id: raw.season_id,
        media_id: raw.media_id,
        title: raw.title.trim().to_owned(),
        cover_url: normalize_image_url(raw.cover),
        season_type: raw.season_type as u32,
        season_type_name: raw.season_type_name.trim().to_owned(),
        areas,
        badge: non_empty_trimmed(&raw.badge),
        is_finish: raw.is_finish == 1,
        total_count: raw.total_count,
        index_show,
        progress: raw.progress.trim().to_owned(),
        first_ep_id,
        follow_status: if matches!(raw.follow_status, 1 | 2 | 3) {
            raw.follow_status as u8
        } else {
            0
        },
    }
}


pub fn normalize_history_kid(raw: &str) -> Result<String, BilibiliError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BilibiliError::InvalidInput("历史记录 kid 不能为空".into()));
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let aid = trimmed
            .parse::<u64>()
            .ok()
            .filter(|&v| v > 0)
            .ok_or_else(|| BilibiliError::InvalidInput("无效的历史记录 aid".into()))?;
        return Ok(format!("archive_{aid}"));
    }
    let Some((prefix, id_part)) = trimmed.split_once('_') else {
        return Err(BilibiliError::InvalidInput(format!(
            "无效的历史记录 kid 格式: {trimmed}"
        )));
    };
    if matches!(prefix, "archive" | "pgc" | "live")
        && !id_part.is_empty()
        && id_part.bytes().all(|b| b.is_ascii_digit())
    {
        Ok(format!("{prefix}_{id_part}"))
    } else {
        Err(BilibiliError::InvalidInput(format!(
            "无效的历史记录 kid 格式: {trimmed}"
        )))
    }
}

fn validate_numeric_mid(mid: &str) -> Result<&str, BilibiliError> {
    let trimmed = mid.trim();
    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        Ok(trimmed)
    } else {
        Err(BilibiliError::InvalidInput("无效的用户 mid".into()))
    }
}

#[derive(Default, Deserialize)]
struct SearchLiveData {
    #[serde(default)]
    v_voucher: Option<String>,
    #[serde(rename = "numResults", default, deserialize_with = "deserialize_u64_lenient")]
    num_results: u64,
    #[serde(rename = "numPages", default, deserialize_with = "deserialize_u64_lenient")]
    num_pages: u64,
    #[serde(default)]
    result: Option<Value>,
}

#[derive(Default, Deserialize)]
struct RawSearchLiveRoomItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    roomid: u64,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    uid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uface: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    user_cover: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cover: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    online: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    cate_name: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    live_status: i32,
}

fn extract_search_live_raw_items(result: Option<&Value>) -> Vec<RawSearchLiveRoomItem> {
    let arr = match result {
        Some(Value::Array(items)) => Some(items),
        Some(Value::Object(map)) => map.get("live_room").and_then(Value::as_array),
        _ => None,
    };
    arr.map(|items| {
        items
            .iter()
            .filter_map(|v| serde_json::from_value::<RawSearchLiveRoomItem>(v.clone()).ok())
            .collect()
    })
    .unwrap_or_default()
}

fn map_search_live_room_item(raw: RawSearchLiveRoomItem) -> SearchLiveRoomItem {
    let cover_raw = non_empty_trimmed(&raw.user_cover)
        .or_else(|| non_empty_trimmed(&raw.cover))
        .unwrap_or_default();
    SearchLiveRoomItem {
        room_id: raw.roomid,
        uid: raw.uid,
        title: clean_search_html(&raw.title),
        uname: clean_search_html(&raw.uname),
        avatar_url: normalize_image_url(raw.uface),
        cover_url: normalize_image_url(cover_raw),
        online: raw.online,
        cate_name: clean_search_html(&raw.cate_name),
        live_status: if raw.live_status == 1 { 1 } else { 0 },
    }
}

#[derive(Default, Deserialize)]
struct RawLiveWebAreaListData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    data: Vec<RawLiveParentAreaItem>,
}

#[derive(Default, Deserialize)]
struct RawLiveParentAreaItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawLiveSubAreaItem>,
}

#[derive(Default, Deserialize)]
struct RawLiveSubAreaItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    parent_id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    hot_status: i32,
}

#[derive(Default, Deserialize)]
struct RawSpaceRelationsData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    list: Vec<RawSpaceRelationUser>,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    total: u64,
}

#[derive(Default, Deserialize)]
struct RawRelationTag {
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    tagid: i64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    count: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    tip: String,
}

#[derive(Default, Deserialize)]
struct RawRelationTagCreateData {
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    tagid: i64,
}

#[derive(Default, Deserialize)]
struct RawSpaceRelationUser {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    uname: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    sign: String,
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    attribute: i32,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    mtime: u64,
}

fn parse_space_relations_response(
    response: ApiResponse<RawSpaceRelationsData>,
    page: u32,
    page_size: u32,
    is_authed: bool,
) -> Result<SpaceRelationsPage, BilibiliError> {
    if response.code == 22115 {
        return Ok(SpaceRelationsPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
            privacy_hidden: true,
            limited_by_privacy: false,
        });
    }
    if response.code == 22007 {
        return Ok(SpaceRelationsPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
            privacy_hidden: false,
            limited_by_privacy: true,
        });
    }
    if response.code == -101 || (!is_authed && response.code == -352) {
        return Err(BilibiliError::NotAuthenticated);
    }
    if response.code != 0 {
        return Err(BilibiliError::Api {
            code: response.code,
            message: response.message,
        });
    }
    let data = response.data.unwrap_or_default();
    let items: Vec<SpaceRelationUser> = data
        .list
        .into_iter()
        .filter(|raw| !raw.mid.trim().is_empty() && raw.mid.trim() != "0")
        .map(|raw| SpaceRelationUser {
            mid: raw.mid,
            name: raw.uname,
            avatar_url: normalize_image_url(raw.face),
            sign: raw.sign.trim().to_owned(),
            following: matches!(raw.attribute, 2 | 6),
            mutual: raw.attribute == 6,
            mtime: raw.mtime,
        })
        .collect();
    let has_more = !items.is_empty()
        && (u64::from(page) * u64::from(page_size) < data.total
            || (data.total == 0 && items.len() >= page_size as usize));
    Ok(SpaceRelationsPage {
        items,
        page,
        total: data.total,
        has_more,
        privacy_hidden: false,
        limited_by_privacy: false,
    })
}

#[derive(Default, Deserialize)]
struct RawAiSummaryData {
    #[serde(default, deserialize_with = "deserialize_i64_lenient")]
    code: i64,
    #[serde(default)]
    model_result: Option<RawAiSummaryModelResult>,
}

#[derive(Default, Deserialize)]
struct RawAiSummaryModelResult {
    #[serde(default, deserialize_with = "deserialize_i32_lenient")]
    result_type: i32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    summary: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    outline: Vec<RawAiSummaryOutline>,
}

#[derive(Default, Deserialize)]
struct RawAiSummaryOutline {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    timestamp: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    part_outline: Vec<RawAiSummaryPartOutline>,
}

#[derive(Default, Deserialize)]
struct RawAiSummaryPartOutline {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    timestamp: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    content: String,
}

#[derive(Default, Deserialize)]
struct RawEmotePanelData {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    packages: Vec<RawEmotePackage>,
}

#[derive(Default, Deserialize)]
struct RawEmotePackage {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    text: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    url: String,
    #[serde(default, rename = "type", deserialize_with = "deserialize_u64_lenient")]
    package_type: u64,
    #[serde(default, alias = "emotes", deserialize_with = "deserialize_null_default")]
    emote: Vec<RawEmotePanelItem>,
}

#[derive(Default, Deserialize)]
struct RawEmotePanelItem {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    id: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    text: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    url: String,
    #[serde(default, rename = "type", deserialize_with = "deserialize_u64_lenient")]
    emote_type: u64,
    #[serde(default)]
    meta: Option<RawReplyEmoteMeta>,
}

pub fn normalize_cloud_favorite_order(order: Option<&str>) -> &'static str {
    match order.map(str::trim) {
        Some("view") => "view",
        Some("pubtime") => "pubtime",
        _ => "mtime",
    }
}

pub fn resolve_pubtime_bounds(range: Option<&str>, now_sec: u64) -> Option<(u64, u64)> {
    let span = match range.map(str::trim) {
        Some("1d") => 86_400,
        Some("7d") => 7 * 86_400,
        Some("180d") => 180 * 86_400,
        _ => return None,
    };
    Some((now_sec.saturating_sub(span), now_sec))
}

fn extract_live_room_id_from_url(url: &str) -> Option<u64> {
    let lower = url.to_ascii_lowercase();
    let marker = "live.bilibili.com/";
    let idx = lower.find(marker)?;
    let rest = &url[idx + marker.len()..];
    let rest = rest
        .strip_prefix("h5/")
        .or_else(|| rest.strip_prefix("blanc/"))
        .unwrap_or(rest);
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok().filter(|&v| v > 0)
}

#[derive(Default, Deserialize)]
struct RawSpaceCollectionVideo {
    #[serde(default, deserialize_with = "deserialize_null_default")]
    bvid: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    aid: u64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pic: String,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    duration: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    pubdate: u64,
    #[serde(default)]
    owner: Option<RawSpaceCollectionOwner>,
    #[serde(default)]
    stat: Option<RawSpaceCollectionStat>,
}

#[derive(Default, Deserialize)]
struct RawSpaceCollectionOwner {
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    mid: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    face: String,
}

#[derive(Default, Deserialize)]
struct RawSpaceCollectionStat {
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    view: u64,
    #[serde(default, deserialize_with = "deserialize_u64_lenient")]
    danmaku: u64,
}
