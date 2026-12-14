use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, DynamicFeedItem, DynamicFeedPage, FeedPage, FollowingFeedPage, FollowingUp,
    HotSearchItem, InteractResult, PgcFollowItem, PgcFollowPage, ResolvedShortLink, SearchPage,
    SearchPgcItem, SearchPgcPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue,
    SubtitleTracksPage, VideoDetail, VideoPart, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{
    BilibiliError, QrLogin, classify_bilibili_url, validate_short_link_entry,
};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct RecordedCommentCall {
    list: Option<(u64, u32)>,
    replies: Option<(u64, u32, u64)>,
    post: Option<(u64, u32)>,
    like: Option<(u64, u32, u64, bool)>,
    delete: Option<(u64, u32, u64)>,
}

struct Sprint16MockSource {
    authenticated: bool,
    recorded: Mutex<RecordedCommentCall>,
}

impl Sprint16MockSource {
    fn new(authenticated: bool) -> Self {
        Self {
            authenticated,
            recorded: Mutex::new(RecordedCommentCall::default()),
        }
    }
}

fn mock_comment(rpid: u64, msg: &str) -> CommentItem {
    CommentItem {
        rpid,
        root: 0,
        parent: 0,
        member_mid: "2002".into(),
        member_name: "测试用户".into(),
        member_avatar: "https://i0.hdslb.com/bfs/face/s16.jpg".into(),
        member_level: 6,
        is_up: false,
        is_pinned: false,
        message: msg.into(),
        emotes: Vec::new(),
        pictures: Vec::new(),
                mentions: Default::default(),
        like_count: 3,
        liked: false,
        up_liked: false,
        reply_count: 1,
        ctime: 1_700_000_000,
        location: None,
        replies_preview: Vec::new(),
    }
}

#[async_trait]
impl SourceAdapter for Sprint16MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k16".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        if self.authenticated {
            Ok(Some(SourceUser {
                id: "10001".into(),
                name: "喵春".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/s16.jpg".into(),
            }))
        } else {
            Ok(None)
        }
    }

    async fn search(&self, _query: &str, page: u32) -> Result<SearchPage, SourceError> {
        Ok(SearchPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }

    async fn search_pgc(
        &self,
        keyword: &str,
        search_type: &str,
        page: u32,
    ) -> Result<SearchPgcPage, SourceError> {
        Ok(SearchPgcPage {
            search_type: search_type.to_owned(),
            items: vec![SearchPgcItem {
                season_id: if search_type == "media_ft" { 24_439 } else { 28_747 },
                media_id: 102_392,
                title: format!("{keyword} · 正片"),
                org_title: String::new(),
                cover_url: "https://i0.hdslb.com/bfs/bangumi/s16.jpg".into(),
                season_type: if search_type == "media_ft" { 3 } else { 4 },
                season_type_name: if search_type == "media_ft" { "纪录片" } else { "国创" }.into(),
                areas: "中国大陆".into(),
                styles: vec!["美食".into(), "社会".into()],
                pubtime: 1_529_492_400,
                index_show: "全6集".into(),
                ep_count: 6,
                score: Some("9.8".into()),
                score_users: 150_000,
                desc: "简介文本".into(),
                badge: Some("出品".into()),
            }],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn resolve_short_link(&self, raw_url: &str) -> Result<ResolvedShortLink, SourceError> {
        let parsed = reqwest::Url::parse(raw_url.trim()).map_err(|_| {
            SourceError::Bilibili(BilibiliError::InvalidShortLink("短链格式无效".into()))
        })?;
        validate_short_link_entry(&parsed)?;
        let target = reqwest::Url::parse(
            "https://www.bilibili.com/bangumi/play/ep216794?t=83&vd_source=strip",
        )
        .unwrap();
        Ok(classify_bilibili_url(&target))
    }

    async fn pgc_follow_list(
        &self,
        _vmid: &str,
        follow_type: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        Ok(PgcFollowPage {
            follow_type,
            follow_status: 0,
            items: vec![PgcFollowItem {
                season_id: if follow_type == 2 { 24_439 } else { 28_747 },
                media_id: 102_392,
                title: if follow_type == 2 { "人生一串" } else { "凡人修仙传" }.into(),
                cover_url: "https://i0.hdslb.com/bfs/bangumi/s16-follow.jpg".into(),
                season_type: if follow_type == 2 { 3 } else { 4 },
                season_type_name: if follow_type == 2 { "纪录片" } else { "国创" }.into(),
                areas: vec!["中国大陆".into()],
                badge: Some("出品".into()),
                is_finish: follow_type == 2,
                total_count: if follow_type == 2 { 6 } else { -1 },
                index_show: if follow_type == 2 { "全6集" } else { "更新至第284话" }.into(),
                progress: "看到第2集 12:34".into(),
                first_ep_id: Some(216_794),
                follow_status: 2,
            }],
            page,
            page_size,
            total: 1,
            has_more: false,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: video_id.into(),
                title: "视频".into(),
                creator: "UP".into(),
                duration_ms: 120_000,
                play_count: 100,
                cover_url: "https://i0.hdslb.com/bfs/archive/s16.jpg".into(),
                aid: Some(160_001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(10),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 160_001,
                page: 1,
                title: "P1".into(),
                duration_ms: 120_000,
            }],
            aid: Some(160_001),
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
        _video_id: &str,
        _part_id: &str,
        quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        Ok(PlayableStream {
            url: "https://upos-sz-mirrorcos.bilivideo.com/s16.m4s".into(),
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
        _category: &str,
        page: u32,
        _fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        Ok(FeedPage {
            category: "rcmd".into(),
            items: Vec::new(),
            page,
            fresh_idx: 1,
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
        self.comments_main_typed(aid, 1, "hot", next, None).await
    }

    async fn comments_main_typed(
        &self,
        oid: u64,
        reply_type: u32,
        _sort: &str,
        next: u64,
        _offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        self.recorded.lock().unwrap().list = Some((oid, reply_type));
        Ok(CommentsPage {
            aid: oid,
            oid_str: oid.to_string(),
            reply_type,
            total: 1,
            next: next + 1,
            next_offset: None,
            is_end: true,
            pinned: None,
            items: vec![mock_comment(700_001, "雪花ID精确无截断")],
        })
    }

    async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        self.comments_replies_typed(aid, 1, root, page, page_size)
            .await
    }

    async fn comments_replies_typed(
        &self,
        oid: u64,
        reply_type: u32,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        self.recorded.lock().unwrap().replies = Some((oid, reply_type, root));
        Ok(CommentRepliesPage {
            aid: oid,
            root: Some(mock_comment(root, "主评")),
            items: vec![mock_comment(700_002, "子回复")],
            page,
            page_size,
            total: 1,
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
        _root: Option<u64>,
        _parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        self.recorded.lock().unwrap().post = Some((oid, reply_type));
        Ok(mock_comment(700_999, message))
    }

    async fn like_comment(&self, aid: u64, rpid: u64, liked: bool) -> Result<(), SourceError> {
        self.like_comment_typed(aid, 1, rpid, liked).await
    }

    async fn like_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
        liked: bool,
    ) -> Result<(), SourceError> {
        self.recorded.lock().unwrap().like = Some((oid, reply_type, rpid, liked));
        Ok(())
    }

    async fn delete_comment(&self, aid: u64, rpid: u64) -> Result<(), SourceError> {
        self.delete_comment_typed(aid, 1, rpid).await
    }

    async fn delete_comment_typed(
        &self,
        oid: u64,
        reply_type: u32,
        rpid: u64,
    ) -> Result<(), SourceError> {
        self.recorded.lock().unwrap().delete = Some((oid, reply_type, rpid));
        Ok(())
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

    async fn following_dynamic_feed(
        &self,
        _feed_type: &str,
        _offset: Option<&str>,
        _host_mid: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(DynamicFeedPage {
            items: vec![DynamicFeedItem {
                live: None,
                pgc: None,
                has_full_article: false,
                id: "1029384756192837465".into(),
                kind: "forward".into(),
                author_mid: "10001".into(),
                author_name: "作者".into(),
                author_avatar_url: "https://i0.hdslb.com/bfs/face/s16.jpg".into(),
                pub_ts: 1_700_000_000,
                pub_time_label: "刚刚".into(),
                text: "转发动态带19位雪花评论ID".into(),
                emotes: Vec::new(),
                title: None,
                video: None,
                images: Vec::new(),
                forward_count: 1,
                comment_count: 5,
                like_count: 9,
                liked: false,
                orig: None,
                comment_id_str: Some("1029384756192837465".into()),
                comment_type: Some(17),
            }],
            offset: String::new(),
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
        add_folder_ids: &[u64],
        del_folder_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError> {
        Ok(CloudFavoriteDealResult {
            aid,
            added_folder_ids: add_folder_ids.to_vec(),
            removed_folder_ids: del_folder_ids.to_vec(),
            favorited: !add_folder_ids.is_empty(),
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
            has_more: false,
            cursor_business: String::new(),
        })
    }

    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Ok(())
    }

    fn session(&self) -> Option<String> {
        self.authenticated
            .then(|| "SESSDATA=mock; bili_jct=mock_csrf".into())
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
        "requestId": "req-16",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint16_search_pgc_short_link_ssrf_and_follow_list_rpcs() {
    let dir = tempfile::tempdir().unwrap();
    let host = make_host(dir.path(), Arc::new(Sprint16MockSource::new(true))).await;

    // 1. Handshake advertises all 4 Sprint 16 capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps = hs["capabilities"].as_array().unwrap();
    for cap in [
        "pgc-search",
        "short-link-resolve",
        "pgc-follow-list",
        "dynamic-comments",
    ] {
        assert!(caps.iter().any(|c| c.as_str() == Some(cap)), "missing cap {cap}");
    }

    // 2. search.pgc proxies covers and validates searchType
    let pgc_res = host
        .dispatch(
            "search.pgc",
            json!({ "keyword": "人生一串", "searchType": "media_ft", "page": 1 }),
        )
        .await
        .unwrap();
    assert_eq!(pgc_res["searchType"], "media_ft");
    assert_eq!(pgc_res["items"][0]["seasonId"], 24_439);
    assert!(
        pgc_res["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );
    let bad_search = call_envelope(
        &host,
        "search.pgc",
        json!({ "keyword": "x", "searchType": "invalid" }),
    )
    .await;
    assert_eq!(bad_search["error"]["code"], "INVALID_REQUEST");

    // 3. link.resolveShort resolves valid b23.tv & maps SSRF to INVALID_REQUEST
    let resolved = host
        .dispatch("link.resolveShort", json!({ "url": "https://b23.tv/ep216794" }))
        .await
        .unwrap();
    assert_eq!(resolved["targetKind"], "pgc");
    assert_eq!(resolved["epId"], 216_794);
    assert_eq!(resolved["startSeconds"], 83);
    assert!(!resolved["resolvedUrl"].as_str().unwrap().contains("vd_source"));

    let ssrf = call_envelope(
        &host,
        "link.resolveShort",
        json!({ "url": "https://b23.tv.evil.com/phish" }),
    )
    .await;
    assert_eq!(ssrf["error"]["code"], "INVALID_REQUEST");

    // 4. pgc.followList returns proxied covers & validates followType
    let follow_res = host
        .dispatch("pgc.followList", json!({ "followType": 2, "page": 1, "pageSize": 15 }))
        .await
        .unwrap();
    assert_eq!(follow_res["followType"], 2);
    assert_eq!(follow_res["items"][0]["seasonId"], 24_439);
    assert_eq!(follow_res["items"][0]["areas"][0], "中国大陆");
    assert!(
        follow_res["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );

    // Unauthenticated pgc.followList -> AUTH_REQUIRED
    let guest_dir = tempfile::tempdir().unwrap();
    let guest_host = make_host(guest_dir.path(), Arc::new(Sprint16MockSource::new(false))).await;
    let unauth = call_envelope(&guest_host, "pgc.followList", json!({ "followType": 1 })).await;
    assert_eq!(unauth["error"]["code"], "AUTH_REQUIRED");
}

#[tokio::test]
async fn sprint16_dynamic_comment_oid_str_64bit_snowflake_zero_truncation() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint16MockSource::new(true));
    let host = make_host(dir.path(), mock.clone()).await;

    // 19-digit snowflake ID strictly exceeds IEEE 754 Number.MAX_SAFE_INTEGER (9007199254740991)!
    let snowflake_str = "1029384756192837465";
    let snowflake_u64: u64 = snowflake_str.parse().unwrap();
    assert!(snowflake_u64 > 9_007_199_254_740_991);

    // 1. following.feed emits commentIdStr + commentType on dynamics[]
    let feed = host
        .dispatch("following.feed", json!({ "feedType": "all" }))
        .await
        .unwrap();
    assert_eq!(feed["dynamics"][0]["commentIdStr"], snowflake_str);
    assert_eq!(feed["dynamics"][0]["commentType"], 17);

    // 2. All 5 comments.* RPCs parse oidStr into exact 64-bit u64 + replyType=17 with zero precision loss!
    let list = host
        .dispatch(
            "comments.list",
            json!({ "oidStr": snowflake_str, "replyType": 17, "sort": "hot" }),
        )
        .await
        .unwrap();
    assert_eq!(list["oidStr"], snowflake_str);
    assert_eq!(list["replyType"], 17);
    assert_eq!(mock.recorded.lock().unwrap().list, Some((snowflake_u64, 17)));

    let replies = host
        .dispatch(
            "comments.replies",
            json!({ "oidStr": snowflake_str, "replyType": 17, "root": 700001 }),
        )
        .await
        .unwrap();
    assert_eq!(replies["oidStr"], snowflake_str);
    assert_eq!(replies["replyType"], 17);
    assert_eq!(
        mock.recorded.lock().unwrap().replies,
        Some((snowflake_u64, 17, 700_001))
    );

    let post = host
        .dispatch(
            "comments.post",
            json!({ "oidStr": snowflake_str, "replyType": 17, "message": "19位雪花评论" }),
        )
        .await
        .unwrap();
    assert_eq!(post["oidStr"], snowflake_str);
    assert_eq!(post["replyType"], 17);
    assert_eq!(mock.recorded.lock().unwrap().post, Some((snowflake_u64, 17)));

    let like = host
        .dispatch(
            "comments.like",
            json!({ "oidStr": snowflake_str, "replyType": 17, "rpid": 700001, "liked": true }),
        )
        .await
        .unwrap();
    assert_eq!(like["oidStr"], snowflake_str);
    assert_eq!(like["replyType"], 17);
    assert_eq!(
        mock.recorded.lock().unwrap().like,
        Some((snowflake_u64, 17, 700_001, true))
    );

    let del = host
        .dispatch(
            "comments.delete",
            json!({ "oidStr": snowflake_str, "replyType": 17, "rpid": 700999 }),
        )
        .await
        .unwrap();
    assert_eq!(del["oidStr"], snowflake_str);
    assert_eq!(del["replyType"], 17);
    assert_eq!(del["deleted"], true);
    assert_eq!(
        mock.recorded.lock().unwrap().delete,
        Some((snowflake_u64, 17, 700_999))
    );
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint16_fixture_source_parity_search_pgc_short_link_follow_and_dyn_comments() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let bangumi = host
        .dispatch("search.pgc", json!({ "keyword": "凡人", "searchType": "media_bangumi" }))
        .await
        .unwrap();
    assert!(!bangumi["items"].as_array().unwrap().is_empty());

    let short_ok = host
        .dispatch("link.resolveShort", json!({ "url": "https://b23.tv/ep216794" }))
        .await
        .unwrap();
    assert_eq!(short_ok["targetKind"], "pgc");
    assert_eq!(short_ok["epId"], 216_794);

    let short_ssrf = call_envelope(
        &host,
        "link.resolveShort",
        json!({ "url": "https://127.0.0.1/evil" }),
    )
    .await;
    assert_eq!(short_ssrf["error"]["code"], "INVALID_REQUEST");

    let follow1 = host
        .dispatch("pgc.followList", json!({ "followType": 1 }))
        .await
        .unwrap();
    assert!(!follow1["items"].as_array().unwrap().is_empty());

    let dyn_comments = host
        .dispatch(
            "comments.list",
            json!({ "oidStr": "1029384756192837465", "replyType": 17 }),
        )
        .await
        .unwrap();
    assert_eq!(dyn_comments["oidStr"], "1029384756192837465");
    assert_eq!(dyn_comments["replyType"], 17);
    assert!(!dyn_comments["items"].as_array().unwrap().is_empty());
}
