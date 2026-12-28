use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoDetail, VideoPart, VideoRelation, VideoStats, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint10AuthedMockSource {
    session: Option<String>,
}

#[async_trait]
impl SourceAdapter for Sprint10AuthedMockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k10".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(self.session.as_ref().map(|_| SourceUser {
            id: "42424242".into(),
            name: "SecretNicknameUser".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/secret-avatar.jpg".into(),
        }))
    }

    async fn search(&self, _query: &str, page: u32) -> Result<SearchPage, SourceError> {
        Ok(SearchPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        let summary = VideoSummary {
            bvid: video_id.to_owned(),
            title: "SecretPrivateSongTitle".into(),
            creator: "SecretCreator".into(),
            duration_ms: 200_000,
            play_count: 1000,
            cover_url: "https://i0.hdslb.com/bfs/archive/s10.jpg".into(),
            aid: Some(10001),
            author_id: Some("999".into()),
            author_avatar: None,
            danmaku_count: None,
            pubdate: None,
            rcmd_reason: None,
            editorial_note: None,
        };
        Ok(VideoDetail {
            aid: Some(10001),
            author_id: Some("999".into()),
            author_avatar: None,
            pubdate: None,
            stats: Some(VideoStats::default()),
            relation: Some(VideoRelation::default()),
            season: None,
            summary,
            description: String::new(),
            parts: vec![VideoPart {
                cid: 1001,
                page: 1,
                title: "P1".into(),
                duration_ms: 200_000,
            }],
            pgc: None,
            staff: Vec::new(),
        })
    }

    async fn playable(
        &self,
        _video_id: &str,
        _part_id: &str,
        quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        Ok(PlayableStream {
            url: String::new(),
            backup_urls: Vec::new(),
            content_type: "audio/wav".into(),
            cookie_header: None,
            bytes: Some(vec![0, 1, 2, 3]),
            quality,
            referer: None,
        })
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        _observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        Ok(vec![0, 1, 2, 3])
    }

    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        Ok(FeedPage {
            category: category.to_owned(),
            items: Vec::new(),
            page,
            fresh_idx,
            has_more: false,
            chart_label: None,
        })
    }

    async fn related_videos(&self, _video_id: &str) -> Result<Vec<VideoSummary>, SourceError> {
        Ok(Vec::new())
    }

    async fn comments_main(
        &self,
        aid: u64,
        _sort: &str,
        _next: u64,
        _offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(CommentsPage {
            aid,
            total: 0,
            next: 0,
            next_offset: None,
            is_end: true,
            pinned: None,
            items: Vec::new(),
            oid_str: aid.to_string(),
            reply_type: 1,
        })
    }

    async fn comments_replies(
        &self,
        aid: u64,
        _root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        Ok(CommentRepliesPage {
            aid,
            root: None,
            items: Vec::new(),
            page,
            page_size,
            total: 0,
            has_more: false,
        })
    }

    async fn post_comment(
        &self,
        _aid: u64,
        _message: &str,
        _root: Option<u64>,
        _parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn like_comment(&self, _aid: u64, _rpid: u64, _liked: bool) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn interact_video(
        &self,
        _bvid: &str,
        _action: &str,
        _multiply: u8,
        _select_like: bool,
        _target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn space_profile(&self, _mid: &str) -> Result<SpaceProfile, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn space_videos(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        _order: &str,
        _keyword: Option<&str>,
    ) -> Result<SpaceVideosPage, SourceError> {
        Ok(SpaceVideosPage {
            mid: mid.to_owned(),
            items: Vec::new(),
            page,
            page_size,
            total: 0,
            has_more: false,
        })
    }

    async fn danmaku_list(&self, _cid: u64) -> Result<Vec<DanmakuItem>, SourceError> {
        Ok(Vec::new())
    }

    async fn send_danmaku(
        &self,
        _request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn search_hot(&self) -> Result<Vec<HotSearchItem>, SourceError> {
        Ok(Vec::new())
    }

    async fn search_suggest(&self, _term: &str) -> Result<Vec<String>, SourceError> {
        Ok(Vec::new())
    }

    async fn search_users(&self, _query: &str, page: u32) -> Result<SearchUsersPage, SourceError> {
        Ok(SearchUsersPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }

    async fn cloud_favorite_folders(
        &self,
        _up_mid: &str,
        _rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_favorite_resources(
        &self,
        _media_id: u64,
        _page: u32,
        _page_size: u32,
        _keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_favorite_deal(
        &self,
        _rid: u64,
        _add_media_ids: &[u64],
        _del_media_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError> {
        Ok(SubtitleTracksPage {
            bvid: bvid.unwrap_or_default().to_owned(),
            cid,
            need_login: false,
            tracks: Vec::new(),
            chapters: Vec::new(),
        })
    }

    async fn fetch_subtitle_cues(&self, _url: &str) -> Result<Vec<SubtitleCue>, SourceError> {
        Ok(Vec::new())
    }

    async fn following_feed(
        &self,
        _offset: Option<&str>,
        _host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_add(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_history_list(
        &self,
        _max: Option<u64>,
        _view_at: Option<u64>,
        _page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    fn session(&self) -> Option<String> {
        self.session.clone()
    }

    fn logout(&self) {}
}

async fn make_host(dir: &std::path::Path, session: Option<&str>) -> Arc<NativeHost> {
    let store = SqliteUserDataStore::open(&dir.join("user-data.sqlite3")).unwrap();
    if let Some(cookie) = session {
        store.save_session(cookie).unwrap();
    }
    NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: dir.to_path_buf(),
            source_mode: None,
        },
        store,
        Arc::new(Sprint10AuthedMockSource {
            session: session.map(str::to_owned),
        }),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn sprint10_diagnostics_summary_is_strictly_allowlisted_with_zero_secret_or_path_leaks() {
    let temp = tempfile::tempdir().unwrap();
    let secret_dir = temp.path().join("canary-secret-dir-xyz");
    std::fs::create_dir_all(&secret_dir).unwrap();
    let cookie = "SESSDATA=super_secret_sess_999; bili_jct=csrf_secret_888; DedeUserID=42424242";
    let host = make_host(&secret_dir, Some(cookie)).await;

    // Seed every tracked local data category
    let folder = host
        .dispatch(
            "favorite.createFolder",
            json!({ "parentId": "root", "name": "SecretFolder" }),
        )
        .await
        .unwrap();
    let folder_id = folder["nodeId"].as_str().unwrap().to_owned();
    host.dispatch(
        "favorite.addVideo",
        json!({
            "folderId": folder_id,
            "videoId": "BV1PRIV001",
            "title": "SecretPrivateSongTitle",
            "creator": "SecretCreator",
            "durationMs": 200_000
        }),
    )
    .await
    .unwrap();
    host.dispatch(
        "history.upsert",
        json!({
            "videoId": "BV1PRIV001",
            "partId": "1001",
            "title": "SecretPrivateSongTitle",
            "authorName": "SecretCreator",
            "durationMs": 200_000,
            "positionMs": 30_000
        }),
    )
    .await
    .unwrap();
    host.dispatch(
        "bookmarks.save",
        json!({
            "videoId": "BV1PRIV001",
            "partId": "1001",
            "label": "副歌",
            "startMs": 10_000,
            "endMs": 25_000
        }),
    )
    .await
    .unwrap();
    host.dispatch(
        "audioScenes.save",
        json!({
            "name": "练习场景",
            "nodes": [{ "pluginId": "example.audio.node", "nodeId": "fx" }]
        }),
    )
    .await
    .unwrap();
    host.dispatch(
        "subtitles.local.save",
        json!({
            "videoId": "BV1PRIV001",
            "partId": "1001",
            "label": "private.lrc",
            "format": "lrc",
            "cues": [{ "fromMs": 0, "toMs": 2000, "text": "歌词" }]
        }),
    )
    .await
    .unwrap();


    let summary: Value = host
        .dispatch("diagnostics.summary", json!({}))
        .await
        .unwrap();
    let expected_name = if cfg!(debug_assertions) { "bilimili test" } else { "bilimili" };
    assert_eq!(summary["appName"], expected_name);
    assert_eq!(summary["appVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(summary["platform"], "desktop");
    assert!(!summary["arch"].as_str().unwrap().is_empty());
    assert!(summary["storageBytes"].as_u64().is_some());
    assert_eq!(summary["counts"]["folders"], 1);
    assert_eq!(summary["counts"]["favoriteVideos"], 1);
    assert_eq!(summary["counts"]["watchHistory"], 1);
    assert_eq!(summary["counts"]["bookmarks"], 1);
    assert_eq!(summary["counts"]["audioScenes"], 1);
    assert_eq!(summary["counts"]["localLyrics"], 1);
    assert!(summary["counts"].get("practiceMemories").is_none());
    assert!(summary["plugins"].is_array());

    // Strict zero-leak check: NO secrets, cookies, tokens, UIDs, nicknames, titles, or paths!
    let serialized = summary.to_string();
    let dir_str = secret_dir.to_string_lossy();
    for forbidden in [
        "SESSDATA",
        "super_secret_sess_999",
        "bili_jct",
        "csrf_secret_888",
        "DedeUserID",
        "42424242",
        "Cookie",
        "cookie",
        "token",
        "SecretNicknameUser",
        "SecretPrivateSongTitle",
        "SecretCreator",
        "SecretFolder",
        "canary-secret-dir-xyz",
        dir_str.as_ref(),
        "dataDirectory",
        "Mozilla",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "diagnostics.summary leaked forbidden substring '{forbidden}' in {serialized}"
        );
    }
}
