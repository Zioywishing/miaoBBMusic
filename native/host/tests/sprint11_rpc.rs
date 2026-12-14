use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentEmote, CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoDetail, VideoPart, VideoRelation, VideoShotData, VideoStats, VideoSummary, VideoTag,
    WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, MediaStreamInfo, PlayableStream, PlaybackSources, SourceAdapter,
    SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint11MockSource {
    last_allow_hevc: AtomicBool,
}

impl Sprint11MockSource {
    fn new() -> Self {
        Self {
            last_allow_hevc: AtomicBool::new(true),
        }
    }
}

#[async_trait]
impl SourceAdapter for Sprint11MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k11".into(),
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
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: video_id.into(),
                title: "Sprint 11 Test Video".into(),
                creator: "测试UP".into(),
                duration_ms: 240_000,
                play_count: 10_000,
                cover_url: "https://i0.hdslb.com/bfs/archive/s11.jpg".into(),
                aid: Some(80433022),
                author_id: Some("1001".into()),
                author_avatar: Some("https://i0.hdslb.com/bfs/face/s11.jpg".into()),
                danmaku_count: Some(120),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: "desc".into(),
            parts: vec![VideoPart {
                cid: 137649199,
                page: 1,
                title: "P1".into(),
                duration_ms: 240_000,
            }],
            aid: Some(80433022),
            author_id: Some("1001".into()),
            author_avatar: Some("https://i0.hdslb.com/bfs/face/s11.jpg".into()),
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
        Ok(PlayableStream {
            url: "https://upos-sz-mirrorcos.bilivideo.com/v.m4s".into(),
            backup_urls: vec!["https://upos-sz-mirrorali.bilivideo.com/v.m4s".into()],
            content_type: "video/mp4".into(),
            cookie_header: None,
            bytes: None,
            quality,
            referer: None,
        })
    }

    async fn playback_sources_with_codecs(
        &self,
        video_id: &str,
        _part_id: &str,
        quality: u32,
        _audio_quality: Option<u32>,
        _allow_flac: bool,
        allow_hevc: bool,
    ) -> Result<PlaybackSources, SourceError> {
        self.last_allow_hevc.store(allow_hevc, Ordering::SeqCst);
        if video_id == "BV1PGCERR01" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "PLAYBACK_PGC_UNSUPPORTED: bangumi".into(),
            }));
        }
        let codec = if allow_hevc {
            "hev1.1.6.L120"
        } else {
            "avc1.640028"
        };
        let label = if allow_hevc {
            "H.265 (HEVC)"
        } else {
            "H.264 (AVC)"
        };
        Ok(PlaybackSources {
            video: PlayableStream {
                url: "https://upos-sz-mirrorcos.bilivideo.com/video.m4s".into(),
                backup_urls: vec![
                    "https://upos-sz-mirrorali.bilivideo.com/video.m4s".into(),
                    "https://xy1.mcdn.bilivideo.cn/video.m4s".into(),
                ],
                content_type: "video/mp4".into(),
                cookie_header: None,
                bytes: None,
                quality,
                referer: None,
            },
            audio: Some(PlayableStream {
                url: "https://upos-sz-mirrorcos.bilivideo.com/audio.m4s".into(),
                backup_urls: vec!["https://upos-sz-mirrorali.bilivideo.com/audio.m4s".into()],
                content_type: "audio/mp4".into(),
                cookie_header: None,
                bytes: None,
                quality: 30280,
                referer: None,
            }),
            selection: miaobb_contracts::generated::MediaQualitySelection {
                video_quality: quality,
                audio_quality: 30280,
                video_qualities: vec![64, 80],
                audio_qualities: vec![30280],
            },
            stream_info: Some(MediaStreamInfo {
                video_quality: quality,
                video_codec: codec.into(),
                video_codec_label: label.into(),
                video_width: 1920,
                video_height: 1080,
                fps: Some(60.0),
                video_bitrate_kbps: 3500,
                audio_quality: 30280,
                audio_codec: "mp4a.40.2".into(),
                audio_codec_label: "AAC-LC".into(),
                audio_bitrate_kbps: 192,
            }),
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
            total: 1,
            next: next + 1,
            next_offset: None,
            is_end: true,
            pinned: None,
            items: vec![CommentItem {
                rpid: 5001,
                root: 0,
                parent: 0,
                member_mid: "42".into(),
                member_name: "音乐迷".into(),
                member_avatar: "https://i0.hdslb.com/bfs/face/42.jpg".into(),
                member_level: 6,
                is_up: false,
                is_pinned: false,
                message: "太绝了[doge][大表情]".into(),
                emotes: vec![
                    CommentEmote {
                        text: "[doge]".into(),
                        url: "https://i0.hdslb.com/bfs/emote/doge.png".into(),
                        size: 1,
                    },
                    CommentEmote {
                        text: "[大表情]".into(),
                        url: "https://i0.hdslb.com/bfs/emote/big.png".into(),
                        size: 2,
                    },
                ],
                pictures: Vec::new(),
                mentions: Default::default(),
                like_count: 88,
                liked: false,
                up_liked: true,
                reply_count: 0,
                ctime: 1_700_000_000,
                location: Some("IP属地：上海".into()),
                replies_preview: Vec::new(),
            }],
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

    async fn video_videoshot(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoShotData, SourceError> {
        if cid == 137649199 {
            Ok(VideoShotData {
                available: true,
                img_x_len: 10,
                img_y_len: 10,
                img_x_size: 160,
                img_y_size: 90,
                images: vec![
                    "https://i0.hdslb.com/bfs/videoshot/137649199.jpg".into(),
                    "https://i1.hdslb.com/bfs/videoshot/137649199-2.jpg".into(),
                ],
                index: vec![0, 5, 11, 17],
            })
        } else {
            Ok(VideoShotData::default())
        }
    }

    async fn video_tags(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<Vec<VideoTag>, SourceError> {
        Ok(vec![
            VideoTag {
                tag_id: 10,
                tag_name: "原创音乐".into(),
            },
            VideoTag {
                tag_id: 20,
                tag_name: "现场Live".into(),
            },
        ])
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
async fn sprint11_videoshot_tags_comments_allow_hevc_and_playback_errors() {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteUserDataStore::open(&dir.path().join("s11.sqlite3")).unwrap();
    let source = Arc::new(Sprint11MockSource::new());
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

    // 1. Capabilities include videoshot & video-tags
    let handshake = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = handshake["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(caps.contains(&"videoshot"));
    assert!(caps.contains(&"video-tags"));

    // 2. video.videoshot proxies EVERY sprite URL through NativeMediaGateway!
    let shot = host
        .dispatch(
            "video.videoshot",
            json!({ "videoId": "BV1GJ411x7h7", "cid": 137649199 }),
        )
        .await
        .unwrap();
    assert_eq!(shot["available"], true);
    assert_eq!(shot["imgXLen"], 10);
    assert_eq!(shot["imgYLen"], 10);
    assert_eq!(shot["imgXSize"], 160);
    assert_eq!(shot["imgYSize"], 90);
    assert_eq!(shot["index"], json!([0, 5, 11, 17]));
    let images = shot["images"].as_array().unwrap();
    assert_eq!(images.len(), 2);
    for img in images {
        let s = img.as_str().unwrap();
        assert!(
            s.starts_with("http://127.0.0.1:") && s.contains("/media/"),
            "sprite URL must be proxied through local gateway: {s}"
        );
    }

    // Unavailable cid returns available: false
    let unavailable = host
        .dispatch(
            "video.videoshot",
            json!({ "videoId": "BV1GJ411x7h7", "cid": 999999 }),
        )
        .await
        .unwrap();
    assert_eq!(unavailable["available"], false);
    assert_eq!(unavailable["images"], json!([]));

    // 3. video.tags returns camelCase [{ tagId, tagName }]
    let tags = host
        .dispatch("video.tags", json!({ "videoId": "BV1GJ411x7h7" }))
        .await
        .unwrap();
    assert_eq!(
        tags["tags"],
        json!([
            { "tagId": 10, "tagName": "原创音乐" },
            { "tagId": 20, "tagName": "现场Live" }
        ])
    );

    // 4. comments.list emits upLiked and emotes[].size with proxied URLs
    let comments = host
        .dispatch("comments.list", json!({ "videoId": "BV1GJ411x7h7", "aid": 80433022 }))
        .await
        .unwrap();
    let item = &comments["items"][0];
    assert_eq!(item["upLiked"], true);
    let emotes = item["emotes"].as_array().unwrap();
    assert_eq!(emotes.len(), 2);
    assert_eq!(emotes[0]["text"], "[doge]");
    assert_eq!(emotes[0]["size"], 1);
    assert!(emotes[0]["url"].as_str().unwrap().contains("/media/"));
    assert_eq!(emotes[1]["text"], "[大表情]");
    assert_eq!(emotes[1]["size"], 2);
    assert!(emotes[1]["url"].as_str().unwrap().contains("/media/"));

    // 5. media.resolve supports allowHevc: false and registers fallback mirrors cleanly
    let resolved_avc = host
        .dispatch(
            "media.resolve",
            json!({
                "videoId": "BV1GJ411x7h7",
                "partId": "137649199",
                "quality": 80,
                "allowHevc": false
            }),
        )
        .await
        .unwrap();
    assert!(!source.last_allow_hevc.load(Ordering::SeqCst));
    assert_eq!(resolved_avc["streamInfo"]["videoCodec"], "avc1.640028");
    assert!(resolved_avc["videoUrl"].as_str().unwrap().contains("/media/"));
    assert!(resolved_avc["audioUrl"].as_str().unwrap().contains("/media/"));

    // 6. Structured playback error code mapping in handle_envelope_json
    let req = serde_json::to_string(&json!({
        "requestId": "req-pgc",
        "method": "media.resolve",
        "payloadJson": serde_json::to_string(&json!({
            "videoId": "BV1PGCERR01",
            "partId": "137649199",
            "quality": 80
        })).unwrap(),
        "protocolVersion": 1
    }))
    .unwrap();
    let resp_raw = host.handle_envelope_json(&req).await;
    let resp: Value = serde_json::from_str(&resp_raw).unwrap();
    assert_eq!(resp["error"]["code"], "PLAYBACK_PGC_UNSUPPORTED");
    assert_eq!(resp["error"]["retryable"], false);
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint11_fixture_parity_videoshot_tags_and_comments() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        data_dir: dir.path().to_path_buf(),
        platform: "linux".into(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // Fixture videoshot: cid 1000 available + proxied, other cid unavailable
    let shot_ok = host
        .dispatch(
            "video.videoshot",
            json!({ "videoId": "BV1FIXTURE001", "cid": 1000 }),
        )
        .await
        .unwrap();
    assert_eq!(shot_ok["available"], true);
    assert_eq!(shot_ok["index"].as_array().unwrap().len(), 10);
    assert!(
        shot_ok["images"][0]
            .as_str()
            .unwrap()
            .contains("/media/")
    );

    let shot_none = host
        .dispatch(
            "video.videoshot",
            json!({ "videoId": "BV1FIXTURE001", "cid": 2000 }),
        )
        .await
        .unwrap();
    assert_eq!(shot_none["available"], false);

    // Fixture tags: 4 deterministic tags
    let tags = host
        .dispatch("video.tags", json!({ "videoId": "BV1FIXTURE001" }))
        .await
        .unwrap();
    let tag_names: Vec<&str> = tags["tags"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["tagName"].as_str())
        .collect();
    assert_eq!(tag_names, vec!["原创音乐", "现场Live", "吉他指弹", "高清MV"]);

    // Fixture comments: upLiked: true, proxied [doge] emote (size 1), and sub-reply preview
    let comments = host
        .dispatch("comments.list", json!({ "videoId": "BV1FIXTURE001", "aid": 100001 }))
        .await
        .unwrap();
    let first = &comments["items"][0];
    assert_eq!(first["upLiked"], true);
    assert_eq!(first["emotes"][0]["text"], "[doge]");
    assert_eq!(first["emotes"][0]["size"], 1);
    assert!(first["emotes"][0]["url"].as_str().unwrap().contains("/media/"));
    assert_eq!(first["repliesPreview"][0]["rpid"], 900003);
}
