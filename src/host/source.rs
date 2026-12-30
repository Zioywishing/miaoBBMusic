use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CloudHistorySearchPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, DynamicArticleDetail, DynamicFeedItem, DynamicFeedPage, EmotePanelResult, FeedPage,
    FollowingFeedPage, FollowingPortalResult, FollowingUp,
    HotSearchItem, InteractResult, LiveDanmuInfo, LivePlayInfo, LiveParentArea, LiveRoomDetail, LiveRoomsPage,
    MessagesPage, MessagesUnread, PgcFollowPage, PgcTimelineResult, RelationTag, ResolvedShortLink, SearchLiveRoomsPage, SearchPage, SearchPgcPage,
    SearchUsersPage,
    SpaceCollectionArchivesPage, SpaceCollectionsPage, SpaceFavoriteFoldersPage, SpaceProfile,
    SpaceRelationsPage, SpaceVideoCollectionPage, SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoChaptersPage,
    VideoAiSummary, VideoCloudProgress, VideoDetail, VideoRelation, VideoShotData, VideoSummary, VideoTag, WatchLaterPage, WeeklySeriesIssue,
};
use miaobb_native_core::infrastructure::bilibili::{
    BilibiliClient, BilibiliError, LoginPollState, QrLogin, ResolvedPlayUrl, parse_pgc_season_id,
};
use miaobb_native_core::infrastructure::http::{ResettableClient, webpki_client_builder};
use miaobb_native_core::infrastructure::media_gateway::{
    UPSTREAM_BOUNDED_CHUNK_BYTES, host_prefers_bounded_range, parse_content_range_header,
    permits_bilibili_cookie, permits_secure_media_url, should_retry_bounded_range,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;
use tokio::io::AsyncWriteExt;

pub type DownloadObserver = Arc<dyn Fn(u64, Option<u64>) -> bool + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceUser {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginState {
    Waiting,
    Scanned,
    Expired,
    Authenticated(SourceUser),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayableStream {
    pub url: String,
    pub backup_urls: Vec<String>,
    pub content_type: String,
    pub cookie_header: Option<String>,
    pub referer: Option<String>,
    pub bytes: Option<Vec<u8>>,
    pub quality: u32,
}

fn cdn_host_priority(url: &str) -> u8 {
    let Some(host) = reqwest::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(|h| h.to_ascii_lowercase()))
    else {
        return 1;
    };
    let is_flaky_pcdn = host.contains("mcdn") || host.contains("szbdyd") || host.contains("bcache");
    if is_flaky_pcdn {
        return 2;
    }
    if host.contains("upos-") {
        return 0;
    }
    1
}

/// Orders candidate CDN URLs so official UPOS mirrors run first, neutral hosts second,
/// and flaky PCDN/MCDN (`mcdn`, `szbdyd`, `bcache`) nodes serve only as last-resort fallbacks.
pub fn prioritize_cdn_urls(base_url: &str, backup_urls: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut candidates = Vec::with_capacity(1 + backup_urls.len());
    for raw in std::iter::once(base_url).chain(backup_urls.iter().map(String::as_str)) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_owned()) {
            candidates.push(trimmed.to_owned());
        }
    }
    candidates.sort_by_key(|url| cdn_host_priority(url));
    candidates
}

pub const AUDIO_QUALITY_FLAC: u32 = 30251;
pub const AUDIO_QUALITY_HIGH_AAC: u32 = 30280;
pub const AUDIO_QUALITY_MED_AAC: u32 = 30232;
pub const AUDIO_QUALITY_STD_AAC: u32 = 30216;

/// Canonical audio fidelity rank.
/// Bilibili Hi-Res lossless FLAC carries quality ID `30251`, which is numerically lower than
/// 192K AAC (`30280`). Mapping `30251` above all standard AAC IDs guarantees FLAC outranks AAC
/// while preserving monotonic ordering for intermediate/legacy IDs (e.g. `30250`).
pub fn audio_quality_rank(quality: u32) -> u32 {
    match quality {
        AUDIO_QUALITY_FLAC => 40_000,
        other => other,
    }
}

pub fn parse_frame_rate(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f64 = num_s.trim().parse().ok()?;
        let den: f64 = den_s.trim().parse().ok()?;
        if !num.is_finite() || !den.is_finite() || num <= 0.0 || den <= 0.0 {
            return None;
        }
        num / den
    } else {
        let val: f64 = trimmed.parse().ok()?;
        if !val.is_finite() || val <= 0.0 {
            return None;
        }
        val
    };
    Some((parsed * 100.0).round() / 100.0)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStreamInfo {
    pub video_quality: u32,
    pub video_codec: String,
    pub video_codec_label: String,
    pub video_width: u32,
    pub video_height: u32,
    pub fps: Option<f64>,
    pub video_bitrate_kbps: u32,
    pub audio_quality: u32,
    pub audio_codec: String,
    pub audio_codec_label: String,
    pub audio_bitrate_kbps: u32,
}

#[derive(Clone, Debug)]
pub struct PlaybackSources {
    pub video: PlayableStream,
    /// None means a progressive source containing both tracks.
    pub audio: Option<PlayableStream>,
    pub selection: miaobb_contracts::generated::MediaQualitySelection,
    pub stream_info: Option<MediaStreamInfo>,
    pub is_preview: bool,
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("source file I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Bilibili(#[from] BilibiliError),
    #[error("the account session is not authenticated")]
    NotAuthenticated,
    #[error("the requested video part was not found")]
    PartNotFound,
    #[error("source media download failed: {0}")]
    Download(#[from] reqwest::Error),
    #[error("source media download was cancelled")]
    Cancelled,
    #[error("source media URL is not a valid HTTPS URL: {0}")]
    InsecureMediaUrl(String),
    #[error("the source has no compatible H.264/HEVC video and AAC audio tracks")]
    UnsupportedCodec,
}

#[async_trait]
pub trait SourceAdapter: Send + Sync {
    async fn start_login(&self) -> Result<QrLogin, SourceError>;
    async fn poll_login(&self, key: &str) -> Result<LoginState, SourceError>;
    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError>;
    async fn search(&self, query: &str, page: u32) -> Result<SearchPage, SourceError>;
    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError>;
    async fn detail_with_options(
        &self,
        video_id: &str,
        include_relation: bool,
    ) -> Result<VideoDetail, SourceError> {
        let _ = include_relation;
        self.detail(video_id).await
    }
    async fn video_relation(
        &self,
        _video_id: &str,
        _author_id: Option<&str>,
    ) -> Result<VideoRelation, SourceError> {
        Ok(VideoRelation::default())
    }
    async fn playable(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
    ) -> Result<PlayableStream, SourceError>;
    async fn playback_sources(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
    ) -> Result<PlaybackSources, SourceError> {
        let video = self.playable(video_id, part_id, quality).await?;
        let _ = audio_quality;
        Ok(PlaybackSources {
            selection: miaobb_contracts::generated::MediaQualitySelection {
                video_quality: video.quality,
                video_qualities: vec![video.quality],
                ..Default::default()
            },
            video,
            audio: None,
            stream_info: None,
            is_preview: false,
        })
    }
    async fn playback_sources_with_options(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
    ) -> Result<PlaybackSources, SourceError> {
        let _ = allow_flac;
        self.playback_sources(video_id, part_id, quality, audio_quality)
            .await
    }
    async fn playback_sources_with_codecs(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
        allow_hevc: bool,
    ) -> Result<PlaybackSources, SourceError> {
        let _ = allow_hevc;
        self.playback_sources_with_options(video_id, part_id, quality, audio_quality, allow_flac)
            .await
    }
    #[allow(clippy::too_many_arguments)]
    async fn playback_sources_for_request(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
        allow_hevc: bool,
        ep_id: Option<u64>,
    ) -> Result<PlaybackSources, SourceError> {
        let _ = ep_id;
        self.playback_sources_with_codecs(
            video_id,
            part_id,
            quality,
            audio_quality,
            allow_flac,
            allow_hevc,
        )
        .await
    }
    async fn pgc_follow(&self, _season_id: u64, _follow: bool) -> Result<bool, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn pgc_follow_list(
        &self,
        _vmid: &str,
        _follow_type: u8,
        _page: u32,
        _page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn pgc_follow_list_filtered(
        &self,
        vmid: &str,
        follow_type: u8,
        follow_status: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        let mut res = self.pgc_follow_list(vmid, follow_type, page, page_size).await?;
        res.follow_status = follow_status;
        if matches!(follow_status, 1 | 2 | 3) {
            res.items.retain(|item| item.follow_status == follow_status);
            res.total = res.items.len() as u64;
            res.has_more = false;
        }
        Ok(res)
    }
    async fn pgc_follow_status_update(
        &self,
        _season_id: u64,
        _status: u8,
    ) -> Result<u8, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn pgc_timeline(
        &self,
        timeline_type: u8,
        _before: u8,
        _after: u8,
        _force_refresh: bool,
    ) -> Result<PgcTimelineResult, SourceError> {
        Ok(PgcTimelineResult {
            timeline_type,
            days: Vec::new(),
        })
    }
    async fn video_ai_summary(
        &self,
        _bvid: &str,
        _cid: u64,
        _up_mid: Option<&str>,
    ) -> Result<VideoAiSummary, SourceError> {
        Ok(VideoAiSummary {
            status: "empty".into(),
            summary: String::new(),
            outline: Vec::new(),
        })
    }
    async fn comments_emote_panel(
        &self,
        business: &str,
    ) -> Result<EmotePanelResult, SourceError> {
        Ok(EmotePanelResult {
            business: business.to_owned(),
            packages: Vec::new(),
        })
    }
    async fn search_pgc(
        &self,
        _keyword: &str,
        search_type: &str,
        page: u32,
    ) -> Result<SearchPgcPage, SourceError> {
        Ok(SearchPgcPage {
            search_type: search_type.to_owned(),
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }
    async fn search_live_rooms(
        &self,
        _keyword: &str,
        page: u32,
    ) -> Result<SearchLiveRoomsPage, SourceError> {
        Ok(SearchLiveRoomsPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }
    async fn resolve_short_link(&self, _raw_url: &str) -> Result<ResolvedShortLink, SourceError> {
        Err(SourceError::Bilibili(BilibiliError::InvalidShortLink(
            "short link resolver unavailable".into(),
        )))
    }
    async fn download_audio(
        &self,
        video_id: &str,
        part_id: &str,
        observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError>;
    async fn download_audio_to(
        &self,
        video_id: &str,
        part_id: &str,
        path: &Path,
        observer: Option<DownloadObserver>,
    ) -> Result<u64, SourceError> {
        // Fixture adapters may use their existing in-memory data; production overrides this.
        let bytes = self.download_audio(video_id, part_id, observer).await?;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .await?;
        file.write_all(&bytes).await?;
        file.sync_all().await?;
        Ok(bytes.len() as u64)
    }
    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, SourceError>;
    async fn related_videos(&self, video_id: &str) -> Result<Vec<VideoSummary>, SourceError>;
    async fn comments_main(
        &self,
        aid: u64,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError>;
    async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError>;
    async fn post_comment(
        &self,
        aid: u64,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError>;
    async fn like_comment(&self, aid: u64, rpid: u64, liked: bool) -> Result<(), SourceError>;
    async fn comments_main_typed(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        let mut page = self.comments_main(oid, sort, next, offset).await?;
        page.aid = oid;
        page.oid_str = oid.to_string();
        page.reply_type = reply_type;
        Ok(page)
    }
    async fn comments_main_typed_with_seek(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
        _seek_rpid: Option<u64>,
    ) -> Result<CommentsPage, SourceError> {
        self.comments_main_typed(oid, reply_type, sort, next, offset)
            .await
    }
    async fn comments_replies_typed(
        &self,
        oid: u64,
        _reply_type: u32,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        self.comments_replies(oid, root, page, page_size).await
    }
    async fn post_comment_typed(
        &self,
        oid: u64,
        _reply_type: u32,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        self.post_comment(oid, message, root, parent).await
    }
    async fn like_comment_typed(
        &self,
        oid: u64,
        _reply_type: u32,
        rpid: u64,
        liked: bool,
    ) -> Result<(), SourceError> {
        self.like_comment(oid, rpid, liked).await
    }
    async fn delete_comment_typed(
        &self,
        oid: u64,
        _reply_type: u32,
        rpid: u64,
    ) -> Result<(), SourceError> {
        self.delete_comment(oid, rpid).await
    }
    async fn interact_video(
        &self,
        video_id: &str,
        action: &str,
        multiply: u8,
        select_like: bool,
        target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError>;
    async fn space_profile(&self, mid: &str) -> Result<SpaceProfile, SourceError>;
    async fn space_videos(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        order: &str,
        keyword: Option<&str>,
    ) -> Result<SpaceVideosPage, SourceError>;
    async fn danmaku_list(&self, cid: u64) -> Result<Vec<DanmakuItem>, SourceError>;
    async fn search_hot(&self) -> Result<Vec<HotSearchItem>, SourceError>;
    async fn search_suggest(&self, term: &str) -> Result<Vec<String>, SourceError>;
    async fn search_filtered(
        &self,
        query: &str,
        page: u32,
        _order: Option<&str>,
        _duration: Option<u8>,
    ) -> Result<SearchPage, SourceError> {
        self.search(query, page).await
    }
    async fn search_filtered_with_tid(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        _tid: Option<u32>,
    ) -> Result<SearchPage, SourceError> {
        self.search_filtered(query, page, order, duration).await
    }
    #[allow(clippy::too_many_arguments)]
    async fn search_filtered_with_pubtime(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
        _pubtime_range: Option<&str>,
    ) -> Result<SearchPage, SourceError> {
        self.search_filtered_with_tid(query, page, order, duration, tid)
            .await
    }
    async fn search_users(&self, query: &str, page: u32) -> Result<SearchUsersPage, SourceError>;
    async fn search_users_filtered(
        &self,
        query: &str,
        page: u32,
        _order: Option<&str>,
        _user_type: Option<u8>,
    ) -> Result<SearchUsersPage, SourceError> {
        self.search_users(query, page).await
    }
    async fn cloud_favorite_folders(
        &self,
        up_mid: &str,
        rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, SourceError>;
    async fn cloud_favorite_resources(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError>;
    async fn cloud_favorite_resources_with_order(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
        _order: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        self.cloud_favorite_resources(folder_id, page, page_size, keyword)
            .await
    }
    async fn cloud_favorite_deal(
        &self,
        aid: u64,
        add_folder_ids: &[u64],
        del_folder_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError>;
    async fn cloud_favorite_create(
        &self,
        _title: &str,
        _intro: Option<&str>,
        _is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_edit(
        &self,
        _folder_id: u64,
        _title: &str,
        _intro: Option<&str>,
        _is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_delete(&self, _folder_id: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_subscribe(&self, _folder_id: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_unsubscribe(&self, _folder_id: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_clean_invalid(&self, _folder_id: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_move_resources(
        &self,
        _src_folder_id: u64,
        _target_folder_id: u64,
        _aids: &[u64],
    ) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_favorite_copy_resources(
        &self,
        _src_folder_id: u64,
        _target_folder_id: u64,
        _aids: &[u64],
    ) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn send_danmaku(
        &self,
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError>;
    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError>;
    async fn video_chapters(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoChaptersPage, SourceError> {
        let page = self.subtitle_tracks(bvid, aid, cid).await?;
        Ok(VideoChaptersPage {
            cid: page.cid,
            chapters: page.chapters,
        })
    }
    async fn video_cloud_progress(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
        _cid: u64,
    ) -> Result<Option<VideoCloudProgress>, SourceError> {
        Ok(None)
    }
    async fn relation_tags(&self) -> Result<Vec<RelationTag>, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn relation_tag_members(
        &self,
        _tag_id: i64,
        _page: u32,
        _page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn relation_user_tags(&self, _fid: &str) -> Result<Vec<i64>, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn relation_set_user_tags(
        &self,
        _fid: &str,
        _tag_ids: &[i64],
    ) -> Result<Vec<i64>, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn relation_create_tag(&self, _name: &str) -> Result<RelationTag, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn relation_rename_tag(
        &self,
        _tag_id: i64,
        _name: &str,
    ) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn relation_delete_tag(&self, _tag_id: i64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn video_videoshot(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
        _cid: u64,
    ) -> Result<VideoShotData, SourceError> {
        Ok(VideoShotData::default())
    }
    async fn video_tags(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<Vec<VideoTag>, SourceError> {
        Ok(Vec::new())
    }
    async fn fetch_subtitle_cues(&self, url: &str) -> Result<Vec<SubtitleCue>, SourceError>;
    async fn delete_comment(&self, aid: u64, rpid: u64) -> Result<(), SourceError>;
    async fn following_feed(
        &self,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError>;
    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError>;
    async fn following_portal_full(&self) -> Result<FollowingPortalResult, SourceError> {
        Ok(FollowingPortalResult {
            ups: self.following_portal().await?,
            live_users: Vec::new(),
        })
    }
    async fn space_collections(
        &self,
        _mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionsPage, SourceError> {
        Ok(SpaceCollectionsPage {
            items: Vec::new(),
            page,
            page_size,
            total: 0,
            has_more: false,
        })
    }
    async fn space_collection_archives(
        &self,
        _mid: &str,
        kind: &str,
        id: u64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionArchivesPage, SourceError> {
        Ok(SpaceCollectionArchivesPage {
            kind: kind.to_owned(),
            id,
            title: String::new(),
            items: Vec::new(),
            page,
            page_size,
            total: 0,
            has_more: false,
        })
    }
    async fn space_dynamics(
        &self,
        _mid: &str,
        _offset: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(DynamicFeedPage::default())
    }
    async fn following_dynamic_feed(
        &self,
        feed_type: &str,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        let page = self.following_feed(offset, host_mid).await?;
        let items = if feed_type.eq_ignore_ascii_case("draw") {
            Vec::new()
        } else {
            page.items
                .into_iter()
                .map(|entry| DynamicFeedItem {
                    id: entry.dynamic_id,
                    kind: "av".into(),
                    author_mid: entry.summary.author_id.clone().unwrap_or_default(),
                    author_name: entry.summary.creator.clone(),
                    author_avatar_url: entry.summary.author_avatar.clone().unwrap_or_default(),
                    pub_ts: entry.pub_ts,
                    pub_time_label: entry.pub_time_label,
                    text: String::new(),
                    emotes: Vec::new(),
                    title: None,
                    comment_id_str: entry.summary.aid.filter(|&a| a > 0).map(|a| a.to_string()),
                    comment_type: entry.summary.aid.filter(|&a| a > 0).map(|_| 1),
                    video: Some(entry.summary),
                    images: Vec::new(),
                    live: None,
                    pgc: None,
                    has_full_article: false,
                    forward_count: 0,
                    comment_count: 0,
                    like_count: 0,
                    liked: false,
                    orig: None,
                })
                .collect()
        };
        Ok(DynamicFeedPage {
            items,
            offset: page.offset,
            has_more: page.has_more,
        })
    }
    async fn dynamic_like(&self, _dynamic_id: &str, _like: bool) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn dynamic_detail(&self, _dynamic_id: &str) -> Result<DynamicArticleDetail, SourceError> {
        Err(SourceError::Bilibili(BilibiliError::Api {
            code: -404,
            message: "原动态已不存在".into(),
        }))
    }
    async fn messages_unread(&self) -> Result<MessagesUnread, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn messages_reply(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn messages_at(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn messages_like(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn messages_system(&self, _cursor: Option<u64>) -> Result<MessagesPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn messages_read_system(&self, _cursor: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn ranking_board(&self, board: &str, page: u32) -> Result<FeedPage, SourceError> {
        self.recommended_feed(board, page, page).await
    }
    async fn ranking_board_with_issue(
        &self,
        board: &str,
        page: u32,
        _weekly_number: Option<u32>,
    ) -> Result<FeedPage, SourceError> {
        self.ranking_board(board, page).await
    }
    async fn weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, SourceError> {
        Ok(Vec::new())
    }
    async fn live_areas(&self) -> Result<Vec<LiveParentArea>, SourceError> {
        Ok(Vec::new())
    }
    async fn live_popular(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        Ok(LiveRoomsPage {
            items: Vec::new(),
            page,
            has_more: false,
        })
    }
    async fn live_popular_by_area(
        &self,
        page: u32,
        parent_area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        if parent_area_id == 0 {
            self.live_popular(page).await
        } else {
            Ok(LiveRoomsPage {
                items: Vec::new(),
                page,
                has_more: false,
            })
        }
    }
    async fn live_popular_by_area_and_sub(
        &self,
        page: u32,
        parent_area_id: u32,
        _area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        self.live_popular_by_area(page, parent_area_id).await
    }
    async fn live_followed(&self, _page: u32) -> Result<LiveRoomsPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn live_room_detail(&self, _room_id: u64) -> Result<LiveRoomDetail, SourceError> {
        Err(SourceError::PartNotFound)
    }
    async fn live_play_info(
        &self,
        _room_id: u64,
        _qn: Option<u32>,
    ) -> Result<LivePlayInfo, SourceError> {
        Err(SourceError::PartNotFound)
    }
    async fn live_danmu_info(&self, _room_id: u64) -> Result<LiveDanmuInfo, SourceError> {
        Err(SourceError::PartNotFound)
    }
    async fn live_send_danmaku(
        &self,
        _room_id: u64,
        _msg: &str,
        _color: Option<u32>,
        _mode: Option<u8>,
    ) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn report_heartbeat(
        &self,
        _bvid: &str,
        _aid: Option<u64>,
        _cid: u64,
        _played_time_sec: i64,
        _ended: bool,
    ) -> Result<bool, SourceError> {
        Ok(false)
    }
    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError>;
    async fn watch_later_add(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
    ) -> Result<(), SourceError>;
    async fn watch_later_remove(&self, aid: u64) -> Result<(), SourceError>;
    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError>;
    async fn watch_later_clear_all(&self) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_history_list(
        &self,
        max: Option<u64>,
        view_at: Option<u64>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError>;
    async fn cloud_history_remove(&self, aid: u64) -> Result<(), SourceError>;
    async fn cloud_history_list_filtered(
        &self,
        _history_type: &str,
        max: Option<u64>,
        view_at: Option<u64>,
        _cursor_business: Option<&str>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        self.cloud_history_list(max, view_at, page_size).await
    }
    async fn cloud_history_search(
        &self,
        _keyword: &str,
        _business: &str,
        _page: u32,
        _page_size: u32,
    ) -> Result<CloudHistorySearchPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_history_remove_kid(&self, kid: &str) -> Result<(), SourceError> {
        let normalized = miaobb_native_core::infrastructure::bilibili::normalize_history_kid(kid)?;
        if let Some(aid_str) = normalized.strip_prefix("archive_")
            && let Ok(aid) = aid_str.parse::<u64>()
        {
            return self.cloud_history_remove(aid).await;
        }
        Ok(())
    }
    async fn cloud_history_clear(&self) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_history_shadow_get(&self) -> Result<bool, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn cloud_history_shadow_set(&self, _paused: bool) -> Result<bool, SourceError> {
        Err(SourceError::NotAuthenticated)
    }
    async fn space_followings(
        &self,
        _mid: &str,
        page: u32,
        _page_size: u32,
        _keyword: Option<&str>,
    ) -> Result<SpaceRelationsPage, SourceError> {
        Ok(SpaceRelationsPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }
    async fn space_followers(
        &self,
        _mid: &str,
        page: u32,
        _page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        Ok(SpaceRelationsPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }
    async fn space_favorite_folders(
        &self,
        _mid: &str,
        page: u32,
        _page_size: u32,
    ) -> Result<SpaceFavoriteFoldersPage, SourceError> {
        Ok(SpaceFavoriteFoldersPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
            privacy_hidden: false,
        })
    }
    async fn space_coined_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items: Vec::new(),
            privacy_hidden: false,
        })
    }
    async fn space_liked_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items: Vec::new(),
            privacy_hidden: false,
        })
    }
    fn session(&self) -> Option<String>;
    fn logout(&self);
    /// Drops pooled HTTP sockets after an OS network handoff (e.g. Wi-Fi -> cellular).
    fn reset_network_connections(&self) {}
}

pub struct BilibiliSource {
    client: BilibiliClient,
    download_client: ResettableClient,
}

fn media_download_request(
    client: &reqwest::Client,
    url: &str,
    session: Option<&str>,
) -> Result<reqwest::RequestBuilder, SourceError> {
    let parsed = reqwest::Url::parse(url)
        .map_err(|_| SourceError::InsecureMediaUrl("invalid URL".into()))?;
    if !permits_secure_media_url(&parsed) {
        return Err(SourceError::InsecureMediaUrl(
            parsed.host_str().unwrap_or("missing host").into(),
        ));
    }
    let mut request = client
        .get(url)
        .header("Referer", "https://www.bilibili.com/")
        .header("Origin", "https://www.bilibili.com");
    if let Some(session) = session
        && permits_bilibili_cookie(&parsed)
    {
        request = request.header(reqwest::header::COOKIE, session);
    }
    Ok(request)
}

impl BilibiliSource {
    pub fn new(session: Option<&str>) -> Result<Self, SourceError> {
        Self::with_client(BilibiliClient::with_session(session)?)
    }

    pub fn with_client(client: BilibiliClient) -> Result<Self, SourceError> {
        Ok(Self {
            client,
            download_client: ResettableClient::new(|| {
                webpki_client_builder()
                    .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
                    .connect_timeout(std::time::Duration::from_secs(10))
                    .read_timeout(std::time::Duration::from_secs(30))
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        if attempt.previous().len() < 10 && permits_secure_media_url(attempt.url())
                        {
                            attempt.follow()
                        } else {
                            attempt.stop()
                        }
                    }))
                    .build()
            })?,
        })
    }

    async fn stream(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        let cid = part_id
            .parse::<u64>()
            .map_err(|_| SourceError::PartNotFound)?;
        let signer = self.client.get_wbi_signer().await?;
        let stream = self
            .client
            .get_progressive_stream(video_id, cid, quality, &signer)
            .await?;
        let ordered = prioritize_cdn_urls(&stream.url, &stream.backup_urls);
        let primary_url = ordered.first().cloned().unwrap_or(stream.url);
        let backup_urls = ordered.into_iter().skip(1).collect::<Vec<_>>();
        let cookie_header = std::iter::once(&primary_url)
            .chain(backup_urls.iter())
            .any(|candidate| {
                reqwest::Url::parse(candidate)
                    .ok()
                    .is_some_and(|parsed| permits_bilibili_cookie(&parsed))
            })
            .then(|| self.session())
            .flatten();
        Ok(PlayableStream {
            url: primary_url,
            backup_urls,
            content_type: "video/mp4".into(),
            cookie_header,
            referer: None,
            bytes: None,
            quality: stream.quality,
        })
    }
}

#[async_trait]
impl SourceAdapter for BilibiliSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(self.client.start_qr_login().await?)
    }

    async fn poll_login(&self, key: &str) -> Result<LoginState, SourceError> {
        match self.client.poll_qr_login(key).await? {
            LoginPollState::Waiting => Ok(LoginState::Waiting),
            LoginPollState::Scanned => Ok(LoginState::Scanned),
            LoginPollState::Expired => Ok(LoginState::Expired),
            LoginPollState::Authenticated { .. } => {
                let user = self
                    .current_user()
                    .await?
                    .ok_or(SourceError::NotAuthenticated)?;
                Ok(LoginState::Authenticated(user))
            }
        }
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(self.client.current_user().await?.map(|user| SourceUser {
            id: user.id,
            name: user.name,
            avatar_url: user.avatar_url,
        }))
    }

    async fn search(&self, query: &str, page: u32) -> Result<SearchPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self.client.search_videos(query, page, &signer).await?)
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        self.detail_with_options(video_id, true).await
    }

    async fn detail_with_options(
        &self,
        video_id: &str,
        include_relation: bool,
    ) -> Result<VideoDetail, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        let mut detail = self.client.get_video_detail(video_id, &signer).await?;
        if include_relation && detail.relation.is_none() {
            let relation = self
                .client
                .video_relation(&detail.summary.bvid, detail.author_id.as_deref())
                .await;
            detail.relation = Some(relation);
        }
        Ok(detail)
    }

    async fn video_relation(
        &self,
        video_id: &str,
        author_id: Option<&str>,
    ) -> Result<VideoRelation, SourceError> {
        Ok(self.client.video_relation(video_id, author_id).await)
    }

    async fn playable(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        self.stream(video_id, part_id, quality).await
    }

    async fn playback_sources(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
    ) -> Result<PlaybackSources, SourceError> {
        self.playback_sources_with_options(video_id, part_id, quality, audio_quality, true)
            .await
    }

    async fn playback_sources_with_options(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
    ) -> Result<PlaybackSources, SourceError> {
        self.playback_sources_with_codecs(video_id, part_id, quality, audio_quality, allow_flac, true)
            .await
    }

    async fn playback_sources_with_codecs(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
        allow_hevc: bool,
    ) -> Result<PlaybackSources, SourceError> {
        self.playback_sources_for_request(
            video_id,
            part_id,
            quality,
            audio_quality,
            allow_flac,
            allow_hevc,
            None,
        )
        .await
    }

    async fn playback_sources_for_request(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
        allow_hevc: bool,
        ep_id: Option<u64>,
    ) -> Result<PlaybackSources, SourceError> {
        let cid = part_id
            .parse::<u64>()
            .map_err(|_| SourceError::PartNotFound)?;
        let mut resolved_ep_id = ep_id
            .filter(|&v| v > 0)
            .or_else(|| self.client.lookup_pgc_ep_id(video_id, cid));
        if resolved_ep_id.is_none() && parse_pgc_season_id(video_id).is_some() {
            let detail = self.detail(video_id).await?;
            resolved_ep_id = detail.pgc.map(|meta| meta.ep_id).filter(|&v| v > 0);
        }
        let custom_referer = resolved_ep_id
            .map(|ep| format!("https://www.bilibili.com/bangumi/play/ep{ep}"));
        let (resolved_play_url, is_preview, signer_opt) = if let Some(ep) = resolved_ep_id {
            let pgc = self.client.get_pgc_play_url(ep, cid, quality).await?;
            (pgc.resolved, pgc.is_preview, None)
        } else {
            let signer = self.client.get_wbi_signer().await?;
            let resolved = self
                .client
                .get_play_url(video_id, cid, quality, &signer)
                .await?;
            (resolved, false, Some(signer))
        };
        let wrap = |stream: miaobb_native_core::domain::catalog::MediaStream,
                    default_content_type: &str| {
            let ordered = prioritize_cdn_urls(&stream.url, &stream.backup_urls);
            let primary_url = ordered.first().cloned().unwrap_or(stream.url);
            let backup_urls = ordered.into_iter().skip(1).collect::<Vec<_>>();
            let cookie_header = std::iter::once(&primary_url)
                .chain(backup_urls.iter())
                .any(|candidate| {
                    reqwest::Url::parse(candidate)
                        .ok()
                        .is_some_and(|parsed| permits_bilibili_cookie(&parsed))
                })
                .then(|| self.session())
                .flatten();
            let content_type = if stream.mime_type.trim().is_empty() {
                default_content_type.to_owned()
            } else {
                stream.mime_type
            };
            PlayableStream {
                url: primary_url,
                backup_urls,
                content_type,
                cookie_header,
                referer: custom_referer.clone(),
                bytes: None,
                quality: stream.quality,
            }
        };
        let wrap_progressive = |stream: miaobb_native_core::domain::catalog::MediaStream| {
            let q = stream.quality;
            PlaybackSources {
                video: wrap(stream, "video/mp4"),
                audio: None,
                selection: miaobb_contracts::generated::MediaQualitySelection {
                    video_quality: q,
                    video_qualities: vec![q],
                    ..Default::default()
                },
                stream_info: None,
                is_preview,
            }
        };
        match resolved_play_url {
            ResolvedPlayUrl::Progressive(stream) => Ok(wrap_progressive(stream)),
            ResolvedPlayUrl::Dash(streams) => {
                let mut selection = miaobb_contracts::generated::MediaQualitySelection {
                    video_qualities: streams
                        .video
                        .iter()
                        .filter(|s| supported_video_codec_with_options(&s.codecs, allow_hevc))
                        .map(|s| s.quality)
                        .collect(),
                    audio_qualities: streams
                        .audio
                        .iter()
                        .filter(|s| supported_audio_codec(&s.codecs, s.quality, allow_flac))
                        .map(|s| s.quality)
                        .collect(),
                    ..Default::default()
                };
                selection.video_qualities.sort_unstable();
                selection.video_qualities.dedup();
                selection
                    .audio_qualities
                    .sort_unstable_by_key(|&q| audio_quality_rank(q));
                selection.audio_qualities.dedup();
                match select_playback_tracks_with_codecs(
                    streams,
                    quality,
                    audio_quality,
                    allow_flac,
                    allow_hevc,
                ) {
                    Ok((video, audio)) => {
                        selection.video_quality = video.quality;
                        selection.audio_quality = audio.quality;
                        let stream_info = Some(build_stream_info(&video, &audio));
                        Ok(PlaybackSources {
                            video: wrap(video, "video/mp4"),
                            audio: Some(wrap(audio, "audio/mp4")),
                            selection,
                            stream_info,
                            is_preview,
                        })
                    }
                    Err(SourceError::UnsupportedCodec) => {
                        if let Some(signer) = signer_opt {
                            match self
                                .client
                                .get_progressive_stream(video_id, cid, quality, &signer)
                                .await
                            {
                                Ok(progressive) => Ok(wrap_progressive(progressive)),
                                Err(_) => Err(SourceError::UnsupportedCodec),
                            }
                        } else {
                            Err(SourceError::UnsupportedCodec)
                        }
                    }
                    Err(err) => Err(err),
                }
            }
        }
    }

    async fn pgc_follow(&self, season_id: u64, follow: bool) -> Result<bool, SourceError> {
        Ok(self.client.pgc_follow(season_id, follow).await?)
    }

    async fn pgc_follow_list(
        &self,
        vmid: &str,
        follow_type: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        Ok(self
            .client
            .pgc_follow_list(vmid, follow_type, page, page_size)
            .await?)
    }

    async fn pgc_follow_list_filtered(
        &self,
        vmid: &str,
        follow_type: u8,
        follow_status: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        Ok(self
            .client
            .pgc_follow_list_filtered(vmid, follow_type, follow_status, page, page_size)
            .await?)
    }

    async fn pgc_follow_status_update(
        &self,
        season_id: u64,
        status: u8,
    ) -> Result<u8, SourceError> {
        Ok(self.client.pgc_follow_status_update(season_id, status).await?)
    }

    async fn pgc_timeline(
        &self,
        timeline_type: u8,
        before: u8,
        after: u8,
        force_refresh: bool,
    ) -> Result<PgcTimelineResult, SourceError> {
        Ok(self
            .client
            .pgc_timeline(timeline_type, before, after, force_refresh)
            .await?)
    }

    async fn video_ai_summary(
        &self,
        bvid: &str,
        cid: u64,
        up_mid: Option<&str>,
    ) -> Result<VideoAiSummary, SourceError> {
        Ok(self.client.video_ai_summary(bvid, cid, up_mid).await?)
    }

    async fn comments_emote_panel(
        &self,
        business: &str,
    ) -> Result<EmotePanelResult, SourceError> {
        Ok(self.client.comments_emote_panel(business).await?)
    }

    async fn search_pgc(
        &self,
        keyword: &str,
        search_type: &str,
        page: u32,
    ) -> Result<SearchPgcPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self
            .client
            .search_pgc(keyword, search_type, page, &signer)
            .await?)
    }

    async fn search_live_rooms(
        &self,
        keyword: &str,
        page: u32,
    ) -> Result<SearchLiveRoomsPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self.client.search_live_rooms(keyword, page, &signer).await?)
    }

    async fn resolve_short_link(&self, raw_url: &str) -> Result<ResolvedShortLink, SourceError> {
        Ok(self.client.resolve_short_link(raw_url).await?)
    }

    async fn download_audio(
        &self,
        video_id: &str,
        part_id: &str,
        observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        let cid = part_id
            .parse::<u64>()
            .map_err(|_| SourceError::PartNotFound)?;
        let signer = self.client.get_wbi_signer().await?;
        let streams = self
            .client
            .get_play_streams(video_id, cid, 80, &signer)
            .await?;
        // Prefer compact stereo AAC tracks for offline vocal separation downloads.
        let stream = streams
            .audio
            .into_iter()
            .filter(|stream| supported_audio_codec(&stream.codecs, stream.quality, false))
            .max_by_key(|stream| (audio_quality_rank(stream.quality), u8::from(stream.codecs == "mp4a.40.2")))
            .ok_or(SourceError::PartNotFound)?;
        let session = self.session();
        let urls = prioritize_cdn_urls(&stream.url, &stream.backup_urls);
        download_audio_bytes(&urls, observer, |url| {
            media_download_request(&self.download_client.current(), url, session.as_deref())
        })
        .await
    }

    async fn download_audio_to(
        &self,
        video_id: &str,
        part_id: &str,
        path: &Path,
        observer: Option<DownloadObserver>,
    ) -> Result<u64, SourceError> {
        let cid = part_id
            .parse::<u64>()
            .map_err(|_| SourceError::PartNotFound)?;
        let signer = self.client.get_wbi_signer().await?;
        let streams = self
            .client
            .get_play_streams(video_id, cid, 80, &signer)
            .await?;
        let stream = streams
            .audio
            .into_iter()
            .filter(|stream| supported_audio_codec(&stream.codecs, stream.quality, false))
            .max_by_key(|stream| (audio_quality_rank(stream.quality), u8::from(stream.codecs == "mp4a.40.2")))
            .ok_or(SourceError::UnsupportedCodec)?;
        let session = self.session();
        let urls = prioritize_cdn_urls(&stream.url, &stream.backup_urls);
        download_audio_urls(&urls, path, observer, |url| {
            media_download_request(&self.download_client.current(), url, session.as_deref())
        })
        .await
    }

    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        Ok(self.client.recommended_feed(category, page, fresh_idx).await?)
    }

    async fn related_videos(&self, video_id: &str) -> Result<Vec<VideoSummary>, SourceError> {
        Ok(self.client.related_videos(video_id).await?)
    }

    async fn comments_main(
        &self,
        aid: u64,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(self.client.comments_main(aid, sort, next, offset).await?)
    }

    async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        Ok(self
            .client
            .comments_replies(aid, root, page, page_size)
            .await?)
    }

    async fn post_comment(
        &self,
        aid: u64,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        Ok(self.client.post_comment(aid, message, root, parent).await?)
    }

    async fn like_comment(&self, aid: u64, rpid: u64, liked: bool) -> Result<(), SourceError> {
        Ok(self.client.like_comment(aid, rpid, liked).await?)
    }

    async fn comments_main_typed(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(self
            .client
            .comments_main_typed(oid, reply_type, sort, next, offset)
            .await?)
    }

    async fn comments_main_typed_with_seek(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
        seek_rpid: Option<u64>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(self
            .client
            .comments_main_typed_with_seek(oid, reply_type, sort, next, offset, seek_rpid)
            .await?)
    }

    async fn comments_replies_typed(
        &self,
        oid: u64,
        reply_type: u32,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        Ok(self
            .client
            .comments_replies_typed(oid, reply_type, root, page, page_size)
            .await?)
    }

    async fn post_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        Ok(self
            .client
            .post_comment_typed(oid, reply_type, message, root, parent)
            .await?)
    }

    async fn like_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
        liked: bool,
    ) -> Result<(), SourceError> {
        Ok(self
            .client
            .like_comment_typed(oid, reply_type, rpid, liked)
            .await?)
    }

    async fn delete_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
    ) -> Result<(), SourceError> {
        Ok(self.client.delete_comment_typed(oid, reply_type, rpid).await?)
    }

    async fn interact_video(
        &self,
        video_id: &str,
        action: &str,
        multiply: u8,
        select_like: bool,
        target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError> {
        Ok(self
            .client
            .interact_video(video_id, action, multiply, select_like, target_mid)
            .await?)
    }

    async fn space_profile(&self, mid: &str) -> Result<SpaceProfile, SourceError> {
        Ok(self.client.space_profile(mid).await?)
    }

    async fn space_videos(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        order: &str,
        keyword: Option<&str>,
    ) -> Result<SpaceVideosPage, SourceError> {
        Ok(self
            .client
            .space_videos(mid, page, page_size, order, keyword)
            .await?)
    }

    async fn danmaku_list(&self, cid: u64) -> Result<Vec<DanmakuItem>, SourceError> {
        Ok(self.client.danmaku_list(cid).await?)
    }

    async fn search_hot(&self) -> Result<Vec<HotSearchItem>, SourceError> {
        Ok(self.client.search_hot().await?)
    }

    async fn search_suggest(&self, term: &str) -> Result<Vec<String>, SourceError> {
        Ok(self.client.search_suggest(term).await?)
    }

    async fn search_filtered(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
    ) -> Result<SearchPage, SourceError> {
        self.search_filtered_with_tid(query, page, order, duration, None)
            .await
    }

    async fn search_filtered_with_tid(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
    ) -> Result<SearchPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self
            .client
            .search_videos_with_tid(query, page, order, duration, tid, &signer)
            .await?)
    }

    async fn search_filtered_with_pubtime(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
        pubtime_range: Option<&str>,
    ) -> Result<SearchPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self
            .client
            .search_videos_with_filters(query, page, order, duration, tid, pubtime_range, &signer)
            .await?)
    }

    async fn search_users(&self, query: &str, page: u32) -> Result<SearchUsersPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self.client.search_users(query, page, &signer).await?)
    }

    async fn search_users_filtered(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        user_type: Option<u8>,
    ) -> Result<SearchUsersPage, SourceError> {
        let signer = self.client.get_wbi_signer().await?;
        Ok(self
            .client
            .search_users_filtered(query, page, order, user_type, &signer)
            .await?)
    }

    async fn cloud_favorite_folders(
        &self,
        up_mid: &str,
        rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, SourceError> {
        Ok(self.client.cloud_favorite_folders(up_mid, rid).await?)
    }

    async fn cloud_favorite_resources(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        Ok(self
            .client
            .cloud_favorite_resources(folder_id, page, page_size, keyword)
            .await?)
    }

    async fn cloud_favorite_resources_with_order(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
        order: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        Ok(self
            .client
            .cloud_favorite_resources_with_order(folder_id, page, page_size, keyword, order)
            .await?)
    }

    async fn cloud_favorite_deal(
        &self,
        aid: u64,
        add_folder_ids: &[u64],
        del_folder_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError> {
        Ok(self
            .client
            .cloud_favorite_deal(aid, add_folder_ids, del_folder_ids)
            .await?)
    }

    async fn cloud_favorite_create(
        &self,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        Ok(self
            .client
            .cloud_favorite_create(title, intro, is_private)
            .await?)
    }

    async fn cloud_favorite_edit(
        &self,
        folder_id: u64,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        Ok(self
            .client
            .cloud_favorite_edit(folder_id, title, intro, is_private)
            .await?)
    }

    async fn cloud_favorite_delete(&self, folder_id: u64) -> Result<(), SourceError> {
        Ok(self.client.cloud_favorite_delete(folder_id).await?)
    }

    async fn cloud_favorite_subscribe(&self, folder_id: u64) -> Result<(), SourceError> {
        Ok(self.client.cloud_favorite_subscribe(folder_id).await?)
    }

    async fn cloud_favorite_unsubscribe(&self, folder_id: u64) -> Result<(), SourceError> {
        Ok(self.client.cloud_favorite_unsubscribe(folder_id).await?)
    }

    async fn cloud_favorite_clean_invalid(&self, folder_id: u64) -> Result<(), SourceError> {
        Ok(self.client.cloud_favorite_clean_invalid(folder_id).await?)
    }

    async fn cloud_favorite_move_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), SourceError> {
        Ok(self
            .client
            .cloud_favorite_move_resources(src_folder_id, target_folder_id, aids)
            .await?)
    }

    async fn cloud_favorite_copy_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), SourceError> {
        Ok(self
            .client
            .cloud_favorite_copy_resources(src_folder_id, target_folder_id, aids)
            .await?)
    }

    async fn send_danmaku(
        &self,
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        Ok(self.client.send_danmaku(request).await?)
    }

    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError> {
        Ok(self.client.subtitle_tracks(bvid, aid, cid).await?)
    }

    async fn video_chapters(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoChaptersPage, SourceError> {
        Ok(self.client.video_chapters(bvid, aid, cid).await?)
    }

    async fn video_cloud_progress(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<Option<VideoCloudProgress>, SourceError> {
        Ok(self.client.video_cloud_progress(bvid, aid, cid).await?)
    }

    async fn relation_tags(&self) -> Result<Vec<RelationTag>, SourceError> {
        Ok(self.client.relation_tags().await?)
    }

    async fn relation_tag_members(
        &self,
        tag_id: i64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        Ok(self.client.relation_tag_members(tag_id, page, page_size).await?)
    }

    async fn relation_user_tags(&self, fid: &str) -> Result<Vec<i64>, SourceError> {
        Ok(self.client.relation_user_tags(fid).await?)
    }

    async fn relation_set_user_tags(
        &self,
        fid: &str,
        tag_ids: &[i64],
    ) -> Result<Vec<i64>, SourceError> {
        Ok(self.client.relation_set_user_tags(fid, tag_ids).await?)
    }

    async fn relation_create_tag(&self, name: &str) -> Result<RelationTag, SourceError> {
        Ok(self.client.relation_create_tag(name).await?)
    }

    async fn relation_rename_tag(
        &self,
        tag_id: i64,
        name: &str,
    ) -> Result<(), SourceError> {
        Ok(self.client.relation_rename_tag(tag_id, name).await?)
    }

    async fn relation_delete_tag(&self, tag_id: i64) -> Result<(), SourceError> {
        Ok(self.client.relation_delete_tag(tag_id).await?)
    }

    async fn video_videoshot(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoShotData, SourceError> {
        Ok(self.client.video_videoshot(bvid, aid, cid).await?)
    }

    async fn video_tags(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
    ) -> Result<Vec<VideoTag>, SourceError> {
        Ok(self.client.video_tags(bvid, aid).await?)
    }

    async fn fetch_subtitle_cues(&self, url: &str) -> Result<Vec<SubtitleCue>, SourceError> {
        Ok(self.client.fetch_subtitle_cues(url).await?)
    }

    async fn delete_comment(&self, aid: u64, rpid: u64) -> Result<(), SourceError> {
        Ok(self.client.delete_comment(aid, rpid).await?)
    }

    async fn following_feed(
        &self,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError> {
        Ok(self.client.following_feed(offset, host_mid).await?)
    }

    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        Ok(self.client.following_portal().await?)
    }

    async fn following_portal_full(&self) -> Result<FollowingPortalResult, SourceError> {
        Ok(self.client.following_portal_full().await?)
    }

    async fn space_collections(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionsPage, SourceError> {
        Ok(self.client.space_collections(mid, page, page_size).await?)
    }

    async fn space_collection_archives(
        &self,
        mid: &str,
        kind: &str,
        id: u64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionArchivesPage, SourceError> {
        Ok(self
            .client
            .space_collection_archives(mid, kind, id, page, page_size)
            .await?)
    }

    async fn space_dynamics(
        &self,
        mid: &str,
        offset: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(self.client.space_dynamics(mid, offset).await?)
    }

    async fn following_dynamic_feed(
        &self,
        feed_type: &str,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(self
            .client
            .following_dynamic_feed(feed_type, offset, host_mid)
            .await?)
    }

    async fn dynamic_like(&self, dynamic_id: &str, like: bool) -> Result<(), SourceError> {
        Ok(self.client.dynamic_like(dynamic_id, like).await?)
    }

    async fn dynamic_detail(&self, dynamic_id: &str) -> Result<DynamicArticleDetail, SourceError> {
        Ok(self.client.dynamic_detail(dynamic_id).await?)
    }

    async fn messages_unread(&self) -> Result<MessagesUnread, SourceError> {
        Ok(self.client.messages_unread().await?)
    }

    async fn messages_reply(
        &self,
        cursor_id: Option<u64>,
        cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(self.client.messages_reply(cursor_id, cursor_time).await?)
    }

    async fn messages_at(
        &self,
        cursor_id: Option<u64>,
        cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(self.client.messages_at(cursor_id, cursor_time).await?)
    }

    async fn messages_like(
        &self,
        cursor_id: Option<u64>,
        cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(self.client.messages_like(cursor_id, cursor_time).await?)
    }

    async fn messages_system(&self, cursor: Option<u64>) -> Result<MessagesPage, SourceError> {
        Ok(self.client.messages_system(cursor).await?)
    }
    async fn messages_read_system(&self, cursor: u64) -> Result<(), SourceError> {
        Ok(self.client.messages_read_system(cursor).await?)
    }

    async fn ranking_board(&self, board: &str, page: u32) -> Result<FeedPage, SourceError> {
        Ok(self.client.ranking_board(board, page).await?)
    }

    async fn ranking_board_with_issue(
        &self,
        board: &str,
        page: u32,
        weekly_number: Option<u32>,
    ) -> Result<FeedPage, SourceError> {
        Ok(self
            .client
            .ranking_board_with_issue(board, page, weekly_number)
            .await?)
    }

    async fn weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, SourceError> {
        Ok(self.client.weekly_series_list().await?)
    }

    async fn live_areas(&self) -> Result<Vec<LiveParentArea>, SourceError> {
        Ok(self.client.live_areas().await?)
    }

    async fn live_popular(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        Ok(self.client.live_popular(page).await?)
    }

    async fn live_popular_by_area(
        &self,
        page: u32,
        parent_area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        Ok(self
            .client
            .live_popular_by_area(page, parent_area_id)
            .await?)
    }

    async fn live_popular_by_area_and_sub(
        &self,
        page: u32,
        parent_area_id: u32,
        area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        Ok(self
            .client
            .live_popular_by_area_and_sub(page, parent_area_id, area_id)
            .await?)
    }

    async fn live_followed(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        Ok(self.client.live_followed(page).await?)
    }

    async fn live_room_detail(&self, room_id: u64) -> Result<LiveRoomDetail, SourceError> {
        Ok(self.client.live_room_detail(room_id).await?)
    }

    async fn live_play_info(
        &self,
        room_id: u64,
        qn: Option<u32>,
    ) -> Result<LivePlayInfo, SourceError> {
        Ok(self.client.live_play_info(room_id, qn).await?)
    }

    async fn live_danmu_info(&self, room_id: u64) -> Result<LiveDanmuInfo, SourceError> {
        Ok(self.client.live_danmu_info(room_id).await?)
    }

    async fn live_send_danmaku(
        &self,
        room_id: u64,
        msg: &str,
        color: Option<u32>,
        mode: Option<u8>,
    ) -> Result<(), SourceError> {
        Ok(self.client.live_send_danmaku(room_id, msg, color, mode).await?)
    }

    async fn report_heartbeat(
        &self,
        bvid: &str,
        aid: Option<u64>,
        cid: u64,
        played_time_sec: i64,
        ended: bool,
    ) -> Result<bool, SourceError> {
        Ok(self
            .client
            .report_heartbeat(bvid, aid, cid, played_time_sec, ended)
            .await?)
    }

    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError> {
        Ok(self.client.watch_later_list().await?)
    }

    async fn watch_later_add(
        &self,
        bvid: Option<&str>,
        aid: Option<u64>,
    ) -> Result<(), SourceError> {
        Ok(self.client.watch_later_add(bvid, aid).await?)
    }

    async fn watch_later_remove(&self, aid: u64) -> Result<(), SourceError> {
        Ok(self.client.watch_later_remove(aid).await?)
    }

    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError> {
        Ok(self.client.watch_later_clear_viewed().await?)
    }

    async fn watch_later_clear_all(&self) -> Result<(), SourceError> {
        Ok(self.client.watch_later_clear_all().await?)
    }

    async fn cloud_history_list(
        &self,
        max: Option<u64>,
        view_at: Option<u64>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        Ok(self
            .client
            .cloud_history_list(max, view_at, page_size)
            .await?)
    }

    async fn cloud_history_remove(&self, aid: u64) -> Result<(), SourceError> {
        Ok(self.client.cloud_history_remove(aid).await?)
    }

    async fn cloud_history_list_filtered(
        &self,
        history_type: &str,
        max: Option<u64>,
        view_at: Option<u64>,
        cursor_business: Option<&str>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        Ok(self
            .client
            .cloud_history_list_filtered(history_type, max, view_at, cursor_business, page_size)
            .await?)
    }

    async fn cloud_history_search(
        &self,
        keyword: &str,
        business: &str,
        page: u32,
        page_size: u32,
    ) -> Result<CloudHistorySearchPage, SourceError> {
        Ok(self
            .client
            .cloud_history_search(keyword, business, page, page_size)
            .await?)
    }

    async fn cloud_history_remove_kid(&self, kid: &str) -> Result<(), SourceError> {
        Ok(self.client.cloud_history_remove_kid(kid).await?)
    }

    async fn cloud_history_clear(&self) -> Result<(), SourceError> {
        Ok(self.client.cloud_history_clear().await?)
    }

    async fn cloud_history_shadow_get(&self) -> Result<bool, SourceError> {
        Ok(self.client.cloud_history_shadow_get().await?)
    }

    async fn cloud_history_shadow_set(&self, paused: bool) -> Result<bool, SourceError> {
        Ok(self.client.cloud_history_shadow_set(paused).await?)
    }

    async fn space_followings(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<SpaceRelationsPage, SourceError> {
        Ok(self
            .client
            .space_followings(mid, page, page_size, keyword)
            .await?)
    }

    async fn space_followers(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        Ok(self.client.space_followers(mid, page, page_size).await?)
    }

    async fn space_favorite_folders(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceFavoriteFoldersPage, SourceError> {
        Ok(self
            .client
            .space_favorite_folders(mid, page, page_size)
            .await?)
    }

    async fn space_coined_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        Ok(self.client.space_coined_videos(mid).await?)
    }

    async fn space_liked_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        Ok(self.client.space_liked_videos(mid).await?)
    }

    fn session(&self) -> Option<String> {
        self.client.session()
    }

    fn logout(&self) {
        self.client.clear_session();
    }

    fn reset_network_connections(&self) {
        self.client.reset_network_connections();
        let _ = self.download_client.reset();
    }
}

async fn open_download_stream(
    url: &str,
    request: &impl Fn(&str) -> Result<reqwest::RequestBuilder, SourceError>,
) -> Result<(reqwest::Response, bool, Option<u64>), SourceError> {
    let chunk_size = UPSTREAM_BOUNDED_CHUNK_BYTES;
    let mut use_bounded = host_prefers_bounded_range(url);
    let initial_range = if use_bounded {
        format!("bytes=0-{}", chunk_size - 1)
    } else {
        "bytes=0-".to_owned()
    };
    let mut response = request(url)?
        .header(reqwest::header::RANGE, initial_range)
        .send()
        .await?;
    if !use_bounded && should_retry_bounded_range(response.status()) {
        use_bounded = true;
        response = request(url)?
            .header(reqwest::header::RANGE, format!("bytes=0-{}", chunk_size - 1))
            .send()
            .await?;
    }
    let response = response.error_for_status()?;
    let total = if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range_header)
            .and_then(|cr| cr.total)
            .or_else(|| response.content_length())
    } else {
        use_bounded = false;
        response.content_length()
    };
    Ok((response, use_bounded, total))
}

async fn download_audio_bytes(
    urls: &[String],
    observer: Option<DownloadObserver>,
    request: impl Fn(&str) -> Result<reqwest::RequestBuilder, SourceError>,
) -> Result<Vec<u8>, SourceError> {
    let mut last = SourceError::PartNotFound;
    for url in urls {
        if observer.as_ref().is_some_and(|callback| !callback(0, None)) {
            return Err(SourceError::Cancelled);
        }
        let attempt = async {
            let (mut response, use_bounded, total) = open_download_stream(url, &request).await?;
            let mut bytes = Vec::with_capacity(total.unwrap_or_default().min(32 * 1024 * 1024) as usize);
            let chunk_size = UPSTREAM_BOUNDED_CHUNK_BYTES;
            loop {
                while let Some(chunk) = response.chunk().await? {
                    bytes.extend_from_slice(&chunk);
                    if observer
                        .as_ref()
                        .is_some_and(|callback| !callback(bytes.len() as u64, total))
                    {
                        return Err(SourceError::Cancelled);
                    }
                }
                let downloaded = bytes.len() as u64;
                let Some(expected) = total else {
                    break;
                };
                if !use_bounded || downloaded >= expected {
                    break;
                }
                let next_end = downloaded.saturating_add(chunk_size - 1).min(expected - 1);
                let next_resp = request(url)?
                    .header(reqwest::header::RANGE, format!("bytes={downloaded}-{next_end}"))
                    .send()
                    .await?
                    .error_for_status()?;
                if next_resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                    return Err(SourceError::Io(std::io::Error::other(
                        "unexpected non-206 continuation response",
                    )));
                }
                response = next_resp;
            }
            if total.is_some_and(|expected| expected != bytes.len() as u64) {
                return Err(SourceError::Io(std::io::Error::other(
                    "incomplete source download",
                )));
            }
            if bytes.is_empty() {
                return Err(SourceError::Io(std::io::Error::other("empty source audio")));
            }
            Ok(bytes)
        }
        .await;
        match attempt {
            Ok(bytes) => return Ok(bytes),
            Err(SourceError::Cancelled) => return Err(SourceError::Cancelled),
            Err(error) => last = error,
        }
    }
    Err(last)
}

// A failed CDN must not discard an otherwise valid media request. Each
// attempt uses a fresh file; cancellation never advances to a backup download.
async fn download_audio_urls(
    urls: &[String],
    path: &Path,
    observer: Option<DownloadObserver>,
    request: impl Fn(&str) -> Result<reqwest::RequestBuilder, SourceError>,
) -> Result<u64, SourceError> {
    let mut last = SourceError::PartNotFound;
    for url in urls {
        if observer.as_ref().is_some_and(|callback| !callback(0, None)) {
            return Err(SourceError::Cancelled);
        }
        let attempt = async {
            let (response, use_bounded, total) = open_download_stream(url, &request).await?;
            if use_bounded {
                download_chunked_response_to(response, url, total, path, observer.clone(), &request)
                    .await
            } else {
                download_response_to(response, path, observer.clone()).await
            }
        }
        .await;
        match attempt {
            Ok(bytes) => return Ok(bytes),
            Err(SourceError::Cancelled) => return Err(SourceError::Cancelled),
            Err(error) => last = error,
        }
    }
    Err(last)
}

async fn download_chunked_response_to(
    mut response: reqwest::Response,
    url: &str,
    total: Option<u64>,
    path: &Path,
    observer: Option<DownloadObserver>,
    request: &impl Fn(&str) -> Result<reqwest::RequestBuilder, SourceError>,
) -> Result<u64, SourceError> {
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await?;
    let chunk_size = UPSTREAM_BOUNDED_CHUNK_BYTES;
    let result = async {
        let mut downloaded = 0_u64;
        let mut cancellation_check = tokio::time::interval(std::time::Duration::from_millis(200));
        loop {
            loop {
                let next = response.chunk();
                tokio::pin!(next);
                let chunk = loop {
                    tokio::select! {
                        value = &mut next => break value?,
                        _ = cancellation_check.tick() => {
                            if observer.as_ref().is_some_and(|callback| !callback(downloaded, total)) {
                                return Err(SourceError::Cancelled);
                            }
                        }
                    }
                };
                let Some(chunk) = chunk else { break; };
                if observer
                    .as_ref()
                    .is_some_and(|callback| !callback(downloaded, total))
                {
                    return Err(SourceError::Cancelled);
                }
                file.write_all(&chunk).await?;
                downloaded += chunk.len() as u64;
            }
            let Some(expected) = total else {
                break;
            };
            if downloaded >= expected {
                break;
            }
            let next_end = downloaded.saturating_add(chunk_size - 1).min(expected - 1);
            let next_resp = request(url)?
                .header(reqwest::header::RANGE, format!("bytes={downloaded}-{next_end}"))
                .send()
                .await?
                .error_for_status()?;
            if next_resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                return Err(SourceError::Io(std::io::Error::other(
                    "unexpected non-206 continuation response",
                )));
            }
            response = next_resp;
        }
        if total.is_some_and(|expected| expected != downloaded) {
            return Err(SourceError::Io(std::io::Error::other(
                "incomplete source download",
            )));
        }
        if downloaded == 0 {
            return Err(SourceError::Io(std::io::Error::other("empty source audio")));
        }
        if observer
            .as_ref()
            .is_some_and(|callback| !callback(downloaded, total))
        {
            return Err(SourceError::Cancelled);
        }
        file.sync_all().await?;
        Ok(downloaded)
    }
    .await;
    drop(file);
    if result.is_err() {
        let _ = tokio::fs::remove_file(path).await;
    }
    result
}

async fn download_response_to(
    mut response: reqwest::Response,
    path: &Path,
    observer: Option<DownloadObserver>,
) -> Result<u64, SourceError> {
    let total = response.content_length();
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await?;
    let result = async {
        let mut downloaded = 0_u64;
        let mut cancellation_check = tokio::time::interval(std::time::Duration::from_millis(200));
        loop {
            let next = response.chunk();
            tokio::pin!(next);
            let chunk = loop {
                tokio::select! {
                    value = &mut next => break value?,
                    _ = cancellation_check.tick() => {
                        if observer.as_ref().is_some_and(|callback| !callback(downloaded, total)) { return Err(SourceError::Cancelled); }
                    }
                }
            };
            let Some(chunk) = chunk else { break; };
            if observer
                .as_ref()
                .is_some_and(|callback| !callback(downloaded, total))
            {
                return Err(SourceError::Cancelled);
            }
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
        }
        if total.is_some_and(|expected| expected != downloaded) {
            return Err(SourceError::Io(std::io::Error::other(
                "incomplete source download",
            )));
        }
        if downloaded == 0 {
            return Err(SourceError::Io(std::io::Error::other("empty source audio")));
        }
        if observer
            .as_ref()
            .is_some_and(|callback| !callback(downloaded, total))
        {
            return Err(SourceError::Cancelled);
        }
        file.sync_all().await?;
        Ok(downloaded)
    }
    .await;
    drop(file);
    if result.is_err() {
        let _ = tokio::fs::remove_file(path).await;
    }
    result
}

fn supported_video_codec_with_options(codec: &str, allow_hevc: bool) -> bool {
    if codec.starts_with("avc1.") {
        return true;
    }
    allow_hevc && (codec.starts_with("hev1.") || codec.starts_with("hvc1."))
}

fn is_flac_codec(codec: &str) -> bool {
    codec.eq_ignore_ascii_case("flac")
}

fn is_dolby_or_multichannel_codec(codec: &str) -> bool {
    let lower = codec.to_ascii_lowercase();
    lower.starts_with("ec-3")
        || lower.starts_with("ac-3")
        || lower.contains("atmos")
        || lower.contains("dolby")
}

fn supported_audio_codec(codec: &str, quality: u32, allow_flac: bool) -> bool {
    if codec == "mp4a.40.2" || codec == "mp4a.40.5" {
        return true;
    }
    if allow_flac && (quality == AUDIO_QUALITY_FLAC || is_flac_codec(codec)) {
        return !is_dolby_or_multichannel_codec(codec);
    }
    false
}

fn video_codec_label(codec: &str) -> String {
    if codec.starts_with("avc1.") {
        "H.264 (AVC)".into()
    } else if codec.starts_with("hev1.") || codec.starts_with("hvc1.") {
        "H.265 (HEVC)".into()
    } else {
        codec.to_owned()
    }
}

fn audio_codec_label(codec: &str, quality: u32) -> String {
    if quality == AUDIO_QUALITY_FLAC || is_flac_codec(codec) {
        "Hi-Res FLAC".into()
    } else if codec == "mp4a.40.2" {
        "AAC-LC".into()
    } else if codec == "mp4a.40.5" {
        "HE-AAC".into()
    } else {
        codec.to_owned()
    }
}

fn build_stream_info(
    video: &miaobb_native_core::domain::catalog::MediaStream,
    audio: &miaobb_native_core::domain::catalog::MediaStream,
) -> MediaStreamInfo {
    MediaStreamInfo {
        video_quality: video.quality,
        video_codec: video.codecs.clone(),
        video_codec_label: video_codec_label(&video.codecs),
        video_width: video.width,
        video_height: video.height,
        fps: parse_frame_rate(&video.frame_rate),
        video_bitrate_kbps: (video.bandwidth / 1_000).min(u64::from(u32::MAX)) as u32,
        audio_quality: audio.quality,
        audio_codec: audio.codecs.clone(),
        audio_codec_label: audio_codec_label(&audio.codecs, audio.quality),
        audio_bitrate_kbps: (audio.bandwidth / 1_000).min(u64::from(u32::MAX)) as u32,
    }
}

#[cfg(test)]
fn select_playback_tracks(
    streams: miaobb_native_core::domain::catalog::PlayStreams,
    quality: u32,
    audio_quality: Option<u32>,
) -> Result<
    (
        miaobb_native_core::domain::catalog::MediaStream,
        miaobb_native_core::domain::catalog::MediaStream,
    ),
    SourceError,
> {
    select_playback_tracks_with_options(streams, quality, audio_quality, true)
}

#[cfg(test)]
fn select_playback_tracks_with_options(
    streams: miaobb_native_core::domain::catalog::PlayStreams,
    quality: u32,
    audio_quality: Option<u32>,
    allow_flac: bool,
) -> Result<
    (
        miaobb_native_core::domain::catalog::MediaStream,
        miaobb_native_core::domain::catalog::MediaStream,
    ),
    SourceError,
> {
    select_playback_tracks_with_codecs(streams, quality, audio_quality, allow_flac, true)
}

fn select_playback_tracks_with_codecs(
    streams: miaobb_native_core::domain::catalog::PlayStreams,
    quality: u32,
    audio_quality: Option<u32>,
    allow_flac: bool,
    allow_hevc: bool,
) -> Result<
    (
        miaobb_native_core::domain::catalog::MediaStream,
        miaobb_native_core::domain::catalog::MediaStream,
    ),
    SourceError,
> {
    let mut video: Vec<_> = streams
        .video
        .into_iter()
        .filter(|s| supported_video_codec_with_options(&s.codecs, allow_hevc))
        .collect();
    video.sort_by_key(|s| (s.quality, u8::from(s.codecs.starts_with("avc1.")), s.bandwidth));
    if video.is_empty() {
        return Err(SourceError::UnsupportedCodec);
    }
    let selected = video
        .iter()
        .rposition(|s| s.quality <= quality)
        .unwrap_or(0);
    let video = video.remove(selected);

    let mut audio: Vec<_> = streams
        .audio
        .into_iter()
        .filter(|s| supported_audio_codec(&s.codecs, s.quality, allow_flac))
        .collect();
    audio.sort_by_key(|s| {
        (
            audio_quality_rank(s.quality),
            u8::from(s.codecs == "mp4a.40.2"),
            s.bandwidth,
        )
    });
    if audio.is_empty() {
        return Err(SourceError::UnsupportedCodec);
    }
    let requested_rank = audio_quality
        .filter(|q| *q != 0)
        .map(audio_quality_rank)
        .unwrap_or(u32::MAX);
    let selected = audio
        .iter()
        .rposition(|s| audio_quality_rank(s.quality) <= requested_rank)
        .unwrap_or(0);
    let audio = audio.remove(selected);
    Ok((video, audio))
}

#[cfg(test)]
mod tests {
    use super::media_download_request;

    #[test]
    fn dash_selection_preserves_codec_and_does_not_choose_av1_by_quality() {
        use miaobb_native_core::domain::catalog::{MediaStream, PlayStreams};
        let stream = |quality, codecs: &str| MediaStream {
            quality,
            codecs: codecs.into(),
            url: "https://example.com/track".into(),
            backup_urls: vec![],
            ..Default::default()
        };
        let (video, audio) = super::select_playback_tracks(
            PlayStreams {
                video: vec![
                    stream(80, "av01.0.08M.08"),
                    stream(64, "avc1.64001f"),
                    stream(32, "avc1.64001e"),
                ],
                audio: vec![stream(30280, "mp4a.40.2"), stream(30290, "mp4a.40.20")],
            },
            80,
            None,
        )
        .unwrap();
        assert_eq!(video.quality, 64);
        assert_eq!(audio.quality, 30280);
        let (hevc, _)=super::select_playback_tracks(PlayStreams {
            video:vec![stream(80,"hev1.1.6.L120")],audio:vec![stream(30280,"mp4a.40.2")],
        },80,None).unwrap();
        assert_eq!(hevc.codecs,"hev1.1.6.L120");
        let (preferred, _)=super::select_playback_tracks(PlayStreams {
            video:vec![stream(80,"hev1.1.6.L120"),stream(80,"avc1.640028")],audio:vec![stream(30280,"mp4a.40.2")],
        },80,None).unwrap();
        assert_eq!(preferred.codecs,"avc1.640028");
    }

    #[test]
    fn audio_quality_selection_uses_only_available_aac_tracks() {
        use miaobb_native_core::domain::catalog::{MediaStream, PlayStreams};
        let stream = |quality, codecs: &str| MediaStream {
            quality,
            codecs: codecs.into(),
            url: "https://example.com/track".into(),
            backup_urls: vec![],
            ..Default::default()
        };
        for (requested, expected) in [
            (None, 30280),
            (Some(30216), 30216),
            (Some(30232), 30232),
            (Some(30250), 30232),
            (Some(1), 30216),
        ] {
            let (_, audio) = super::select_playback_tracks(
                PlayStreams {
                    video: vec![stream(80, "avc1.64001f")],
                    audio: vec![
                        stream(30280, "mp4a.40.2"),
                        stream(30232, "mp4a.40.2"),
                        stream(30216, "mp4a.40.2"),
                        stream(30290, "mp4a.40.20"),
                    ],
                },
                80,
                requested,
            )
            .unwrap();
            assert_eq!(audio.quality, expected);
        }
    }

    use reqwest::header::{COOKIE, REFERER};

    #[test]
    fn audio_download_only_reuses_session_for_the_original_cookie_domain() {
        let untrusted = media_download_request(
            &reqwest::Client::new(),
            "https://example.com/audio.m4s",
            Some("SESSDATA=secret; bili_jct=csrf"),
        )
        .unwrap()
        .build()
        .unwrap();
        assert_eq!(untrusted.headers()[REFERER], "https://www.bilibili.com/");
        assert!(!untrusted.headers().contains_key(COOKIE));

        assert!(
            media_download_request(
                &reqwest::Client::new(),
                "http://api.bilibili.com/audio.m4s",
                Some("SESSDATA=secret"),
            )
            .is_err()
        );

        let bilibili = media_download_request(
            &reqwest::Client::new(),
            "https://api.bilibili.com/audio.m4s",
            Some("SESSDATA=secret; bili_jct=csrf"),
        )
        .unwrap()
        .build()
        .unwrap();
        assert_eq!(bilibili.headers()[REFERER], "https://www.bilibili.com/");
        assert_eq!(bilibili.headers()[COOKIE], "SESSDATA=secret; bili_jct=csrf");
    }
    #[tokio::test]
    async fn source_download_uses_backup_and_never_retries_cancellation() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        async fn endpoint(status: &str, body: &str) -> String {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            tokio::spawn(async move {
                if let Ok((mut stream, _)) = listener.accept().await {
                    let _ = stream.read(&mut [0; 4096]).await;
                    let _ = stream.write_all(response.as_bytes()).await;
                }
            });
            format!("http://{address}")
        }
        let urls = vec![
            endpoint("503 Unavailable", "failed").await,
            endpoint("200 OK", "verified audio").await,
        ];
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source.audio");
        assert_eq!(
            super::download_audio_urls(&urls, &path, None, |url| Ok(
                reqwest::Client::new().get(url)
            ))
            .await
            .unwrap(),
            14
        );
        assert_eq!(std::fs::read(path).unwrap(), b"verified audio");
        let cancelled = root.path().join("cancelled.audio");
        assert!(matches!(
            super::download_audio_urls(
                &urls,
                &cancelled,
                Some(std::sync::Arc::new(|_, _| false)),
                |url| Ok(reqwest::Client::new().get(url))
            )
            .await,
            Err(super::SourceError::Cancelled)
        ));
        assert!(!cancelled.exists());
    }

    #[tokio::test]
    async fn streamed_download_commits_complete_bytes_and_removes_failed_or_cancelled_input() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        async fn response(truncated: bool) -> reqwest::Response {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = [0_u8; 4096];
                let _ = stream.read(&mut request).await;
                let length = 128 * 1024;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(header.as_bytes()).await;
                for _ in 0..if truncated { 2 } else { 128 } {
                    if stream.write_all(&[31_u8; 1024]).await.is_err() {
                        break;
                    }
                }
            });
            reqwest::get(format!("http://{address}")).await.unwrap()
        }
        let directory = tempfile::tempdir().unwrap();
        let complete = directory.path().join("complete");
        assert_eq!(
            super::download_response_to(response(false).await, &complete, None)
                .await
                .unwrap(),
            128 * 1024
        );
        assert_eq!(std::fs::read(&complete).unwrap(), vec![31_u8; 128 * 1024]);
        let truncated = directory.path().join("truncated");
        assert!(
            super::download_response_to(response(true).await, &truncated, None)
                .await
                .is_err()
        );
        assert!(!truncated.exists());
        let cancelled = directory.path().join("cancelled");
        assert!(matches!(
            super::download_response_to(
                response(false).await,
                &cancelled,
                Some(std::sync::Arc::new(|_, _| false))
            )
            .await,
            Err(super::SourceError::Cancelled)
        ));
        assert!(!cancelled.exists());
    }
    #[tokio::test]
    async fn source_cancellation_does_not_wait_for_a_stalled_network_read() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0_u8; 4096];
            let _ = stream.read(&mut request).await;
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n")
                .await
                .unwrap();
            std::future::pending::<()>().await;
        });
        let response = reqwest::get(format!("http://{address}")).await.unwrap();
        let cancelled = std::sync::Arc::new(AtomicBool::new(false));
        let trigger = cancelled.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            trigger.store(true, Ordering::Release);
        });
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("stalled");
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            super::download_response_to(
                response,
                &path,
                Some(std::sync::Arc::new(move |_, _| {
                    !cancelled.load(Ordering::Acquire)
                })),
            ),
        )
        .await;
        server.abort();
        assert!(matches!(result, Ok(Err(super::SourceError::Cancelled))));
        assert!(!path.exists());
    }

    #[test]
    fn flac_30251_outranks_aac_30280_and_respects_allow_flac_flag() {
        use miaobb_native_core::domain::catalog::{MediaStream, PlayStreams};

        assert!(
            super::audio_quality_rank(super::AUDIO_QUALITY_STD_AAC)
                < super::audio_quality_rank(super::AUDIO_QUALITY_MED_AAC)
        );
        assert!(
            super::audio_quality_rank(super::AUDIO_QUALITY_MED_AAC)
                < super::audio_quality_rank(super::AUDIO_QUALITY_HIGH_AAC)
        );
        assert!(
            super::audio_quality_rank(super::AUDIO_QUALITY_HIGH_AAC)
                < super::audio_quality_rank(super::AUDIO_QUALITY_FLAC)
        );

        let stream = |quality, codecs: &str, bw: u64| MediaStream {
            quality,
            codecs: codecs.into(),
            url: format!("https://example.com/audio/{quality}"),
            bandwidth: bw,
            ..Default::default()
        };
        let make_streams = || PlayStreams {
            video: vec![MediaStream {
                quality: 120,
                codecs: "hev1.1.6.L150".into(),
                url: "https://example.com/video/4k".into(),
                width: 3840,
                height: 2160,
                bandwidth: 12_500_000,
                frame_rate: "60000/1001".into(),
                ..Default::default()
            }],
            audio: vec![
                stream(30216, "mp4a.40.2", 64_000),
                stream(30232, "mp4a.40.2", 132_000),
                stream(30280, "mp4a.40.2", 192_000),
                stream(30251, "fLaC", 1_650_000),
                stream(30255, "ec-3", 768_000),
                stream(30256, "ac-3", 384_000),
            ],
        };

        // Auto (None) + allow_flac=true selects 30251 Hi-Res FLAC over 30280 AAC!
        let (v_auto, a_auto) =
            super::select_playback_tracks_with_options(make_streams(), 120, None, true).unwrap();
        assert_eq!(v_auto.quality, 120);
        assert_eq!(a_auto.quality, 30251);
        let info = super::build_stream_info(&v_auto, &a_auto);
        assert_eq!(info.video_codec_label, "H.265 (HEVC)");
        assert_eq!(info.video_width, 3840);
        assert_eq!(info.video_height, 2160);
        assert_eq!(info.fps, Some(59.94));
        assert_eq!(info.video_bitrate_kbps, 12_500);
        assert_eq!(info.audio_quality, 30251);
        assert_eq!(info.audio_codec_label, "Hi-Res FLAC");
        assert_eq!(info.audio_bitrate_kbps, 1_650);

        // Requesting 30280 explicitly does NOT overshoot to 30251 FLAC
        let (_, a_192) =
            super::select_playback_tracks_with_options(make_streams(), 120, Some(30280), true)
                .unwrap();
        assert_eq!(a_192.quality, 30280);

        // allow_flac=false excludes 30251 even when auto or 30251 is requested, falling back to 30280 AAC
        let (_, a_no_flac_auto) =
            super::select_playback_tracks_with_options(make_streams(), 120, None, false).unwrap();
        assert_eq!(a_no_flac_auto.quality, 30280);
        let (_, a_no_flac_explicit) =
            super::select_playback_tracks_with_options(make_streams(), 120, Some(30251), false)
                .unwrap();
        assert_eq!(a_no_flac_explicit.quality, 30280);

        // Dolby E-AC-3 / AC-3 are strictly excluded even when they are the only streams
        let dolby_only = PlayStreams {
            video: vec![stream(80, "avc1.640028", 3_000_000)],
            audio: vec![
                stream(30255, "ec-3", 768_000),
                stream(30251, "ec-3", 768_000),
                stream(30256, "ac-3", 384_000),
            ],
        };
        assert!(matches!(
            super::select_playback_tracks_with_options(dolby_only, 80, None, true),
            Err(super::SourceError::UnsupportedCodec)
        ));
    }

    #[test]
    fn parse_frame_rate_handles_decimal_rational_and_invalid_strings() {
        assert_eq!(super::parse_frame_rate("60"), Some(60.0));
        assert_eq!(super::parse_frame_rate("29.97"), Some(29.97));
        assert_eq!(super::parse_frame_rate("30000/1001"), Some(29.97));
        assert_eq!(super::parse_frame_rate("60000/1001"), Some(59.94));
        assert_eq!(super::parse_frame_rate("0"), None);
        assert_eq!(super::parse_frame_rate("30/0"), None);
        assert_eq!(super::parse_frame_rate(""), None);
    }

    #[test]
    fn allow_hevc_false_excludes_hevc_and_falls_back_to_avc1() {
        use miaobb_native_core::domain::catalog::{MediaStream, PlayStreams};
        let stream = |quality, codecs: &str| MediaStream {
            quality,
            codecs: codecs.into(),
            url: format!("https://example.com/{quality}/{codecs}"),
            ..Default::default()
        };
        let streams = PlayStreams {
            video: vec![
                stream(120, "hev1.1.6.L150"),
                stream(80, "hvc1.1.6.L120"),
                stream(80, "avc1.640028"),
                stream(64, "avc1.64001f"),
            ],
            audio: vec![stream(30280, "mp4a.40.2")],
        };
        let (v_hevc, _) = super::select_playback_tracks_with_codecs(
            streams.clone(),
            120,
            None,
            true,
            true,
        )
        .unwrap();
        assert_eq!(v_hevc.quality, 120);
        assert!(v_hevc.codecs.starts_with("hev1."));

        let (v_avc, _) = super::select_playback_tracks_with_codecs(
            streams,
            120,
            None,
            true,
            false,
        )
        .unwrap();
        assert_eq!(v_avc.quality, 80);
        assert_eq!(v_avc.codecs, "avc1.640028");
    }

    #[test]
    fn prioritize_cdn_urls_ranks_upos_first_and_pcdn_mcdn_last() {
        let ordered = super::prioritize_cdn_urls(
            "https://xy123.mcdn.bilivideo.cn:4483/v1/resource/video.m4s",
            &[
                "https://123-45.szbdyd.com/pcdn/video.m4s".into(),
                "https://cdn.example.com/neutral/video.m4s".into(),
                "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/video.m4s".into(),
                "https://cn-gdgz-ct-01-01.bcache.bilivideo.com/video.m4s".into(),
                "https://upos-sz-mirrorali.bilivideo.com/upgcxcode/video.m4s".into(),
                "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/video.m4s".into(),
            ],
        );
        assert_eq!(
            ordered,
            vec![
                "https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/video.m4s",
                "https://upos-sz-mirrorali.bilivideo.com/upgcxcode/video.m4s",
                "https://cdn.example.com/neutral/video.m4s",
                "https://xy123.mcdn.bilivideo.cn:4483/v1/resource/video.m4s",
                "https://123-45.szbdyd.com/pcdn/video.m4s",
                "https://cn-gdgz-ct-01-01.bcache.bilivideo.com/video.m4s",
            ]
        );
    }

    #[tokio::test]
    async fn audio_download_recovers_from_overseas_cdn_403_via_bounded_range() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let payload = b"BOUNDED_AUDIO_OK_1234567890".to_vec();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = payload.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let data = data.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let range = req.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
                    });
                    let bounded = range.as_deref().and_then(|r| {
                        let (s, e) = r.strip_prefix("bytes=")?.split_once('-')?;
                        if s.is_empty() || e.is_empty() {
                            return None;
                        }
                        let start: usize = s.parse().ok()?;
                        let end: usize = e.parse().ok()?;
                        Some((start, end.min(data.len() - 1)))
                    });
                    if let Some((start, end)) = bounded {
                        let slice = &data[start..=end];
                        let resp = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len(),
                            slice.len()
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let _ = sock.write_all(slice).await;
                    } else {
                        let _ = sock
                            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndeny")
                            .await;
                    }
                });
            }
        });

        let urls = vec![format!("http://{addr}/audio.m4s")];
        let bytes = super::download_audio_bytes(&urls, None, |url| Ok(reqwest::Client::new().get(url)))
            .await
            .unwrap();
        assert_eq!(bytes, payload);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audio.m4s");
        let len = super::download_audio_urls(&urls, &path, None, |url| {
            Ok(reqwest::Client::new().get(url))
        })
        .await
        .unwrap();
        assert_eq!(len, payload.len() as u64);
        assert_eq!(std::fs::read(&path).unwrap(), payload);
    }
}
