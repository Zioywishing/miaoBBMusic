use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, DynamicArticleBlock, DynamicArticleDetail, DynamicFeedItem, DynamicFeedPage,
    DynamicLiveCard, DynamicPgcCard, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem,
    InteractResult, LivePlayInfo, LiveQualityOption, LiveRoomDetail, SearchPage, SearchUsersPage,
    SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart,
    VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint19MockSource;

#[async_trait]
impl SourceAdapter for Sprint19MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k19".into(),
        })
    }
    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }
    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(Some(SourceUser {
            id: "40870994".into(),
            name: "今春杪".into(),
            avatar_url: "https://i0.hdslb.com/a.jpg".into(),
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
    async fn detail(&self, bvid: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: "Detail".into(),
                creator: "UP".into(),
                duration_ms: 180_000,
                play_count: 100,
                cover_url: "https://i0.hdslb.com/cover.jpg".into(),
                aid: Some(100_001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: None,
                pubdate: None,
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 1000,
                page: 1,
                title: "P1".into(),
                duration_ms: 180_000,
            }],
            aid: Some(100_001),
            author_id: Some("10001".into()),
            author_avatar: None,
            pubdate: Some(1_730_000_000),
            stats: None,
            relation: None,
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
            url: "https://upos-sz-mirrorcos.bilivideo.com/s19.m4s".into(),
            backup_urls: Vec::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            referer: None,
            bytes: Some(vec![1, 2, 3]),
            quality,
        })
    }
    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        _observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        Ok(vec![0, 1])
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
    async fn related_videos(&self, _bvid: &str) -> Result<Vec<VideoSummary>, SourceError> {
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
            oid_str: aid.to_string(),
            reply_type: 1,
            total: 0,
            pinned: None,
            items: Vec::new(),
            next: 0,
            next_offset: None,
            is_end: true,
        })
    }
    async fn comments_main_typed(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        if oid == 404_404 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "啥都木有".into(),
            }));
        }
        if oid == 120_002 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 12002,
                message: "评论区已关闭".into(),
            }));
        }
        let mut page = self.comments_main(oid, sort, next, offset).await?;
        page.reply_type = reply_type;
        Ok(page)
    }
    async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        if root == 12006 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 12006,
                message: "没有该评论".into(),
            }));
        }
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
    async fn like_comment(&self, _aid: u64, _rpid: u64, _like: bool) -> Result<(), SourceError> {
        Ok(())
    }
    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
        Ok(())
    }
    async fn danmaku_list(&self, _cid: u64) -> Result<Vec<DanmakuItem>, SourceError> {
        Ok(Vec::new())
    }
    async fn interact_video(
        &self,
        _bvid: &str,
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
            name: "UP".into(),
            avatar_url: String::new(),
            sign: String::new(),
            level: 6,
            fans: 10,
            following_count: 2,
            archive_count: 1,
            like_num: 100,
            top_photo: None,
            following: false,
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
    async fn space_dynamics(
        &self,
        mid: &str,
        _offset: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(DynamicFeedPage {
            items: vec![
                DynamicFeedItem {
                    id: "190001".into(),
                    kind: "live".into(),
                    author_mid: mid.into(),
                    author_name: "音乐现场".into(),
                    author_avatar_url: "https://i0.hdslb.com/a.jpg".into(),
                    pub_ts: 1_730_000_000,
                    pub_time_label: "刚刚".into(),
                    text: "开播了".into(),
                    emotes: Vec::new(),
                    title: None,
                    video: None,
                    images: Vec::new(),
                    live: Some(DynamicLiveCard {
                        room_id: 21_452_505,
                        title: "现场直播间".into(),
                        cover_url: "https://i0.hdslb.com/live.jpg".into(),
                        area_name: "弹唱".into(),
                        live_status: 1,
                        online: 5000,
                        watched_text: "5000人看过".into(),
                    }),
                    pgc: None,
                    has_full_article: false,
                    forward_count: 0,
                    comment_count: 1,
                    like_count: 2,
                    liked: false,
                    orig: None,
                    comment_id_str: Some("190001".into()),
                    comment_type: Some(17),
                },
                DynamicFeedItem {
                    id: "190002".into(),
                    kind: "pgc".into(),
                    author_mid: mid.into(),
                    author_name: "纪录片".into(),
                    author_avatar_url: "https://i0.hdslb.com/b.jpg".into(),
                    pub_ts: 1_730_000_000,
                    pub_time_label: "1小时前".into(),
                    text: "更新啦".into(),
                    emotes: Vec::new(),
                    title: None,
                    video: None,
                    images: Vec::new(),
                    live: None,
                    pgc: Some(DynamicPgcCard {
                        ep_id: Some(216_794),
                        season_id: Some(24_439),
                        title: "人生一串".into(),
                        cover_url: "https://i0.hdslb.com/pgc.jpg".into(),
                        badge: "纪录片".into(),
                        play_text: "120万".into(),
                        duration_text: "31:09".into(),
                    }),
                    has_full_article: true,
                    forward_count: 0,
                    comment_count: 3,
                    like_count: 4,
                    liked: false,
                    orig: None,
                    comment_id_str: Some("190002".into()),
                    comment_type: Some(17),
                },
            ],
            offset: String::new(),
            has_more: false,
        })
    }
    async fn dynamic_detail(&self, dynamic_id: &str) -> Result<DynamicArticleDetail, SourceError> {
        Ok(DynamicArticleDetail {
            id: dynamic_id.into(),
            title: "长文标题".into(),
            author_mid: "10001".into(),
            author_name: "专栏作者".into(),
            author_avatar_url: "https://i0.hdslb.com/author.jpg".into(),
            pub_time_label: "2026-12-13".into(),
            blocks: vec![
                DynamicArticleBlock::Heading { text: "章节一".into() },
                DynamicArticleBlock::Paragraph { text: "正文".into() },
                DynamicArticleBlock::Image {
                    url: "https://i0.hdslb.com/art-img.jpg".into(),
                    width: 1200,
                    height: 800,
                    caption: Some("配图".into()),
                },
                DynamicArticleBlock::Divider,
            ],
            comment_id_str: Some(dynamic_id.into()),
            comment_type: Some(17),
            comment_count: 15,
            like_count: 88,
            ..Default::default()
        })
    }
    async fn live_room_detail(&self, room_id: u64) -> Result<LiveRoomDetail, SourceError> {
        Ok(LiveRoomDetail {
            room_id,
            short_id: 0,
            uid: "10001".into(),
            title: "多线路直播间".into(),
            uname: "音乐现场".into(),
            avatar_url: "https://i0.hdslb.com/a.jpg".into(),
            cover_url: "https://i0.hdslb.com/c.jpg".into(),
            keyframe_url: None,
            area_name: "弹唱".into(),
            online: 12_000,
            live_status: 1,
            description: "简介".into(),
            live_start_ts: Some(1_797_158_209),
            following: Some(true),
        })
    }
    async fn live_play_info(
        &self,
        room_id: u64,
        qn: Option<u32>,
    ) -> Result<LivePlayInfo, SourceError> {
        Ok(LivePlayInfo {
            room_id,
            current_qn: qn.unwrap_or(10_000),
            accept_qn: vec![LiveQualityOption {
                qn: 10_000,
                label: "原画".into(),
            }],
            stream_kind: "hls-fmp4".into(),
            urls: vec![
                format!("https://d1--cn-gotcha04.bilivideo.com/live/{room_id}/1.m3u8"),
                format!("https://d1--cn-gotcha04b.bilivideo.com/live/{room_id}/2.m3u8"),
                format!("https://d1--cn-gotcha208b.bilivideo.com/live/{room_id}/3.m3u8"),
                format!("https://cn-zjhz-cu-01-02.bilivideo.com/live/{room_id}/4.m3u8"),
                format!("https://d1--cn-extra5.bilivideo.com/live/{room_id}/5.m3u8"),
            ],
            candidates: Vec::new(),
        })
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
            folder_id,
            title: String::new(),
            intro: None,
            cover_url: None,
            media_count: 0,
            is_subscribed: false,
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
            favorited: false,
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
            bvid: bvid.unwrap_or_default().into(),
            cid,
            need_login: false,
            tracks: Vec::new(),
            chapters: Vec::new(),
        })
    }
    async fn fetch_subtitle_cues(&self, _url: &str) -> Result<Vec<SubtitleCue>, SourceError> {
        Ok(Vec::new())
    }
    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        Ok(Vec::new())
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
            cursor_business: String::new(),
            has_more: false,
        })
    }
    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Ok(())
    }
    fn session(&self) -> Option<String> {
        Some("SESSDATA=mock; bili_jct=mock_csrf".into())
    }
    fn logout(&self) {}
}

async fn make_host(dir: &std::path::Path, source: Arc<dyn SourceAdapter>) -> Arc<NativeHost> {
    let store = SqliteUserDataStore::open(&dir.join("user-data.sqlite3")).unwrap();
    NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: dir.to_path_buf(),
            source_mode: None,
        },
        store,
        source,
    )
    .await
    .unwrap()
}

async fn call_envelope(host: &NativeHost, method: &str, payload: Value) -> Value {
    let req = json!({
        "requestId": "req-19",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint19_rpc_live_multi_line_atomic_release_dynamic_detail_and_terminal_comment_errors() {
    let dir = tempfile::tempdir().unwrap();
    let host = make_host(dir.path(), Arc::new(Sprint19MockSource)).await;

    // 1. Capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for cap in [
        "live-multi-line",
        "live-room-following",
        "dynamic-rich-cards",
        "dynamic-article-detail",
        "comment-terminal-errors",
        "pgc-offline-download",
    ] {
        assert!(caps.contains(&cap), "missing capability {cap}");
    }

    // 2. Live room detail returns liveStartTs & following
    let detail = host
        .dispatch("live.roomDetail", json!({ "roomId": 21_452_505 }))
        .await
        .unwrap();
    assert_eq!(detail["liveStartTs"], 1_797_158_209u64);
    assert_eq!(detail["following"], true);

    // 3. Live playInfo caps at 4 lines, registers distinct proxy handles, and atomic release frees ALL 4!
    let play = host
        .dispatch("live.playInfo", json!({ "roomId": 21_452_505 }))
        .await
        .unwrap();
    let lines = play["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["label"], "主线");
    assert_eq!(lines[1]["label"], "线路 2");
    assert_eq!(lines[3]["label"], "线路 4");
    assert_eq!(play["sourceId"], lines[0]["sourceId"]);
    assert_eq!(play["streamUrl"], lines[0]["streamUrl"]);
    assert_ne!(lines[0]["streamUrl"], lines[1]["streamUrl"]);

    let released = host
        .dispatch("live.releasePlay", json!({ "sourceId": play["sourceId"] }))
        .await
        .unwrap();
    assert_eq!(released["released"], true);
    assert_eq!(released["releasedCount"], 4);

    // Second release confirms 0 leaked handles remain!
    let released_again = host
        .dispatch(
            "live.releasePlay",
            json!({ "sourceIds": [lines[0]["sourceId"], lines[1]["sourceId"], lines[2]["sourceId"], lines[3]["sourceId"]] }),
        )
        .await
        .unwrap();
    assert_eq!(released_again["released"], false);
    assert_eq!(released_again["releasedCount"], 0);

    // 4. Space dynamics emits proxied live & pgc cards + hasFullArticle
    let dyns = host
        .dispatch("space.dynamics", json!({ "mid": "10001" }))
        .await
        .unwrap();
    assert_eq!(dyns["items"][0]["kind"], "live");
    assert!(dyns["items"][0]["live"]["coverUrl"].as_str().unwrap().contains("/media/"));
    assert_eq!(dyns["items"][1]["kind"], "pgc");
    assert!(dyns["items"][1]["pgc"]["coverUrl"].as_str().unwrap().contains("/media/"));
    assert_eq!(dyns["items"][1]["hasFullArticle"], true);

    // 5. dynamic.detail returns structured blocks with proxied avatar & image URLs
    let art = host
        .dispatch("dynamic.detail", json!({ "dynamicId": "190004" }))
        .await
        .unwrap();
    assert_eq!(art["title"], "长文标题");
    assert!(art["authorAvatarUrl"].as_str().unwrap().contains("/media/"));
    assert_eq!(art["blocks"][0]["kind"], "heading");
    assert_eq!(art["blocks"][2]["kind"], "image");
    assert!(art["blocks"][2]["url"].as_str().unwrap().contains("/media/"));

    // 6. Terminal comment errors isolated cleanly; Sprint 18 COMMENT_NOT_FOUND preserved!
    let area_missing = call_envelope(
        &host,
        "comments.list",
        json!({ "oidStr": "404404", "replyType": 17 }),
    )
    .await;
    assert_eq!(area_missing["error"]["code"], "COMMENT_AREA_NOT_FOUND");
    assert_eq!(area_missing["error"]["retryable"], false);

    let disabled = call_envelope(
        &host,
        "comments.list",
        json!({ "oidStr": "120002", "replyType": 1 }),
    )
    .await;
    assert_eq!(disabled["error"]["code"], "COMMENTS_DISABLED");
    assert_eq!(disabled["error"]["retryable"], false);

    let reply_not_found = call_envelope(
        &host,
        "comments.replies",
        json!({ "oidStr": "100001", "replyType": 1, "root": 12006 }),
    )
    .await;
    assert_eq!(reply_not_found["error"]["code"], "COMMENT_NOT_FOUND");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint19_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let detail = host
        .dispatch("live.roomDetail", json!({ "roomId": 21_452_505 }))
        .await
        .unwrap();
    assert_eq!(detail["following"], true);
    assert!(detail["liveStartTs"].as_u64().unwrap_or(0) > 0);

    let play = host
        .dispatch("live.playInfo", json!({ "roomId": 21_452_505 }))
        .await
        .unwrap();
    assert_eq!(play["lines"].as_array().unwrap().len(), 3);
    let rel = host
        .dispatch("live.releasePlay", json!({ "sourceId": play["sourceId"] }))
        .await
        .unwrap();
    assert_eq!(rel["releasedCount"], 3);

    let art = host
        .dispatch("dynamic.detail", json!({ "dynamicId": "190010001" }))
        .await
        .unwrap();
    assert_eq!(art["blocks"].as_array().unwrap().len(), 7);

    let dyns = host
        .dispatch("space.dynamics", json!({ "mid": "19001" }))
        .await
        .unwrap();
    let kinds: Vec<&str> = dyns["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["kind"].as_str())
        .collect();
    assert!(kinds.contains(&"live"));
    assert!(kinds.contains(&"pgc"));

    let missing = call_envelope(
        &host,
        "comments.list",
        json!({ "oidStr": "404404", "replyType": 17 }),
    )
    .await;
    assert_eq!(missing["error"]["code"], "COMMENT_AREA_NOT_FOUND");

    let disabled = call_envelope(
        &host,
        "comments.list",
        json!({ "oidStr": "120002", "replyType": 1 }),
    )
    .await;
    assert_eq!(disabled["error"]["code"], "COMMENTS_DISABLED");
}
