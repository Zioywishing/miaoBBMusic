use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    MessageItem, MessageTarget, MessagesPage, SearchPage, SearchUsersPage,
    SpaceFavoriteFoldersPage, SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoDetail, VideoPart, VideoSummary, WatchLaterPage, WeeklySeriesIssue,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint18MockSource {
    authenticated: bool,
    subscribed: Mutex<HashSet<u64>>,
    last_tid: Mutex<Option<u32>>,
    last_weekly_number: Mutex<Option<u32>>,
}

impl Sprint18MockSource {
    fn new(authenticated: bool) -> Self {
        Self {
            authenticated,
            subscribed: Mutex::new(HashSet::from([3_900_000_001])),
            last_tid: Mutex::new(None),
            last_weekly_number: Mutex::new(None),
        }
    }
}

#[async_trait]
impl SourceAdapter for Sprint18MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k18".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(self.authenticated.then(|| SourceUser {
            id: "40870994".into(),
            name: "今春杪".into(),
            avatar_url: "https://i0.hdslb.com/avatar.jpg".into(),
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

    async fn search_filtered_with_tid(
        &self,
        _query: &str,
        page: u32,
        _order: Option<&str>,
        _duration: Option<u8>,
        tid: Option<u32>,
    ) -> Result<SearchPage, SourceError> {
        *self.last_tid.lock().unwrap() = tid;
        Ok(SearchPage {
            items: vec![VideoSummary {
                bvid: format!("BV1TID{:06}", tid.unwrap_or(0)),
                title: format!("分区 {} 视频", tid.unwrap_or(0)),
                creator: "测试UP".into(),
                duration_ms: 120_000,
                play_count: 1000,
                cover_url: "https://i0.hdslb.com/bfs/archive/tid.jpg".into(),
                aid: Some(1001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: None,
                pubdate: None,
                rcmd_reason: None,
                editorial_note: None,
            }],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn detail(&self, bvid: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: "Detail".into(),
                creator: "UP".into(),
                duration_ms: 1000,
                play_count: 1,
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
                duration_ms: 1000,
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
            url: "https://upos-sz-mirrorcos.bilivideo.com/s18.m4s".into(),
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
        if root == 404 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "not found".into(),
            }));
        }
        Ok(CommentRepliesPage {
            aid,
            root: Some(CommentItem {
                rpid: root,
                parent: 0,
                root: 0,
                member_mid: "10001".into(),
                member_name: "层主".into(),
                member_avatar: "https://i0.hdslb.com/a.jpg".into(),
                member_level: 6,
                message: "定位根评论".into(),
                ctime: 1_730_000_000,
                like_count: 10,
                liked: false,
                reply_count: 1,
                location: None,
                is_up: false,
                up_liked: false,
                is_pinned: false,
                emotes: Vec::new(),
                pictures: Vec::new(),
                mentions: Default::default(),
                replies_preview: Vec::new(),
            }),
            items: Vec::new(),
            page,
            page_size,
            total: 1,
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
        let is_subscribed = self.subscribed.lock().unwrap().contains(&folder_id);
        Ok(CloudFavoriteResourcesPage {
            folder_id,
            title: "公开精选夹".into(),
            intro: Some("精选现场演出".into()),
            cover_url: Some("https://i0.hdslb.com/bfs/archive/fav.jpg".into()),
            media_count: 10,
            is_subscribed,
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

    async fn cloud_favorite_subscribe(&self, folder_id: u64) -> Result<(), SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        self.subscribed.lock().unwrap().insert(folder_id);
        Ok(())
    }

    async fn cloud_favorite_unsubscribe(&self, folder_id: u64) -> Result<(), SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        self.subscribed.lock().unwrap().remove(&folder_id);
        Ok(())
    }

    async fn space_favorite_folders(
        &self,
        mid: &str,
        page: u32,
        _page_size: u32,
    ) -> Result<SpaceFavoriteFoldersPage, SourceError> {
        if mid == "999999" {
            return Ok(SpaceFavoriteFoldersPage {
                items: Vec::new(),
                page,
                total: 0,
                has_more: false,
                privacy_hidden: true,
            });
        }
        let is_sub = self.subscribed.lock().unwrap().contains(&4_078_704_583);
        Ok(SpaceFavoriteFoldersPage {
            items: vec![CloudFavoriteFolder {
                id: 4_078_704_583,
                fid: 40_787_045,
                mid: mid.into(),
                title: "公开精选夹".into(),
                intro: Some("精选现场演出".into()),
                cover_url: Some("https://i2.hdslb.com/bfs/archive/pub.jpg".into()),
                media_count: 28,
                attr: 22,
                is_private: false,
                is_default: false,
                fav_state: is_sub,
                ownership: "created".into(),
                owner_name: Some("公开UP".into()),
            }],
            page,
            total: 1,
            has_more: false,
            privacy_hidden: false,
        })
    }

    async fn messages_reply(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 1,
                kind: "reply".into(),
                actor_mid: Some("2001".into()),
                actor_name: "动态好友".into(),
                actor_avatar_url: None,
                extra_actors_count: 0,
                title: None,
                content: "动态楼中楼".into(),
                source_excerpt: None,
                time: 1_730_000_000,
                target: Some(MessageTarget {
                    kind: "dynamic".into(),
                    bvid: None,
                    aid: None,
                    oid_str: Some("9876543210123456789".into()),
                    dynamic_id: Some("9876543210123456789".into()),
                    reply_type: Some(17),
                    rpid: Some(88002),
                    root_rpid: Some(88001),
                    title: "动态标题".into(),
                    cover_url: None,
                    uri: Some("https://t.bilibili.com/9876543210123456789".into()),
                    liked: false,
                }),
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }

    async fn weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, SourceError> {
        Ok(vec![
            WeeklySeriesIssue {
                number: 371,
                subject: "春季现场".into(),
                name: "2026第371期".into(),
                label: "2026第371期".into(),
            },
            WeeklySeriesIssue {
                number: 370,
                subject: "不插电".into(),
                name: "2026第370期".into(),
                label: "2026第370期".into(),
            },
        ])
    }

    async fn ranking_board_with_issue(
        &self,
        board: &str,
        page: u32,
        weekly_number: Option<u32>,
    ) -> Result<FeedPage, SourceError> {
        *self.last_weekly_number.lock().unwrap() = weekly_number;
        Ok(FeedPage {
            category: board.into(),
            items: Vec::new(),
            page,
            fresh_idx: page,
            has_more: false,
            chart_label: weekly_number.map(|n| format!("第 {n} 期")),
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
        "requestId": "req-18",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint18_rpc_message_focus_comment_not_found_space_favs_subscribe_tids_and_weekly() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Sprint18MockSource::new(true));
    let host = make_host(dir.path(), source.clone()).await;

    // 1. Capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for cap in [
        "message-focus",
        "space-favorites",
        "cloud-favorites-subscribe",
        "search-tids",
        "weekly-issues",
    ] {
        assert!(caps.contains(&cap), "missing capability {cap}");
    }

    // 2. Message target emits 19-digit oidStr + replyType
    let msg_res = host.dispatch("messages.reply", json!({})).await.unwrap();
    let target = &msg_res["items"][0]["target"];
    assert_eq!(target["kind"], "dynamic");
    assert_eq!(target["oidStr"], "9876543210123456789");
    assert_eq!(target["replyType"], 17);
    assert_eq!(target["rpid"], 88002);
    assert_eq!(target["rootRpid"], 88001);

    // 3. Deleted/missing comment maps 12006 & -404 -> COMMENT_NOT_FOUND
    let err_12006 = call_envelope(
        &host,
        "comments.replies",
        json!({ "oidStr": "100001", "replyType": 1, "root": 12006 }),
    )
    .await;
    assert_eq!(err_12006["error"]["code"], "COMMENT_NOT_FOUND");
    assert_eq!(err_12006["error"]["category"], "not_found");

    let err_404 = call_envelope(
        &host,
        "comments.replies",
        json!({ "oidStr": "100001", "replyType": 1, "root": 404 }),
    )
    .await;
    assert_eq!(err_404["error"]["code"], "COMMENT_NOT_FOUND");

    let ok_reply = host
        .dispatch(
            "comments.replies",
            json!({ "oidStr": "100001", "replyType": 1, "root": 88001 }),
        )
        .await
        .unwrap();
    assert_eq!(ok_reply["root"]["rpid"], 88001);

    // 4. Space public favorites + privacy + subscribe/unsubscribe round-trip
    let pub_favs = host
        .dispatch("space.favorites", json!({ "mid": "12515683" }))
        .await
        .unwrap();
    assert_eq!(pub_favs["privacyHidden"], false);
    assert_eq!(pub_favs["items"].as_array().unwrap().len(), 1);
    assert!(
        pub_favs["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .contains("/media/")
    );

    let priv_favs = host
        .dispatch("space.favorites", json!({ "mid": "999999" }))
        .await
        .unwrap();
    assert_eq!(priv_favs["privacyHidden"], true);
    assert!(priv_favs["items"].as_array().unwrap().is_empty());

    let before_res = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(before_res["isSubscribed"], false);
    assert_eq!(before_res["intro"], "精选现场演出");

    let sub = host
        .dispatch(
            "fav.cloud.subscribe",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(sub["subscribed"], true);

    let after_sub = host
        .dispatch(
            "cloudFavorites.resources",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(after_sub["isSubscribed"], true);

    let unsub = host
        .dispatch(
            "cloudFavorites.unsubscribe",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(unsub["unsubscribed"], true);

    let after_unsub = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(after_unsub["isSubscribed"], false);

    // 5. Search videos tid + weekly issues + historical issue ranking
    let searched = host
        .dispatch("search.videos", json!({ "query": "教程", "tid": 36 }))
        .await
        .unwrap();
    assert_eq!(*source.last_tid.lock().unwrap(), Some(36));
    assert_eq!(searched["items"][0]["bvid"], "BV1TID000036");

    let issues = host.dispatch("feed.weeklyIssues", json!({})).await.unwrap();
    assert_eq!(issues["items"].as_array().unwrap().len(), 2);
    assert_eq!(issues["items"][0]["number"], 371);

    let weekly = host
        .dispatch(
            "feed.ranking",
            json!({ "board": "weekly", "page": 1, "weeklyNumber": 370 }),
        )
        .await
        .unwrap();
    assert_eq!(*source.last_weekly_number.lock().unwrap(), Some(370));
    assert_eq!(weekly["chartLabel"], "第 370 期");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint18_fixture_source_parity_for_focus_space_favs_tids_and_weekly_issues() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let likes = host.dispatch("messages.like", json!({})).await.unwrap();
    assert!(
        likes["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["target"]["oidStr"] == "9876543210123456789"
                && item["target"]["replyType"] == 17)
    );

    let not_found = call_envelope(
        &host,
        "comments.replies",
        json!({ "videoId": "BV1FIXTURE001", "root": 999_999_999 }),
    )
    .await;
    assert_eq!(not_found["error"]["code"], "COMMENT_NOT_FOUND");

    let favs = host
        .dispatch("space.favorites", json!({ "mid": "10001" }))
        .await
        .unwrap();
    assert_eq!(favs["privacyHidden"], false);
    assert_eq!(favs["items"].as_array().unwrap().len(), 2);

    let priv_favs = host
        .dispatch("space.favorites", json!({ "mid": "999999" }))
        .await
        .unwrap();
    assert_eq!(priv_favs["privacyHidden"], true);

    host.dispatch(
        "fav.cloud.subscribe",
        json!({ "folderId": 4_078_704_583u64 }),
    )
    .await
    .unwrap();
    let res = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(res["isSubscribed"], true);
    assert!(res["intro"].as_str().is_some());

    host.dispatch(
        "fav.cloud.unsubscribe",
        json!({ "folderId": 4_078_704_583u64 }),
    )
    .await
    .unwrap();
    let res2 = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 4_078_704_583u64 }),
        )
        .await
        .unwrap();
    assert_eq!(res2["isSubscribed"], false);

    let issues = host.dispatch("feed.weeklyIssues", json!({})).await.unwrap();
    assert_eq!(issues["items"].as_array().unwrap().len(), 3);

    let weekly370 = host
        .dispatch(
            "feed.ranking",
            json!({ "board": "weekly", "weeklyNumber": 370 }),
        )
        .await
        .unwrap();
    assert_eq!(weekly370["chartLabel"], "第 370 期 往期精选");
}
