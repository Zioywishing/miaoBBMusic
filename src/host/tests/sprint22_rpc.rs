use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    MessageItem, MessageTarget, MessagesPage, PgcTimelineDay, PgcTimelineEpisode,
    PgcTimelineResult, SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue,
    SubtitleTracksPage, VideoDetail, VideoPart, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Sprint22MockSource {
    like_calls: Mutex<Vec<(u64, u32, u64, bool)>>,
    post_calls: Mutex<Vec<(u64, u32, String, Option<u64>, Option<u64>)>>,
    timeline_calls: Mutex<Vec<(u8, u8, u8, bool)>>,
}

#[async_trait]
impl SourceAdapter for Sprint22MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k22".into(),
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
    async fn detail(&self, bvid: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: "Sprint22 Test".into(),
                creator: "UP".into(),
                duration_ms: 180_000,
                cover_url: "https://i0.hdslb.com/c.jpg".into(),
                play_count: 100,
                aid: Some(22_001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(5),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 22_010,
                title: "P1".into(),
                duration_ms: 180_000,
                page: 1,
            }],
            aid: Some(22_001),
            author_id: Some("10001".into()),
            author_avatar: None,
            pubdate: Some(1_700_000_000),
            stats: None,
            relation: None,
            season: None,
            pgc: None,
            staff: Vec::new(),
        })
    }
    async fn playable(
        &self,
        _bvid: &str,
        _part_id: &str,
        _quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        Err(SourceError::PartNotFound)
    }
    async fn download_audio(
        &self,
        _bvid: &str,
        _part_id: &str,
        _observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        Ok(Vec::new())
    }
    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        _fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        Ok(FeedPage {
            category: category.into(),
            items: Vec::new(),
            page,
            has_more: false,
            fresh_idx: 1,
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
        _cursor: u64,
        _pagination_str: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        let mut mentions = BTreeMap::new();
        mentions.insert("滑稽子-".into(), "1418029998".into());
        Ok(CommentsPage {
            aid,
            oid_str: aid.to_string(),
            reply_type: 1,
            total: 2,
            next: 1,
            next_offset: None,
            is_end: true,
            pinned: None,
            items: vec![
                CommentItem {
                    rpid: 1001,
                    root: 0,
                    parent: 0,
                    member_mid: "10001".into(),
                    member_name: "评论A".into(),
                    member_avatar: "https://i0.hdslb.com/a.jpg".into(),
                    member_level: 6,
                    is_up: false,
                    is_pinned: false,
                    message: "@滑稽子- 好听！".into(),
                    emotes: Vec::new(),
                    pictures: Vec::new(),
                    mentions,
                    like_count: 10,
                    liked: false,
                    up_liked: false,
                    reply_count: 0,
                    ctime: 1_700_000_000,
                    location: None,
                    replies_preview: Vec::new(),
                },
                CommentItem {
                    rpid: 1002,
                    root: 0,
                    parent: 0,
                    member_mid: "10002".into(),
                    member_name: "普通评论".into(),
                    member_avatar: "https://i0.hdslb.com/b.jpg".into(),
                    member_level: 5,
                    is_up: false,
                    is_pinned: false,
                    message: "没有提及任何人".into(),
                    emotes: Vec::new(),
                    pictures: Vec::new(),
                    mentions: BTreeMap::new(),
                    like_count: 1,
                    liked: false,
                    up_liked: false,
                    reply_count: 0,
                    ctime: 1_700_000_001,
                    location: None,
                    replies_preview: Vec::new(),
                },
            ],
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
        aid: u64,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        self.post_comment_typed(aid, 1, message, root, parent).await
    }
    async fn post_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        self.post_calls
            .lock()
            .unwrap()
            .push((oid, reply_type, message.to_owned(), root, parent));
        Ok(CommentItem {
            rpid: 88_001,
            root: root.unwrap_or(0),
            parent: parent.unwrap_or(0),
            member_mid: "40870994".into(),
            member_name: "今春杪".into(),
            member_avatar: "https://i0.hdslb.com/me.jpg".into(),
            member_level: 6,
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
            ctime: 1_700_000_500,
            location: None,
            replies_preview: Vec::new(),
        })
    }
    async fn like_comment(
        &self,
        aid: u64,
        rpid: u64,
        liked: bool,
    ) -> Result<(), SourceError> {
        self.like_comment_typed(aid, 1, rpid, liked).await
    }
    async fn like_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
        liked: bool,
    ) -> Result<(), SourceError> {
        self.like_calls
            .lock()
            .unwrap()
            .push((oid, reply_type, rpid, liked));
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
        _owner_mid: Option<&str>,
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
            fans: 0,
            following_count: 0,
            archive_count: 0,
            like_num: 0,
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
        add_folder_ids: &[u64],
        del_folder_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError> {
        Ok(CloudFavoriteDealResult {
            aid,
            added_folder_ids: add_folder_ids.to_vec(),
            removed_folder_ids: del_folder_ids.to_vec(),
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
            cursor_business: String::new(),
            has_more: false,
        })
    }
    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Ok(())
    }
    async fn messages_reply(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 22_001,
                kind: "reply".into(),
                actor_mid: Some("10002".into()),
                actor_name: "吉他听众".into(),
                actor_avatar_url: Some("https://i0.hdslb.com/u2.jpg".into()),
                extra_actors_count: 0,
                title: None,
                content: "动态回复测试".into(),
                source_excerpt: Some("原动态".into()),
                time: 1_700_000_100,
                target: Some(MessageTarget {
                    kind: "dynamic".into(),
                    bvid: None,
                    aid: None,
                    oid_str: Some("9876543210123456789".into()),
                    dynamic_id: Some("9876543210123456789".into()),
                    reply_type: Some(17),
                    rpid: Some(5502),
                    root_rpid: Some(5501),
                    title: "排练动态".into(),
                    cover_url: Some("https://i0.hdslb.com/dyn.jpg".into()),
                    uri: Some("https://t.bilibili.com/9876543210123456789".into()),
                    liked: true,
                }),
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }
    async fn pgc_timeline(
        &self,
        timeline_type: u8,
        before: u8,
        after: u8,
        force_refresh: bool,
    ) -> Result<PgcTimelineResult, SourceError> {
        self.timeline_calls
            .lock()
            .unwrap()
            .push((timeline_type, before, after, force_refresh));
        Ok(PgcTimelineResult {
            timeline_type,
            days: vec![PgcTimelineDay {
                date: "12-14".into(),
                date_ts: 1_797_177_600,
                day_of_week: 1,
                is_today: true,
                episodes: vec![PgcTimelineEpisode {
                    season_id: 34_430,
                    ep_id: 374_625,
                    title: "咒术回战".into(),
                    cover_url: "https://i0.hdslb.com/bfs/bangumi/jjk.jpg".into(),
                    pub_time: "00:30".into(),
                    pub_ts: 1_797_179_400,
                    pub_index: "第12话".into(),
                    published: true,
                    delayed: false,
                    delay_index: String::new(),
                    delay_reason: String::new(),
                    follows: "528万追番".into(),
                }],
            }],
        })
    }
    fn session(&self) -> Option<String> {
        None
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
        "requestId": "req-22",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint22_rpc_mentions_message_liked_19digit_oid_and_pgc_timeline() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Sprint22MockSource::default());
    let host = make_host(dir.path(), source.clone()).await;

    // 1. Handshake advertises Sprint 22 capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(caps.contains(&"comment-mentions"));
    assert!(caps.contains(&"message-quick-reply"));
    assert!(caps.contains(&"pgc-timeline"));

    // 2. comments.list emits mentions only when non-empty
    let comments = host
        .dispatch("comments.list", json!({ "videoId": "BV1S22", "aid": 22001 }))
        .await
        .unwrap();
    let items = comments["items"].as_array().unwrap();
    assert_eq!(items[0]["mentions"]["滑稽子-"], "1418029998");
    assert!(
        items[1].get("mentions").is_none(),
        "empty mentions must be omitted"
    );

    // 3. messages.reply emits target.liked
    let msgs = host.dispatch("messages.reply", json!({})).await.unwrap();
    assert_eq!(msgs["items"][0]["target"]["liked"], true);
    assert_eq!(msgs["items"][0]["target"]["oidStr"], "9876543210123456789");
    assert_eq!(msgs["items"][0]["target"]["replyType"], 17);

    // 4. comments.like & comments.post work with pure 19-digit dynamic { oidStr, replyType: 17 } (no videoId)
    let like_res = host
        .dispatch(
            "comments.like",
            json!({
                "oidStr": "9876543210123456789",
                "replyType": 17,
                "rpid": 5502,
                "liked": true
            }),
        )
        .await
        .unwrap();
    assert_eq!(like_res["oidStr"], "9876543210123456789");
    assert_eq!(like_res["replyType"], 17);
    assert_eq!(like_res["liked"], true);
    assert_eq!(
        *source.like_calls.lock().unwrap(),
        vec![(9_876_543_210_123_456_789_u64, 17, 5502, true)]
    );

    let post_res = host
        .dispatch(
            "comments.post",
            json!({
                "oidStr": "9876543210123456789",
                "replyType": 17,
                "message": "回复 @吉他听众 : 谢谢！",
                "root": 5501,
                "parent": 5502
            }),
        )
        .await
        .unwrap();
    assert_eq!(post_res["oidStr"], "9876543210123456789");
    assert_eq!(post_res["replyType"], 17);
    assert_eq!(
        *source.post_calls.lock().unwrap(),
        vec![(
            9_876_543_210_123_456_789_u64,
            17,
            "回复 @吉他听众 : 谢谢！".into(),
            Some(5501),
            Some(5502)
        )]
    );

    // 5. pgc.timeline proxies covers, clamps before/after, forwards forceRefresh, works for guests, rejects invalid type
    let tl = host
        .dispatch(
            "pgc.timeline",
            json!({ "timelineType": 1, "before": 9, "after": 8, "forceRefresh": true }),
        )
        .await
        .unwrap();
    assert_eq!(tl["timelineType"], 1);
    let ep = &tl["days"][0]["episodes"][0];
    assert!(
        ep["coverUrl"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:"),
        "timeline coverUrl must be proxied through local media gateway"
    );
    assert_eq!(ep["coverResourceId"], ep["coverUrl"]);
    assert_eq!(*source.timeline_calls.lock().unwrap(), vec![(1, 6, 6, true)]);

    let bad_env = call_envelope(&host, "pgc.timeline", json!({ "timelineType": 2 })).await;
    assert_eq!(bad_env["error"]["code"], "INVALID_REQUEST");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint22_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // Comments fixture carries mentions on sub-reply
    let comments = host
        .dispatch("comments.list", json!({ "videoId": "BV1FIXTURE001" }))
        .await
        .unwrap();
    assert_eq!(
        comments["items"][0]["repliesPreview"][0]["mentions"]["乐迷小安"],
        "20001"
    );

    // Messages fixture carries target.liked (false on reply, true on at)
    let reply_msgs = host.dispatch("messages.reply", json!({})).await.unwrap();
    assert_eq!(reply_msgs["items"][0]["target"]["liked"], false);
    let at_msgs = host.dispatch("messages.at", json!({})).await.unwrap();
    assert_eq!(at_msgs["items"][0]["target"]["liked"], true);

    // 13-day timeline for both 番剧 (1) and 国创 (4) with proxied covers
    for timeline_type in [1, 4] {
        let tl = host
            .dispatch("pgc.timeline", json!({ "timelineType": timeline_type }))
            .await
            .unwrap();
        assert_eq!(tl["timelineType"], timeline_type);
        let days = tl["days"].as_array().unwrap();
        assert_eq!(days.len(), 13);
        let today = days.iter().find(|d| d["isToday"] == true).expect("today");
        let eps = today["episodes"].as_array().unwrap();
        assert!(eps.len() >= 2);
        assert!(
            eps[0]["coverUrl"]
                .as_str()
                .unwrap()
                .starts_with("http://127.0.0.1:")
        );
    }
}
