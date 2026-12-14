use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryItem,
    CloudHistoryPage, CloudHistorySearchPage, CommentItem, CommentRepliesPage, CommentsPage,
    DanmakuItem, DanmakuSendRequest, DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp,
    HotSearchItem, InteractResult, LiveParentArea, LiveRoomSummary, LiveRoomsPage, SearchLiveRoomItem,
    SearchLiveRoomsPage, SearchPage, SearchUsersPage, SpaceProfile, SpaceRelationUser,
    SpaceRelationsPage, SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart,
    VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin, normalize_history_kid};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint17MockSource {
    authenticated: bool,
    shadow_paused: Mutex<bool>,
    removed_kids: Mutex<Vec<String>>,
    cleared: Mutex<bool>,
    last_area_id: Mutex<Option<u32>>,
    last_search_name: Mutex<Option<String>>,
}

impl Sprint17MockSource {
    fn new(authenticated: bool) -> Self {
        Self {
            authenticated,
            shadow_paused: Mutex::new(false),
            removed_kids: Mutex::new(Vec::new()),
            cleared: Mutex::new(false),
            last_area_id: Mutex::new(None),
            last_search_name: Mutex::new(None),
        }
    }
}

fn sample_cloud_items() -> Vec<CloudHistoryItem> {
    vec![
        CloudHistoryItem {
            video_id: "BV1S170001".into(),
            aid: 55_001,
            business: "archive".into(),
            kid: "archive_55001".into(),
            part_id: Some("1000".into()),
            title: "测试视频".into(),
            author_name: "UP主".into(),
            author_id: Some("10001".into()),
            cover_url: "https://i0.hdslb.com/bfs/archive/s17.jpg".into(),
            duration_ms: 120_000,
            position_ms: 60_000,
            progress_percent: 50,
            finished: false,
            watched_at: 1_700_000_300,
            ep_id: None,
            season_id: None,
            room_id: None,
            live_status: None,
            badge: None,
            show_title: None,
        },
        CloudHistoryItem {
            video_id: "ep216794".into(),
            aid: 24_439,
            business: "pgc".into(),
            kid: "pgc_24439".into(),
            part_id: Some("44308001".into()),
            title: "人生一串".into(),
            author_name: "哔哩哔哩纪录片".into(),
            author_id: Some("7584632".into()),
            cover_url: "https://i0.hdslb.com/bfs/bangumi/s17.jpg".into(),
            duration_ms: 1_869_000,
            position_ms: 420_000,
            progress_percent: 22,
            finished: false,
            watched_at: 1_700_000_200,
            ep_id: Some(216_794),
            season_id: Some(24_439),
            room_id: None,
            live_status: None,
            badge: Some("纪录片".into()),
            show_title: Some("第1集 无肉不欢".into()),
        },
        CloudHistoryItem {
            video_id: "live_22637261".into(),
            aid: 0,
            business: "live".into(),
            kid: "live_22637261".into(),
            part_id: None,
            title: "深夜钢琴直播".into(),
            author_name: "星夜乐坊".into(),
            author_id: Some("20088".into()),
            cover_url: "https://i0.hdslb.com/bfs/live/s17.jpg".into(),
            duration_ms: 0,
            position_ms: 0,
            progress_percent: 0,
            finished: false,
            watched_at: 1_700_000_100,
            ep_id: None,
            season_id: None,
            room_id: Some(22_637_261),
            live_status: Some(1),
            badge: Some("直播中".into()),
            show_title: None,
        },
    ]
}

#[async_trait]
impl SourceAdapter for Sprint17MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k17".into(),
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
                avatar_url: "https://i0.hdslb.com/bfs/face/s17.jpg".into(),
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

    async fn search_live_rooms(
        &self,
        keyword: &str,
        page: u32,
    ) -> Result<SearchLiveRoomsPage, SourceError> {
        Ok(SearchLiveRoomsPage {
            items: vec![SearchLiveRoomItem {
                room_id: 22_637_261,
                uid: "20088".into(),
                title: format!("{keyword} 直播间"),
                uname: "星夜乐坊".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/live-s17.jpg".into(),
                cover_url: "https://i0.hdslb.com/bfs/live/cover-s17.jpg".into(),
                online: 48_200,
                cate_name: "虚拟日常".into(),
                live_status: 1,
            }],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn live_areas(&self) -> Result<Vec<LiveParentArea>, SourceError> {
        Ok(vec![
            LiveParentArea { id: 1, name: "娱乐".into(), sub_areas: Vec::new() },
            LiveParentArea { id: 2, name: "网游".into(), sub_areas: Vec::new() },
            LiveParentArea { id: 9, name: "虚拟主播".into(), sub_areas: Vec::new() },
        ])
    }

    async fn live_popular_by_area(
        &self,
        page: u32,
        parent_area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        *self.last_area_id.lock().unwrap() = Some(parent_area_id);
        Ok(LiveRoomsPage {
            items: vec![LiveRoomSummary {
                room_id: 900_000 + u64::from(parent_area_id),
                uid: "30001".into(),
                title: format!("分区 {parent_area_id} 热门直播"),
                uname: "主播A".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/a.jpg".into(),
                cover_url: "https://i0.hdslb.com/bfs/live/a.jpg".into(),
                online: 12_000,
                area_name: "虚拟日常".into(),
                parent_area_name: "虚拟主播".into(),
                live_status: 1,
            }],
            page,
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
                cover_url: "https://i0.hdslb.com/bfs/archive/s17.jpg".into(),
                aid: Some(55_001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(10),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 1000,
                page: 1,
                title: "P1".into(),
                duration_ms: 120_000,
            }],
            aid: Some(55_001),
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
            url: "https://upos-sz-mirrorcos.bilivideo.com/s17.m4s".into(),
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
        _next: u64,
        _offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(CommentsPage {
            aid,
            oid_str: aid.to_string(),
            reply_type: 1,
            total: 0,
            next: 0,
            next_offset: None,
            is_end: true,
            pinned: None,
            items: Vec::new(),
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

    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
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

    async fn space_followings(
        &self,
        mid: &str,
        page: u32,
        _page_size: u32,
        keyword: Option<&str>,
    ) -> Result<SpaceRelationsPage, SourceError> {
        *self.last_search_name.lock().unwrap() = keyword.map(str::to_owned);
        if mid == "999999" {
            return Ok(SpaceRelationsPage {
                items: Vec::new(),
                page,
                total: 0,
                has_more: false,
                privacy_hidden: true,
                limited_by_privacy: false,
            });
        }
        if mid == "888888" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 22115,
                message: "用户已设置隐私".into(),
            }));
        }
        Ok(SpaceRelationsPage {
            items: vec![SpaceRelationUser {
                mid: "2001".into(),
                name: "互关好友".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/rel1.jpg".into(),
                sign: "签名".into(),
                following: true,
                mutual: true,
                mtime: 1_700_000_000,
            }],
            page,
            total: 1,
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
            items: vec![SpaceRelationUser {
                mid: "3001".into(),
                name: "粉丝A".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/fan1.jpg".into(),
                sign: "你好".into(),
                following: false,
                mutual: false,
                mtime: 1_700_000_010,
            }],
            page,
            total: 1,
            has_more: false,
            privacy_hidden: false,
            limited_by_privacy: page > 5,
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
        max: Option<u64>,
        view_at: Option<u64>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        self.cloud_history_list_filtered("archive", max, view_at, None, page_size)
            .await
    }

    async fn cloud_history_list_filtered(
        &self,
        history_type: &str,
        _max: Option<u64>,
        _view_at: Option<u64>,
        _cursor_business: Option<&str>,
        _page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        let items: Vec<_> = sample_cloud_items()
            .into_iter()
            .filter(|i| history_type == "all" || i.business == history_type)
            .collect();
        Ok(CloudHistoryPage {
            items,
            max: 22_637_261,
            view_at: 1_700_000_100,
            cursor_business: "live".into(),
            has_more: false,
        })
    }

    async fn cloud_history_search(
        &self,
        keyword: &str,
        business: &str,
        page: u32,
        _page_size: u32,
    ) -> Result<CloudHistorySearchPage, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        let items: Vec<_> = sample_cloud_items()
            .into_iter()
            .filter(|i| business == "all" || i.business == business)
            .filter(|i| i.title.contains(keyword))
            .collect();
        Ok(CloudHistorySearchPage {
            keyword: keyword.to_owned(),
            business: business.to_owned(),
            items,
            page,
            has_more: false,
        })
    }

    async fn cloud_history_remove(&self, aid: u64) -> Result<(), SourceError> {
        self.cloud_history_remove_kid(&format!("archive_{aid}")).await
    }

    async fn cloud_history_remove_kid(&self, kid: &str) -> Result<(), SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        let normalized = normalize_history_kid(kid)?;
        self.removed_kids.lock().unwrap().push(normalized);
        Ok(())
    }

    async fn cloud_history_clear(&self) -> Result<(), SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        *self.cleared.lock().unwrap() = true;
        Ok(())
    }

    async fn cloud_history_shadow_get(&self) -> Result<bool, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        Ok(*self.shadow_paused.lock().unwrap())
    }

    async fn cloud_history_shadow_set(&self, paused: bool) -> Result<bool, SourceError> {
        if !self.authenticated {
            return Err(SourceError::NotAuthenticated);
        }
        *self.shadow_paused.lock().unwrap() = paused;
        Ok(paused)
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
        "requestId": "req-17",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint17_cloud_history_full_types_search_kid_clear_and_shadow_rpcs() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint17MockSource::new(true));
    let host = make_host(dir.path(), mock.clone()).await;

    // Handshake advertises all 4 Sprint 17 capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps = hs["capabilities"].as_array().unwrap();
    for cap in ["cloud-history-full", "live-search", "live-areas", "space-relations"] {
        assert!(caps.iter().any(|c| c.as_str() == Some(cap)), "missing cap {cap}");
    }

    // 1. Full-type cloud history list (`all`) returns archive + pgc + live + cursorBusiness + proxied covers
    let all = host
        .dispatch("history.cloudList", json!({ "type": "all" }))
        .await
        .unwrap();
    assert_eq!(all["cursorBusiness"], "live");
    let items = all["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["business"], "archive");
    assert_eq!(items[0]["kid"], "archive_55001");
    assert_eq!(items[1]["business"], "pgc");
    assert_eq!(items[1]["epId"], 216_794);
    assert_eq!(items[1]["seasonId"], 24_439);
    assert_eq!(items[1]["showTitle"], "第1集 无肉不欢");
    assert_eq!(items[2]["business"], "live");
    assert_eq!(items[2]["roomId"], 22_637_261);
    assert_eq!(items[2]["liveStatus"], 1);
    assert!(items[2]["coverResourceId"].as_str().unwrap().contains("/media/"));

    // 2. Server-side search (both camelCase and dot alias)
    let searched = host
        .dispatch(
            "history.cloud.search",
            json!({ "keyword": "人生", "business": "pgc", "page": 1 }),
        )
        .await
        .unwrap();
    assert_eq!(searched["items"].as_array().unwrap().len(), 1);
    assert_eq!(searched["items"][0]["kid"], "pgc_24439");

    // 3. Remove by kid + reject invalid kid
    let bad_kid = call_envelope(
        &host,
        "history.cloudRemove",
        json!({ "kid": "article_999" }),
    )
    .await;
    assert_eq!(bad_kid["error"]["code"], "INVALID_REQUEST");

    host.dispatch("history.cloudRemove", json!({ "kid": "live_22637261" }))
        .await
        .unwrap();
    assert_eq!(mock.removed_kids.lock().unwrap().as_slice(), ["live_22637261"]);

    // 4. Shadow get/set + clear
    let sh0 = host.dispatch("history.cloud.shadowGet", json!({})).await.unwrap();
    assert_eq!(sh0["paused"], false);
    let sh1 = host
        .dispatch("history.cloudShadowSet", json!({ "paused": true }))
        .await
        .unwrap();
    assert_eq!(sh1["paused"], true);
    let cleared = host.dispatch("history.cloud.clear", json!({})).await.unwrap();
    assert_eq!(cleared["cleared"], true);
    assert!(*mock.cleared.lock().unwrap());

    // 5. Unauthenticated cloud history -> AUTH_REQUIRED
    let gdir = tempfile::tempdir().unwrap();
    let ghost = make_host(gdir.path(), Arc::new(Sprint17MockSource::new(false))).await;
    let unauth = call_envelope(&ghost, "history.cloudSearch", json!({ "keyword": "test" })).await;
    assert_eq!(unauth["error"]["code"], "AUTH_REQUIRED");
}

#[tokio::test]
async fn sprint17_live_search_areas_popular_and_space_relations_rpcs() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint17MockSource::new(true));
    let host = make_host(dir.path(), mock.clone()).await;

    // 1. search.live proxies both avatar & cover
    let live_s = host
        .dispatch("search.live", json!({ "keyword": "钢琴", "page": 1 }))
        .await
        .unwrap();
    assert_eq!(live_s["items"][0]["roomId"], 22_637_261);
    assert!(live_s["items"][0]["coverResourceId"].as_str().unwrap().contains("/media/"));
    assert!(live_s["items"][0]["avatarResourceId"].as_str().unwrap().contains("/media/"));

    // 2. live.areas & live.popular(parentAreaId: 9)
    let areas = host.dispatch("live.areas", json!({})).await.unwrap();
    assert_eq!(areas["items"].as_array().unwrap().len(), 3);
    let pop9 = host
        .dispatch("live.popular", json!({ "page": 1, "parentAreaId": 9 }))
        .await
        .unwrap();
    assert_eq!(*mock.last_area_id.lock().unwrap(), Some(9));
    assert_eq!(pop9["items"][0]["roomId"], 900_009);

    // 3. space.followings / space.searchFollowings / space.followers / space.relations + 22115 privacy mapping
    let followings = host
        .dispatch(
            "space.followings",
            json!({ "mid": "10001", "page": 1, "keyword": "好友" }),
        )
        .await
        .unwrap();
    assert_eq!(mock.last_search_name.lock().unwrap().as_deref(), Some("好友"));
    assert_eq!(followings["items"][0]["mutual"], true);
    assert!(followings["items"][0]["avatarResourceId"].as_str().unwrap().contains("/media/"));

    let hidden = host
        .dispatch("space.followings", json!({ "mid": "999999" }))
        .await
        .unwrap();
    assert_eq!(hidden["privacyHidden"], true);

    let err_22115 = call_envelope(&host, "space.followings", json!({ "mid": "888888" })).await;
    assert_eq!(err_22115["error"]["code"], "RELATION_PRIVACY_RESTRICTED");

    let followers = host
        .dispatch("space.relations", json!({ "mid": "10001", "kind": "followers", "page": 6 }))
        .await
        .unwrap();
    assert_eq!(followers["limitedByPrivacy"], true);
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint17_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let all = host
        .dispatch("history.cloudList", json!({ "type": "all" }))
        .await
        .unwrap();
    let businesses: Vec<&str> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["business"].as_str().unwrap())
        .collect();
    assert!(businesses.contains(&"archive"));
    assert!(businesses.contains(&"pgc"));
    assert!(businesses.contains(&"live"));

    let areas = host.dispatch("live.areas", json!({})).await.unwrap();
    assert!(areas["items"].as_array().unwrap().len() >= 8);

    let pop9 = host
        .dispatch("live.popular", json!({ "page": 1, "parentAreaId": 9 }))
        .await
        .unwrap();
    assert_eq!(pop9["items"][0]["parentAreaName"], "虚拟主播");

    let live_s = host
        .dispatch("search.live", json!({ "keyword": "钢琴" }))
        .await
        .unwrap();
    assert!(!live_s["items"].as_array().unwrap().is_empty());

    let hidden = host
        .dispatch("space.followings", json!({ "mid": "999999" }))
        .await
        .unwrap();
    assert_eq!(hidden["privacyHidden"], true);
}
