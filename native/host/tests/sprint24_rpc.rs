use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudFavoriteVideo,
    CloudHistoryPage, CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem,
    DanmakuSendRequest, DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingLiveUser,
    FollowingPortalResult, FollowingUp, HotSearchItem, InteractResult, SearchPage, SearchUsersPage,
    SpaceProfile, SpaceVideoCollectionPage, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoDetail, VideoPart, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Sprint24MockSource {
    fav_orders: Mutex<Vec<Option<String>>>,
    pubtime_ranges: Mutex<Vec<Option<String>>>,
    inject_privacy_err: Mutex<bool>,
}

fn mock_summary(bvid: &str, title: &str, plays: u64, pubdate: u64) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: title.into(),
        creator: "音乐现场".into(),
        duration_ms: 210_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/s24.jpg".into(),
        play_count: plays,
        aid: Some(24_001),
        author_id: Some("10001".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/s24.jpg".into()),
        danmaku_count: Some(88),
        pubdate: Some(pubdate),
        rcmd_reason: None,
        editorial_note: None,
    }
}

#[async_trait]
impl SourceAdapter for Sprint24MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k24".into(),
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
            items: vec![mock_summary("BV1S24SRCH1", "搜索命中", 5000, 1_750_000_000)],
            page,
            total: 1,
            has_more: false,
        })
    }
    async fn search_filtered_with_pubtime(
        &self,
        query: &str,
        page: u32,
        _order: Option<&str>,
        _duration: Option<u8>,
        _tid: Option<u32>,
        pubtime_range: Option<&str>,
    ) -> Result<SearchPage, SourceError> {
        self.pubtime_ranges
            .lock()
            .unwrap()
            .push(pubtime_range.map(str::to_owned));
        self.search(query, page).await
    }
    async fn detail(&self, bvid: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: mock_summary(bvid, "Sprint24", 1000, 1_750_000_000),
            description: String::new(),
            parts: vec![VideoPart {
                cid: 24_010,
                title: "P1".into(),
                duration_ms: 210_000,
                page: 1,
            }],
            aid: Some(24_001),
            author_id: Some("10001".into()),
            author_avatar: None,
            pubdate: Some(1_750_000_000),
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
            title: "收藏夹".into(),
            intro: None,
            cover_url: None,
            media_count: 1,
            is_subscribed: false,
            items: vec![CloudFavoriteVideo {
                summary: mock_summary("BV1S24FAV01", "收藏视频", 9000, 1_750_000_000),
                invalid: false,
                fav_time: Some(1_750_000_100),
            }],
            page,
            page_size,
            has_more: false,
        })
    }
    async fn cloud_favorite_resources_with_order(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
        order: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        self.fav_orders
            .lock()
            .unwrap()
            .push(order.map(str::to_owned));
        self.cloud_favorite_resources(folder_id, page, page_size, keyword)
            .await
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
        Ok(vec![FollowingUp {
            mid: "10001".into(),
            name: "音乐现场".into(),
            avatar_url: "https://i0.hdslb.com/up.jpg".into(),
            has_update: true,
        }])
    }
    async fn following_portal_full(&self) -> Result<FollowingPortalResult, SourceError> {
        Ok(FollowingPortalResult {
            ups: self.following_portal().await?,
            live_users: vec![FollowingLiveUser {
                mid: "10001".into(),
                name: "音乐现场".into(),
                avatar_url: "https://i0.hdslb.com/live-up.jpg".into(),
                room_id: 21_452_505,
                title: "不插电直播".into(),
            }],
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
    async fn space_coined_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        if *self.inject_privacy_err.lock().unwrap() {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 53013,
                message: "用户隐私设置未公开".into(),
            }));
        }
        if mid == "946974" {
            return Ok(SpaceVideoCollectionPage {
                mid: mid.to_owned(),
                items: Vec::new(),
                privacy_hidden: true,
            });
        }
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items: vec![mock_summary("BV1S24COIN1", "投币视频", 12_000, 1_750_000_100)],
            privacy_hidden: false,
        })
    }
    async fn space_liked_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items: vec![mock_summary("BV1S24LIKE1", "点赞视频", 34_000, 1_750_000_200)],
            privacy_hidden: false,
        })
    }
    fn session(&self) -> Option<String> {
        Some("SESSDATA=s24; bili_jct=csrf24; DedeUserID=40870994".into())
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
        "requestId": "req-24",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint24_rpc_fav_order_search_pubtime_portal_live_and_space_collections() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Sprint24MockSource::default());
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
        "cloud-favorites-sort",
        "search-pubtime-range",
        "following-live-portal",
        "space-coins-likes",
    ] {
        assert!(caps.contains(&cap), "missing capability {cap}");
    }

    // 2. Pillar 1a: fav.cloud.resources forwards `order`
    let _ = host
        .dispatch(
            "fav.cloud.resources",
            json!({ "folderId": 1001, "order": "view", "keyword": "现场" }),
        )
        .await
        .unwrap();
    assert_eq!(*source.fav_orders.lock().unwrap(), vec![Some("view".to_owned())]);

    // 3. Pillar 1b: search.videos forwards `pubtimeRange`
    let _ = host
        .dispatch(
            "search.videos",
            json!({ "query": "音乐", "pubtimeRange": "7d" }),
        )
        .await
        .unwrap();
    assert_eq!(
        *source.pubtime_ranges.lock().unwrap(),
        vec![Some("7d".to_owned())]
    );

    // 4. Pillar 2: following.portal returns both `items` and `liveUsers` with proxied avatars
    let portal = host.dispatch("following.portal", json!({})).await.unwrap();
    assert_eq!(portal["items"].as_array().unwrap().len(), 1);
    let live = portal["liveUsers"].as_array().unwrap();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0]["roomId"], 21_452_505);
    assert!(
        live[0]["avatarResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    // 5. Pillar 3: space.coinedVideos & space.likedVideos with proxied covers, privacyHidden, and error_dto fallback
    let coins = host
        .dispatch("space.coinedVideos", json!({ "mid": "208259" }))
        .await
        .unwrap();
    assert_eq!(coins["privacyHidden"], false);
    assert!(
        coins["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let likes = host
        .dispatch("space.likedVideos", json!({ "mid": "208259" }))
        .await
        .unwrap();
    assert_eq!(likes["privacyHidden"], false);
    assert_eq!(likes["items"][0]["bvid"], "BV1S24LIKE1");

    let hidden = host
        .dispatch("space.coinedVideos", json!({ "mid": "946974" }))
        .await
        .unwrap();
    assert_eq!(hidden["privacyHidden"], true);
    assert!(hidden["items"].as_array().unwrap().is_empty());

    *source.inject_privacy_err.lock().unwrap() = true;
    let err_env = call_envelope(&host, "space.coinedVideos", json!({ "mid": "208259" })).await;
    assert_eq!(err_env["error"]["code"], "SPACE_PRIVACY_RESTRICTED");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint24_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let by_view = host
        .dispatch("fav.cloud.resources", json!({ "folderId": 1001, "order": "view" }))
        .await
        .unwrap();
    let plays: Vec<u64> = by_view["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["playCount"].as_u64())
        .collect();
    assert!(plays.windows(2).all(|w| w[0] >= w[1]));

    let day_search = host
        .dispatch("search.videos", json!({ "query": "live", "pubtimeRange": "1d" }))
        .await
        .unwrap();
    assert_eq!(day_search["items"].as_array().unwrap().len(), 1);

    let portal = host.dispatch("following.portal", json!({})).await.unwrap();
    assert_eq!(portal["liveUsers"].as_array().unwrap().len(), 2);

    let coins = host
        .dispatch("space.coinedVideos", json!({ "mid": "10001" }))
        .await
        .unwrap();
    assert_eq!(coins["privacyHidden"], false);
    assert_eq!(coins["items"].as_array().unwrap().len(), 2);

    let likes = host
        .dispatch("space.likedVideos", json!({ "mid": "10001" }))
        .await
        .unwrap();
    assert_eq!(likes["items"].as_array().unwrap().len(), 3);

    let hidden = host
        .dispatch("space.coinedVideos", json!({ "mid": "999999" }))
        .await
        .unwrap();
    assert_eq!(hidden["privacyHidden"], true);
}
