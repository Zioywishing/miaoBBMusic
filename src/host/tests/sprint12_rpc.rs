use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentEmote, CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, DynamicFeedItem, DynamicFeedPage, DynamicImage, DynamicOriginItem, FeedPage,
    FollowingFeedPage, FollowingUp, FollowingVideoItem, HotSearchItem, InteractResult, MessageItem,
    MessageTarget, MessagesPage, MessagesUnread, SearchPage, SearchUsersPage,
    SpaceCollectionArchivesPage, SpaceCollectionSummary, SpaceCollectionsPage, SpaceProfile,
    SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation,
    VideoStats, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint12MockSource {
    authenticated: bool,
}

fn sample_video(bvid: &str, title: &str) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: title.into(),
        creator: "音乐现场".into(),
        duration_ms: 210_000,
        play_count: 50_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/s12-video.jpg".into(),
        aid: Some(120001),
        author_id: Some("946974".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/s12-up.jpg".into()),
        danmaku_count: Some(300),
        pubdate: Some(1_700_000_000),
        rcmd_reason: None,
        editorial_note: None,
    }
}

#[async_trait]
impl SourceAdapter for Sprint12MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k12".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(self.authenticated.then(|| SourceUser {
            id: "100".into(),
            name: "测试用户".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/me.jpg".into(),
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
        Ok(VideoDetail {
            summary: sample_video(video_id, "Detail"),
            description: String::new(),
            parts: vec![VideoPart {
                cid: 1000,
                page: 1,
                title: "P1".into(),
                duration_ms: 210_000,
            }],
            aid: Some(120001),
            author_id: Some("946974".into()),
            author_avatar: Some("https://i0.hdslb.com/bfs/face/s12-up.jpg".into()),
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
            backup_urls: Vec::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            bytes: None,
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
            name: "音乐现场".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/s12-up.jpg".into(),
            sign: String::new(),
            level: 6,
            fans: 1000,
            following_count: 50,
            archive_count: 20,
            like_num: 9000,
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

    async fn space_collections(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionsPage, SourceError> {
        Ok(SpaceCollectionsPage {
            items: vec![SpaceCollectionSummary {
                kind: "season".into(),
                id: 501,
                mid: mid.into(),
                title: "现场合集".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/col-cover.jpg".into(),
                description: "精选合集".into(),
                total: 2,
                updated_at: 1_700_100_000,
            }],
            page,
            page_size,
            total: 1,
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
            kind: kind.into(),
            id,
            title: "现场合集".into(),
            items: vec![sample_video("BV1COL000001", "合集第一集")],
            page,
            page_size,
            total: 1,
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
                live: None,
                pgc: None,
                has_full_article: false,
                    id: "d-draw-1".into(),
                    kind: "draw".into(),
                    author_mid: mid.into(),
                    author_name: "音乐现场".into(),
                    author_avatar_url: "https://i0.hdslb.com/bfs/face/s12-up.jpg".into(),
                    pub_ts: 1_700_100_000,
                    pub_time_label: "刚刚".into(),
                    text: "新照[doge]".into(),
                    emotes: vec![CommentEmote {
                        text: "[doge]".into(),
                        url: "https://i0.hdslb.com/bfs/emote/doge.png".into(),
                        size: 2,
                    }],
                    title: Some("后台照片".into()),
                    video: None,
                    images: vec![DynamicImage {
                        url: "https://i0.hdslb.com/bfs/new_dyn/pic1.jpg".into(),
                        width: 1200,
                        height: 800,
                    }],
                    forward_count: 2,
                    comment_count: 5,
                    like_count: 33,
                    liked: false,
                    orig: None,
                    comment_id_str: None,
                    comment_type: None,
                },
                DynamicFeedItem {
                live: None,
                pgc: None,
                has_full_article: false,
                    id: "d-fwd-2".into(),
                    kind: "forward".into(),
                    author_mid: mid.into(),
                    author_name: "音乐现场".into(),
                    author_avatar_url: "https://i0.hdslb.com/bfs/face/s12-up.jpg".into(),
                    pub_ts: 1_700_090_000,
                    pub_time_label: "1小时前".into(),
                    text: "转发动态".into(),
                    emotes: Vec::new(),
                    title: None,
                    video: None,
                    images: Vec::new(),
                    forward_count: 0,
                    comment_count: 1,
                    like_count: 4,
                    liked: true,
                    orig: Some(Box::new(DynamicOriginItem {
                        live: None,
                        pgc: None,
                        has_full_article: false,
                        deleted: true,
                        deleted_reason: Some("原动态已失效".into()),
                        id: "d-old".into(),
                        kind: "word".into(),
                        author_mid: String::new(),
                        author_name: String::new(),
                        text: String::new(),
                        emotes: Vec::new(),
                        video: None,
                        images: Vec::new(),
                    })),
                    comment_id_str: None,
                    comment_type: None,
                },
            ],
            offset: "cur-2".into(),
            has_more: false,
        })
    }

    async fn following_feed(
        &self,
        _offset: Option<&str>,
        _host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(FollowingFeedPage {
            items: vec![FollowingVideoItem {
                summary: sample_video("BV1FOL000001", "关注视频"),
                dynamic_id: "fol-av-1".into(),
                pub_ts: 1_700_120_000,
                pub_time_label: "10分钟前".into(),
            }],
            offset: "next-fol".into(),
            has_more: false,
        })
    }

    async fn following_dynamic_feed(
        &self,
        feed_type: &str,
        _offset: Option<&str>,
        _host_mid: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        let mut items = vec![
            DynamicFeedItem {
                live: None,
                pgc: None,
                has_full_article: false,
                id: "fol-av-1".into(),
                kind: "av".into(),
                author_mid: "946974".into(),
                author_name: "音乐现场".into(),
                author_avatar_url: "https://i0.hdslb.com/bfs/face/s12-up.jpg".into(),
                pub_ts: 1_700_120_000,
                pub_time_label: "10分钟前".into(),
                text: "新视频发布".into(),
                emotes: Vec::new(),
                title: None,
                video: Some(sample_video("BV1FOL000001", "关注视频")),
                images: Vec::new(),
                forward_count: 1,
                comment_count: 2,
                like_count: 9,
                liked: false,
                orig: None,
                comment_id_str: None,
                comment_type: None,
            },
            DynamicFeedItem {
                live: None,
                pgc: None,
                has_full_article: false,
                id: "fol-draw-2".into(),
                kind: "draw".into(),
                author_mid: "946974".into(),
                author_name: "音乐现场".into(),
                author_avatar_url: "https://i0.hdslb.com/bfs/face/s12-up.jpg".into(),
                pub_ts: 1_700_110_000,
                pub_time_label: "20分钟前".into(),
                text: "图文动态".into(),
                emotes: Vec::new(),
                title: None,
                video: None,
                images: vec![DynamicImage {
                    url: "https://i0.hdslb.com/bfs/new_dyn/fol-draw.jpg".into(),
                    width: 600,
                    height: 600,
                }],
                forward_count: 0,
                comment_count: 3,
                like_count: 11,
                liked: false,
                orig: None,
                comment_id_str: None,
                comment_type: None,
            },
        ];
        if feed_type == "draw" {
            items.retain(|item| item.kind == "draw" || item.kind == "word");
        } else if feed_type == "video" {
            items.retain(|item| item.kind == "av");
        }
        Ok(DynamicFeedPage {
            items,
            offset: "next-rich".into(),
            has_more: false,
        })
    }

    async fn dynamic_like(&self, _dynamic_id: &str, _like: bool) -> Result<(), SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(())
    }

    async fn messages_unread(&self) -> Result<MessagesUnread, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(MessagesUnread {
            reply: 1,
            at: 2,
            like: 3,
            system: 4,
            total: 10,
        })
    }

    async fn messages_reply(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 1,
                kind: "reply".into(),
                actor_mid: Some("55".into()),
                actor_name: "听众".into(),
                actor_avatar_url: Some("https://i0.hdslb.com/bfs/face/55.jpg".into()),
                extra_actors_count: 0,
                title: None,
                content: "回复内容".into(),
                source_excerpt: Some("原评论".into()),
                time: 1_700_000_000,
                target: Some(MessageTarget {
                    oid_str: Some("100001".into()),
                    dynamic_id: None,
                    reply_type: Some(1),
                    kind: "video".into(),
                    bvid: Some("BV1GJ411x7h7".into()),
                    aid: Some(80433022),
                    rpid: Some(901),
                    root_rpid: Some(900),
                    title: "经典现场".into(),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/msg-cover.jpg".into()),
                    uri: Some("https://www.bilibili.com/video/BV1GJ411x7h7".into()),
                    liked: false,
                }),
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }

    async fn messages_at(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(MessagesPage::default())
    }

    async fn messages_like(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(MessagesPage::default())
    }

    async fn messages_system(&self, _cursor: Option<u64>) -> Result<MessagesPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 99,
                kind: "system".into(),
                actor_mid: None,
                actor_name: "系统通知".into(),
                actor_avatar_url: None,
                extra_actors_count: 0,
                title: Some("系统提示".into()),
                content: "纯文本通知内容".into(),
                source_excerpt: None,
                time: 1_700_000_000,
                target: None,
            }],
            cursor_id: None,
            cursor_time: None,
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
            .then(|| "SESSDATA=ok; bili_jct=jct12".into())
    }

    fn logout(&self) {}
}

async fn envelope_call(host: &NativeHost, method: &str, payload: Value) -> Value {
    let req = serde_json::to_string(&json!({
        "requestId": "req-s12",
        "method": method,
        "payloadJson": serde_json::to_string(&payload).unwrap(),
        "protocolVersion": 1,
    }))
    .unwrap();
    let resp = host.handle_envelope_json(&req).await;
    serde_json::from_str(&resp).unwrap()
}

#[tokio::test]
async fn sprint12_space_dynamics_messages_settings_and_blocklist_redos_guard() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("s12.sqlite3");
    let store = SqliteUserDataStore::open(&db_path).unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            data_dir: dir.path().to_path_buf(),
            platform: "linux".into(),
            source_mode: None,
        },
        store,
        Arc::new(Sprint12MockSource {
            authenticated: true,
        }),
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
    for cap in [
        "space-collections",
        "space-dynamics",
        "rich-dynamics",
        "messages-inbox",
        "content-blocklist",
    ] {
        assert!(caps.contains(&cap), "missing capability {cap}");
    }

    // 2. Space collections, collection archives & dynamics — ALL images proxied!
    let cols = host
        .dispatch("space.collections", json!({ "mid": "946974" }))
        .await
        .unwrap();
    assert_eq!(cols["items"][0]["kind"], "season");
    assert!(cols["items"][0]["coverUrl"].as_str().unwrap().contains("/media/"));

    let col_arcs = host
        .dispatch(
            "space.collectionArchives",
            json!({ "mid": "946974", "kind": "season", "id": 501 }),
        )
        .await
        .unwrap();
    assert_eq!(col_arcs["items"][0]["bvid"], "BV1COL000001");
    assert!(
        col_arcs["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );

    let dyn_page = host
        .dispatch("space.dynamics", json!({ "mid": "946974" }))
        .await
        .unwrap();
    let d0 = &dyn_page["items"][0];
    assert_eq!(d0["kind"], "draw");
    assert!(d0["authorAvatarUrl"].as_str().unwrap().contains("/media/"));
    assert!(d0["images"][0]["url"].as_str().unwrap().contains("/media/"));
    assert!(d0["emotes"][0]["url"].as_str().unwrap().contains("/media/"));
    assert_eq!(d0["emotes"][0]["size"], 2);
    assert_eq!(dyn_page["items"][1]["orig"]["deleted"], true);
    assert_eq!(dyn_page["items"][1]["orig"]["deletedReason"], "原动态已失效");

    // 3. Rich following feed (`feedType: all | draw` + legacy omitted) + dynamic.like
    let rich_all = host
        .dispatch("following.feed", json!({ "feedType": "all" }))
        .await
        .unwrap();
    assert_eq!(rich_all["dynamics"].as_array().unwrap().len(), 2);
    assert_eq!(rich_all["items"].as_array().unwrap().len(), 1);

    let rich_draw = host
        .dispatch("following.feed", json!({ "feedType": "draw" }))
        .await
        .unwrap();
    assert_eq!(rich_draw["dynamics"].as_array().unwrap().len(), 1);
    assert_eq!(rich_draw["dynamics"][0]["kind"], "draw");

    let legacy_fol = host.dispatch("following.feed", json!({})).await.unwrap();
    assert_eq!(legacy_fol["items"].as_array().unwrap().len(), 1);
    assert_eq!(legacy_fol["dynamics"].as_array().unwrap().len(), 1);

    let liked = host
        .dispatch(
            "dynamic.like",
            json!({ "dynamicId": "fol-draw-2", "like": true }),
        )
        .await
        .unwrap();
    assert_eq!(liked["liked"], true);

    // 4. Messages inbox + proxied avatars & covers
    let unread = host.dispatch("messages.unread", json!({})).await.unwrap();
    assert_eq!(unread["total"], 10);

    let replies = host.dispatch("messages.reply", json!({})).await.unwrap();
    assert!(
        replies["items"][0]["actorAvatarUrl"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );
    assert!(
        replies["items"][0]["target"]["coverUrl"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );
    assert_eq!(replies["items"][0]["target"]["bvid"], "BV1GJ411x7h7");

    let sys = host.dispatch("messages.system", json!({})).await.unwrap();
    assert_eq!(sys["items"][0]["content"], "纯文本通知内容");

    // 5. Settings: showMessagesNav defaults false; danmaku preventOverlap defaults true & clamps 6 axes
    let snap = host
        .dispatch("app.getCoreSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(snap["settings"]["showMessagesNav"], false);

    let updated = host
        .dispatch(
            "settings.update",
            json!({
                "showMessagesNav": true,
                "danmaku": {
                    "enabled": true,
                    "opacity": 1.8,
                    "area": 0.1,
                    "fontSize": 99.0,
                    "speed": 0.1,
                    "blockTop": true,
                    "preventOverlap": false
                }
            }),
        )
        .await
        .unwrap();
    assert_eq!(updated["showMessagesNav"], true);
    assert_eq!(updated["danmaku"]["opacity"], 1.0);
    assert_eq!(updated["danmaku"]["area"], 0.25);
    assert_eq!(updated["danmaku"]["fontSize"], 28.0);
    assert_eq!(updated["danmaku"]["speed"], 0.6);
    assert_eq!(updated["danmaku"]["blockTop"], true);
    assert_eq!(updated["danmaku"]["preventOverlap"], false);

    // 6. Content Blocklist + ReDoS Guard + 200 cap + SQLite persistence across restart
    for bad_regex in [
        "(a+)+",
        "(a*)*",
        "(a+)*",
        "(a{1,5})+",
        "(?=abc)",
        "(?!abc)",
        "(?<=a)",
        "(?<!a)",
        r"(foo)\1",
        "a++",
        "a*+",
        "a{1,3}+",
        "a{1,3}?",
        "(+a)",
        "",
    ] {
        let env = envelope_call(
            &host,
            "blocklist.addKeyword",
            json!({ "pattern": bad_regex, "isRegex": true }),
        )
        .await;
        assert_eq!(
            env["error"]["code"], "INVALID_REQUEST",
            "expected ReDoS/invalid regex rejection for {bad_regex:?}, got {env}"
        );
    }

    // Too long (>80 chars) rejected
    let too_long = envelope_call(
        &host,
        "blocklist.addKeyword",
        json!({ "pattern": "a".repeat(81), "isRegex": false }),
    )
    .await;
    assert_eq!(too_long["error"]["code"], "INVALID_REQUEST");

    // Plain substring "(a+)+" (isRegex: false) and safe regex "^广告.*推广$" succeed!
    let bl1 = host
        .dispatch(
            "blocklist.addKeyword",
            json!({ "pattern": "(a+)+", "isRegex": false }),
        )
        .await
        .unwrap();
    assert_eq!(bl1["keywords"].as_array().unwrap().len(), 1);
    let bl2 = host
        .dispatch(
            "blocklist.addKeyword",
            json!({ "pattern": "^广告.*推广$", "isRegex": true }),
        )
        .await
        .unwrap();
    assert_eq!(bl2["keywords"].as_array().unwrap().len(), 2);

    // Case-insensitive dedup
    let bl_dup = host
        .dispatch(
            "blocklist.addKeyword",
            json!({ "pattern": "(A+)+", "isRegex": false }),
        )
        .await
        .unwrap();
    assert_eq!(bl_dup["keywords"].as_array().unwrap().len(), 2);

    // Add & dedup UP
    let bl_up = host
        .dispatch(
            "blocklist.addUp",
            json!({ "mid": "946974", "name": "测试UP" }),
        )
        .await
        .unwrap();
    assert_eq!(bl_up["ups"].as_array().unwrap().len(), 1);
    let kw_id = bl2["keywords"][0]["id"].as_str().unwrap().to_owned();

    // Restart NativeHost against same SQLite DB -> verify persistence of settings & blocklist!
    drop(host);
    let store2 = SqliteUserDataStore::open(&db_path).unwrap();
    let restarted = NativeHost::with_parts(
        HostConfig {
            data_dir: dir.path().to_path_buf(),
            platform: "linux".into(),
            source_mode: None,
        },
        store2,
        Arc::new(Sprint12MockSource {
            authenticated: false,
        }),
    )
    .await
    .unwrap();

    let snap2 = restarted
        .dispatch("app.getCoreSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(snap2["settings"]["showMessagesNav"], true);
    assert_eq!(snap2["settings"]["danmaku"]["preventOverlap"], false);

    let bl_reloaded = restarted.dispatch("blocklist.get", json!({})).await.unwrap();
    assert_eq!(bl_reloaded["keywords"].as_array().unwrap().len(), 2);
    assert_eq!(bl_reloaded["ups"].as_array().unwrap().len(), 1);

    // Remove keyword & UP
    let after_rm_kw = restarted
        .dispatch("blocklist.removeKeyword", json!({ "id": kw_id }))
        .await
        .unwrap();
    assert_eq!(after_rm_kw["keywords"].as_array().unwrap().len(), 1);
    let after_rm_up = restarted
        .dispatch("blocklist.removeUp", json!({ "mid": "946974" }))
        .await
        .unwrap();
    assert_eq!(after_rm_up["ups"].as_array().unwrap().len(), 0);

    // Unauthenticated guest -> AUTH_REQUIRED on messages.unread & dynamic.like
    let guest_msg = envelope_call(&restarted, "messages.unread", json!({})).await;
    assert_eq!(guest_msg["error"]["code"], "AUTH_REQUIRED");
    let guest_like = envelope_call(
        &restarted,
        "dynamic.like",
        json!({ "dynamicId": "1", "like": true }),
    )
    .await;
    assert_eq!(guest_like["error"]["code"], "AUTH_REQUIRED");

    // Verify 200-item cap on keywords
    for i in 1..200 {
        restarted
            .dispatch(
                "blocklist.addKeyword",
                json!({ "pattern": format!("kw-{i}"), "isRegex": false }),
            )
            .await
            .unwrap();
    }
    let over_cap = envelope_call(
        &restarted,
        "blocklist.addKeyword",
        json!({ "pattern": "kw-overflow", "isRegex": false }),
    )
    .await;
    assert_eq!(over_cap["error"]["code"], "INVALID_REQUEST");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint12_fixture_parity_space_dynamics_messages() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        data_dir: dir.path().to_path_buf(),
        platform: "linux".into(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let cols = host
        .dispatch("space.collections", json!({ "mid": "10001" }))
        .await
        .unwrap();
    assert_eq!(cols["items"].as_array().unwrap().len(), 2);

    let arcs = host
        .dispatch(
            "space.collectionArchives",
            json!({ "mid": "10001", "kind": "season", "id": 5001 }),
        )
        .await
        .unwrap();
    assert_eq!(arcs["items"].as_array().unwrap().len(), 3);

    let dyns = host
        .dispatch("space.dynamics", json!({ "mid": "10001" }))
        .await
        .unwrap();
    let kinds: Vec<&str> = dyns["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["kind"].as_str())
        .collect();
    assert_eq!(kinds, vec!["av", "draw", "forward", "word"]);
    assert_eq!(dyns["items"][2]["orig"]["deleted"], true);

    let unread = host.dispatch("messages.unread", json!({})).await.unwrap();
    assert_eq!(unread["total"], 7);
    let replies = host.dispatch("messages.reply", json!({})).await.unwrap();
    assert_eq!(replies["items"].as_array().unwrap().len(), 1);
    let ats = host.dispatch("messages.at", json!({})).await.unwrap();
    assert_eq!(ats["items"].as_array().unwrap().len(), 1);
    let likes = host.dispatch("messages.like", json!({})).await.unwrap();
    assert_eq!(likes["items"][0]["extraActorsCount"], 4);
    let sys = host.dispatch("messages.system", json!({})).await.unwrap();
    assert_eq!(sys["items"].as_array().unwrap().len(), 1);
}
