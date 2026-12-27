use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    LiveDanmuHost, LiveDanmuInfo, LivePlayInfo, LiveQualityOption, LiveRoomDetail, LiveRoomSummary,
    LiveRoomsPage, SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue,
    SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation, VideoStats, VideoSummary,
    WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::offline_downloads::{
    DEFAULT_OFFLINE_QUOTA_BYTES, MAX_OFFLINE_QUOTA_BYTES, MIN_OFFLINE_QUOTA_BYTES,
};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, PlaybackSources, SourceAdapter, SourceError,
    SourceUser,
};
use serde_json::{Value, json};

struct Sprint13MockSource {
    airplane_mode: AtomicBool,
}

impl Sprint13MockSource {
    fn new() -> Self {
        Self {
            airplane_mode: AtomicBool::new(false),
        }
    }
}

fn sample_video(bvid: &str, title: &str, editorial: Option<&str>) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: title.into(),
        creator: "测试UP".into(),
        duration_ms: 180_000,
        play_count: 88_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/s13.jpg".into(),
        aid: Some(130001),
        author_id: Some("1001".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/s13.jpg".into()),
        danmaku_count: Some(500),
        pubdate: Some(1_700_000_000),
        rcmd_reason: None,
        editorial_note: editorial.map(str::to_owned),
    }
}

#[async_trait]
impl SourceAdapter for Sprint13MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k13".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(None)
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
        if self.airplane_mode.load(Ordering::Acquire) {
            return Err(SourceError::PartNotFound);
        }
        Ok(VideoDetail {
            // Offline downloads fetch nonempty cover URLs before reading the
            // in-memory streams. Keep this fixture independent of the live CDN.
            summary: VideoSummary {
                cover_url: String::new(),
                ..sample_video(video_id, "离线测试视频", None)
            },
            description: "在线详情".into(),
            parts: vec![
                VideoPart {
                    cid: 1301,
                    page: 1,
                    title: "第一幕".into(),
                    duration_ms: 180_000,
                },
                VideoPart {
                    cid: 1302,
                    page: 2,
                    title: "第二幕音频".into(),
                    duration_ms: 120_000,
                },
            ],
            aid: Some(130001),
            author_id: Some("1001".into()),
            author_avatar: Some("https://i0.hdslb.com/bfs/face/s13.jpg".into()),
            pubdate: Some(1_700_000_000),
            stats: Some(VideoStats::default()),
            relation: Some(VideoRelation::default()),
            season: None,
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
        if self.airplane_mode.load(Ordering::Acquire) {
            return Err(SourceError::PartNotFound);
        }
        Ok(PlayableStream {
            url: String::new(),
            backup_urls: Vec::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            bytes: Some(b"OFFLINE_VIDEO_BYTES".to_vec()),
            quality,
            referer: None,
        })
    }

    async fn playback_sources_with_codecs(
        &self,
        _video_id: &str,
        _part_id: &str,
        quality: u32,
        _audio_quality: Option<u32>,
        _allow_flac: bool,
        _allow_hevc: bool,
    ) -> Result<PlaybackSources, SourceError> {
        if self.airplane_mode.load(Ordering::Acquire) {
            return Err(SourceError::PartNotFound);
        }
        Ok(PlaybackSources {
            video: PlayableStream {
                url: String::new(),
                backup_urls: Vec::new(),
                content_type: "video/mp4".into(),
                cookie_header: None,
                bytes: Some(b"OFFLINE_VIDEO_BYTES".to_vec()),
                quality,
                referer: None,
            },
            audio: Some(PlayableStream {
                url: String::new(),
                backup_urls: Vec::new(),
                content_type: "audio/mp4".into(),
                cookie_header: None,
                bytes: Some(b"OFFLINE_AUDIO_BYTES".to_vec()),
                quality: 30280,
                referer: None,
            }),
            selection: miaobb_contracts::generated::MediaQualitySelection {
                video_quality: quality,
                audio_quality: 30280,
                video_qualities: vec![quality],
                audio_qualities: vec![30280],
            },
            stream_info: None,
            is_preview: false,
        })
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        _observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        Ok(Vec::new())
    }

    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        Ok(FeedPage {
            category: category.into(),
            items: Vec::new(),
            page,
            fresh_idx,
            has_more: false,
            chart_label: None,
        })
    }

    async fn ranking_board(&self, board: &str, page: u32) -> Result<FeedPage, SourceError> {
        Ok(FeedPage {
            category: board.into(),
            items: vec![sample_video(
                "BV1PREC00001",
                "镇站之宝",
                (board == "precious").then_some("编辑推荐 · 音乐区传奇现场"),
            )],
            page,
            fresh_idx: page,
            has_more: false,
            chart_label: Some(if board == "precious" { "入站必刷" } else { "排行榜" }.into()),
        })
    }

    async fn live_popular(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        Ok(LiveRoomsPage {
            items: vec![LiveRoomSummary {
                room_id: 21452505,
                uid: "946974".into(),
                title: "现场音乐直播".into(),
                uname: "主播A".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/live-a.jpg".into(),
                cover_url: "https://i0.hdslb.com/bfs/live/cover-a.jpg".into(),
                online: 30000,
                area_name: "音乐现场".into(),
                parent_area_name: "娱乐".into(),
                live_status: 1,
            }],
            page,
            has_more: false,
        })
    }

    async fn live_followed(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        self.live_popular(page).await
    }

    async fn live_room_detail(&self, room_id: u64) -> Result<LiveRoomDetail, SourceError> {
        Ok(LiveRoomDetail {
            live_start_ts: None,
            following: None,
            room_id,
            short_id: 101,
            uid: "946974".into(),
            title: "现场音乐直播".into(),
            uname: "主播A".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/live-a.jpg".into(),
            cover_url: "https://i0.hdslb.com/bfs/live/cover-a.jpg".into(),
            keyframe_url: Some("https://i0.hdslb.com/bfs/live/kf-a.jpg".into()),
            area_name: "音乐现场".into(),
            online: 30000,
            live_status: 1,
            description: "直播简介".into(),
        })
    }

    async fn live_play_info(
        &self,
        room_id: u64,
        qn: Option<u32>,
    ) -> Result<LivePlayInfo, SourceError> {
        Ok(LivePlayInfo {
            room_id,
            current_qn: qn.unwrap_or(10000),
            accept_qn: vec![LiveQualityOption {
                qn: 10000,
                label: "原画".into(),
            }],
            stream_kind: "hls-fmp4".into(),
            urls: vec![
                "https://d1--cn-gotcha01.bilivideo.com/live-bvc/mock.m3u8".into(),
            ],
            candidates: Vec::new(),
        })
    }

    async fn live_danmu_info(&self, room_id: u64) -> Result<LiveDanmuInfo, SourceError> {
        Ok(LiveDanmuInfo {
            room_id,
            uid: 1001,
            token: "tok13".into(),
            buvid: "b3-13".into(),
            hosts: vec![LiveDanmuHost {
                host: "broadcastlv.chat.bilibili.com".into(),
                port: 2243,
                wss_port: 443,
                ws_port: 2244,
            }],
        })
    }

    async fn live_send_danmaku(
        &self,
        _room_id: u64,
        _msg: &str,
        _color: Option<u32>,
        _mode: Option<u8>,
    ) -> Result<(), SourceError> {
        Ok(())
    }

    async fn report_heartbeat(
        &self,
        _bvid: &str,
        _aid: Option<u64>,
        _cid: u64,
        _played_time_sec: i64,
        _ended: bool,
    ) -> Result<bool, SourceError> {
        Ok(true)
    }

    async fn related_videos(&self, _video_id: &str) -> Result<Vec<VideoSummary>, SourceError> {
        Ok(Vec::new())
    }

    async fn comments_main(
        &self,
        aid: u64,
        _sort: &str,
        next: u64,
        _offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(CommentsPage {
            aid,
            total: 0,
            next,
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
        Ok(())
    }

    async fn interact_video(
        &self,
        _video_id: &str,
        action: &str,
        _multiply: u8,
        _select_like: bool,
        _target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError> {
        Ok(InteractResult {
            action: action.into(),
            liked: None,
            coined: None,
            favorited: None,
            following: None,
            message: None,
        })
    }

    async fn space_profile(&self, mid: &str) -> Result<SpaceProfile, SourceError> {
        Ok(SpaceProfile {
            mid: mid.into(),
            name: "u".into(),
            avatar_url: String::new(),
            sign: String::new(),
            level: 6,
            fans: 0,
            following_count: 0,
            archive_count: 0,
            like_num: 0,
            following: false,
            top_photo: None,
        })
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
            mid: mid.into(),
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
        Ok(Vec::new())
    }

    async fn cloud_favorite_resources(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        _keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        Ok(CloudFavoriteResourcesPage {
            intro: None,
            is_subscribed: false,
            folder_id,
            title: String::new(),
            cover_url: None,
            media_count: 0,
            items: Vec::new(),
            page,
            page_size,
            has_more: false,
        })
    }

    async fn cloud_favorite_deal(
        &self,
        aid: u64,
        add: &[u64],
        del: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError> {
        Ok(CloudFavoriteDealResult {
            aid,
            added_folder_ids: add.to_vec(),
            removed_folder_ids: del.to_vec(),
            favorited: !add.is_empty(),
            prompt: false,
        })
    }

    async fn send_danmaku(
        &self,
        _request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError> {
        Ok(SubtitleTracksPage {
            bvid: bvid.unwrap_or("").into(),
            cid,
            need_login: false,
            tracks: Vec::new(),
            chapters: Vec::new(),
        })
    }

    async fn fetch_subtitle_cues(&self, _url: &str) -> Result<Vec<SubtitleCue>, SourceError> {
        Ok(Vec::new())
    }

    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
        Ok(())
    }

    async fn following_feed(
        &self,
        _offset: Option<&str>,
        _host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError> {
        Ok(FollowingFeedPage {
            items: Vec::new(),
            offset: String::new(),
            has_more: false,
        })
    }

    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        Ok(Vec::new())
    }

    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError> {
        Ok(WatchLaterPage {
            total: 0,
            items: Vec::new(),
        })
    }

    async fn watch_later_add(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<(), SourceError> {
        Ok(())
    }

    async fn watch_later_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Ok(())
    }

    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError> {
        Ok(())
    }

    async fn cloud_history_list(
        &self,
        _max: Option<u64>,
        _view_at: Option<u64>,
        _page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        Ok(CloudHistoryPage {
            items: Vec::new(),
            max: 0,
            view_at: 0,
            has_more: false,
            cursor_business: String::new(),
        })
    }

    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Ok(())
    }

    fn session(&self) -> Option<String> {
        None
    }

    fn logout(&self) {}
}

#[tokio::test]
async fn sprint13_rankings_live_heartbeat_settings_and_offline_airplane_mode() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("s13.sqlite3");
    let store = SqliteUserDataStore::open(&db_path).unwrap();
    let source = Arc::new(Sprint13MockSource::new());
    let host = NativeHost::with_parts(
        HostConfig {
            data_dir: dir.path().to_path_buf(),
            platform: "linux".into(),
            source_mode: None,
        },
        store,
        source.clone(),
    )
    .await
    .unwrap();

    // 1. Capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for cap in ["rankings-14", "live-rooms", "cloud-heartbeat", "offline-downloads"] {
        assert!(caps.contains(&cap), "missing capability {cap}");
    }

    // 2. feed.ranking with editorialNote
    let precious = host
        .dispatch("feed.ranking", json!({ "board": "precious", "page": 1 }))
        .await
        .unwrap();
    assert_eq!(precious["category"], "precious");
    assert_eq!(precious["items"][0]["editorialNote"], "编辑推荐 · 音乐区传奇现场");
    assert!(
        precious["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );

    // 3. Live RPCs & SSRF-safe HLS proxy registration + immediate releasePlay
    let pop = host.dispatch("live.popular", json!({ "page": 1 })).await.unwrap();
    assert!(pop["items"][0]["coverUrl"].as_str().unwrap().contains("/media/"));
    assert!(pop["items"][0]["avatarUrl"].as_str().unwrap().contains("/media/"));

    let detail = host
        .dispatch("live.roomDetail", json!({ "roomId": 21452505 }))
        .await
        .unwrap();
    assert_eq!(detail["uname"], "主播A");
    assert!(detail["keyframeUrl"].as_str().unwrap().contains("/media/"));

    let play = host
        .dispatch("live.playInfo", json!({ "roomId": 21452505, "qn": 10000 }))
        .await
        .unwrap();
    let stream_url = play["streamUrl"].as_str().unwrap();
    let source_id = play["sourceId"].as_str().unwrap();
    assert!(stream_url.contains("/live-hls/") && stream_url.ends_with("/playlist.m3u8"));
    let released = host
        .dispatch("live.releasePlay", json!({ "sourceId": source_id }))
        .await
        .unwrap();
    assert_eq!(released["released"], true);
    assert_eq!(
        reqwest::Client::new()
            .get(stream_url)
            .send()
            .await
            .unwrap()
            .status(),
        reqwest::StatusCode::NOT_FOUND
    );

    let danmu = host
        .dispatch("live.danmuInfo", json!({ "roomId": 21452505 }))
        .await
        .unwrap();
    assert_eq!(danmu["token"], "tok13");
    let sent = host
        .dispatch(
            "live.sendDanmaku",
            json!({ "roomId": 21452505, "msg": "好听！" }),
        )
        .await
        .unwrap();
    assert_eq!(sent["sent"], true);

    // 4. Cloud heartbeat RPC
    let hb = host
        .dispatch(
            "history.reportProgress",
            json!({ "videoId": "BV1OFFLINE01", "cid": 1301, "playedTimeSec": 45, "ended": false }),
        )
        .await
        .unwrap();
    assert_eq!(hb["reported"], true);

    // 5. Settings defaults (Law 5: showLiveNav=false, showDownloadsNav=false, syncCloudHistory=true)
    let snap = host
        .dispatch("app.getCoreSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(snap["settings"]["showLiveNav"], false);
    assert_eq!(snap["settings"]["showDownloadsNav"], false);
    assert_eq!(snap["settings"]["syncCloudHistory"], true);
    let updated_settings = host
        .dispatch(
            "settings.update",
            json!({ "showLiveNav": true, "showDownloadsNav": true, "syncCloudHistory": false }),
        )
        .await
        .unwrap();
    assert_eq!(updated_settings["showLiveNav"], true);
    assert_eq!(updated_settings["showDownloadsNav"], true);
    assert_eq!(updated_settings["syncCloudHistory"], false);

    // 6. Offline downloads: default 2 GiB quota, clamping, video & audio downloads, airplane-mode playback!
    let empty_dl = host.dispatch("downloads.list", json!({})).await.unwrap();
    assert_eq!(empty_dl["quotaBytes"], DEFAULT_OFFLINE_QUOTA_BYTES);

    let clamped_low = host
        .dispatch("downloads.setQuota", json!({ "quotaBytes": 100 }))
        .await
        .unwrap();
    assert_eq!(clamped_low["quotaBytes"], MIN_OFFLINE_QUOTA_BYTES);
    let clamped_high = host
        .dispatch("downloads.setQuota", json!({ "quotaBytes": 99_999_999_999_u64 }))
        .await
        .unwrap();
    assert_eq!(clamped_high["quotaBytes"], MAX_OFFLINE_QUOTA_BYTES);

    let rec_video = host
        .dispatch(
            "downloads.start",
            json!({ "videoId": "BV1OFFLINE01", "partId": "1301", "mode": "video", "quality": 80 }),
        )
        .await
        .unwrap();
    let rec_audio = host
        .dispatch(
            "downloads.start",
            json!({ "videoId": "BV1OFFLINE01", "partId": "1302", "mode": "audio", "quality": 80 }),
        )
        .await
        .unwrap();
    let vid_dl_id = rec_video["id"].as_str().unwrap().to_owned();
    let aud_dl_id = rec_audio["id"].as_str().unwrap().to_owned();

    // Poll cleanly until both background workers reach "completed"
    for _ in 0..40 {
        let list = host.dispatch("downloads.list", json!({})).await.unwrap();
        let all_done = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|it| it["status"] == "completed");
        if all_done && list["items"].as_array().unwrap().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let list_done = host.dispatch("downloads.list", json!({})).await.unwrap();
    assert_eq!(list_done["items"].as_array().unwrap().len(), 2);
    assert!(
        list_done["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|it| it["status"] == "completed")
    );

    // Enable AIRPLANE MODE: upstream detail() & playback_sources() now FAIL!
    source.airplane_mode.store(true, Ordering::Release);

    // Airplane-mode video.getDetail falls back cleanly to SQLite offline metadata!
    let offline_detail = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1OFFLINE01" }))
        .await
        .unwrap();
    assert_eq!(offline_detail["offline"], true);
    assert_eq!(offline_detail["title"], "离线测试视频");
    assert_eq!(offline_detail["parts"].as_array().unwrap().len(), 2);

    // Airplane-mode media.resolve for video mode serves local video + audio files with 0 network calls!
    let resolved_vid = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1OFFLINE01", "partId": "1301", "quality": 80 }),
        )
        .await
        .unwrap();
    assert_eq!(resolved_vid["offline"], true);
    assert_eq!(resolved_vid["audioOnly"], false);
    let client = reqwest::Client::new();
    let v_bytes = client
        .get(resolved_vid["videoUrl"].as_str().unwrap())
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let a_bytes = client
        .get(resolved_vid["audioUrl"].as_str().unwrap())
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(v_bytes.as_ref(), b"OFFLINE_VIDEO_BYTES");
    assert_eq!(a_bytes.as_ref(), b"OFFLINE_AUDIO_BYTES");

    // Airplane-mode media.resolve for audio-only mode returns videoUrl: "" & audioOnly: true!
    let resolved_aud = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "BV1OFFLINE01", "partId": "1302", "quality": 80 }),
        )
        .await
        .unwrap();
    assert_eq!(resolved_aud["offline"], true);
    assert_eq!(resolved_aud["audioOnly"], true);
    assert_eq!(resolved_aud["videoUrl"], "");
    let aud_only_bytes = client
        .get(resolved_aud["audioUrl"].as_str().unwrap())
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert_eq!(aud_only_bytes.as_ref(), b"OFFLINE_AUDIO_BYTES");

    // Remove & clearAll leave ZERO orphaned files on disk!
    let rm = host
        .dispatch("downloads.remove", json!({ "id": vid_dl_id }))
        .await
        .unwrap();
    assert_eq!(rm["removed"], true);
    assert!(!dir.path().join("offline_media").join(&vid_dl_id).exists());
    assert!(dir.path().join("offline_media").join(&aud_dl_id).exists());

    host.dispatch("downloads.clearAll", json!({})).await.unwrap();
    let remaining: Vec<_> = std::fs::read_dir(dir.path().join("offline_media"))
        .unwrap()
        .collect();
    assert!(remaining.is_empty(), "zero orphaned files after clearAll");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint13_fixture_parity_rankings_live_heartbeat_and_offline_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        data_dir: dir.path().to_path_buf(),
        platform: "linux".into(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let precious = host
        .dispatch("feed.ranking", json!({ "board": "precious" }))
        .await
        .unwrap();
    assert!(precious["items"][0]["editorialNote"].as_str().unwrap().contains("入站必刷"));

    let live_pop = host.dispatch("live.popular", json!({})).await.unwrap();
    assert_eq!(live_pop["items"].as_array().unwrap().len(), 2);

    let play = host
        .dispatch("live.playInfo", json!({ "roomId": 21452505 }))
        .await
        .unwrap();
    assert_eq!(play["streamKind"], "hls-fmp4");
    assert!(play["streamUrl"].as_str().unwrap().contains("/live-hls/"));
    host.dispatch(
        "live.releasePlay",
        json!({ "sourceId": play["sourceId"].as_str().unwrap() }),
    )
    .await
    .unwrap();

    let danmu = host
        .dispatch("live.danmuInfo", json!({ "roomId": 21452505 }))
        .await
        .unwrap();
    assert_eq!(danmu["token"], "fixture-live-danmu-token");

    let hb = host
        .dispatch(
            "history.reportProgress",
            json!({ "videoId": "BV1FIXTURE001", "cid": 1000, "playedTimeSec": 30 }),
        )
        .await
        .unwrap();
    assert_eq!(hb["reported"], true);
}
