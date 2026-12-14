use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    LiveParentArea, LiveRoomSummary, LiveRoomsPage, LiveSubArea, PgcMeta, PgcSeasonRef,
    SearchPage, SearchUserItem, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue,
    SubtitleTracksPage, VideoDetail, VideoPart, VideoStaffMember, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Sprint25MockSource {
    live_calls: Mutex<Vec<(u32, u32, u32)>>,
    user_search_calls: Mutex<Vec<(String, u32, Option<String>, Option<u8>)>>,
}

#[async_trait]
impl SourceAdapter for Sprint25MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k25".into(),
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
        let is_pgc_multi = bvid == "ss34430";
        let is_pgc_single = bvid == "ss23850";
        let is_collab = bvid == "BV1STAFF2501";
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: "Sprint25 Detail".into(),
                creator: "UP".into(),
                duration_ms: 200_000,
                cover_url: "https://i0.hdslb.com/c.jpg".into(),
                play_count: 1000,
                aid: Some(25_001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(10),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 25_010,
                title: "P1".into(),
                duration_ms: 200_000,
                page: 1,
            }],
            aid: Some(25_001),
            author_id: Some("10001".into()),
            author_avatar: None,
            pubdate: Some(1_700_000_000),
            stats: None,
            relation: None,
            season: None,
            pgc: if is_pgc_multi || is_pgc_single {
                Some(PgcMeta {
                    season_id: if is_pgc_multi { 34_430 } else { 23_850 },
                    ep_id: 374_625,
                    media_id: 100,
                    season_type: 1,
                    season_title: "测试番剧".into(),
                    ep_title: "第1话".into(),
                    badge: None,
                    publish_status: "已完结".into(),
                    rating_score: None,
                    following: false,
                    is_preview: false,
                    can_interact: true,
                    last_ep_id: None,
                    last_time_ms: None,
                    last_finished: false,
                    follow_status: None,
                    seasons: if is_pgc_multi {
                        vec![
                            PgcSeasonRef {
                                season_id: 34_430,
                                season_title: "第一季".into(),
                                badge: String::new(),
                                cover_url: "https://i0.hdslb.com/s1.jpg".into(),
                            },
                            PgcSeasonRef {
                                season_id: 45_574,
                                season_title: "第二季".into(),
                                badge: "会员".into(),
                                cover_url: "https://i0.hdslb.com/s2.jpg".into(),
                            },
                        ]
                    } else {
                        vec![PgcSeasonRef {
                            season_id: 23_850,
                            season_title: "单季应归空".into(),
                            badge: String::new(),
                            cover_url: "https://i0.hdslb.com/single.jpg".into(),
                        }]
                    },
                })
            } else {
                None
            },
            staff: if is_collab {
                vec![
                    VideoStaffMember {
                        mid: "10001".into(),
                        title: "UP主".into(),
                        name: "主创A".into(),
                        avatar_url: "https://i0.hdslb.com/a.jpg".into(),
                        follower: 50_000,
                    },
                    VideoStaffMember {
                        mid: "10002".into(),
                        title: "剪辑".into(),
                        name: "剪辑B".into(),
                        avatar_url: "https://i0.hdslb.com/b.jpg".into(),
                        follower: 12_000,
                    },
                ]
            } else {
                Vec::new()
            },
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
    async fn search_users_filtered(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        user_type: Option<u8>,
    ) -> Result<SearchUsersPage, SourceError> {
        self.user_search_calls.lock().unwrap().push((
            query.to_owned(),
            page,
            order.map(str::to_owned),
            user_type,
        ));
        Ok(SearchUsersPage {
            items: vec![SearchUserItem {
                mid: "946974".into(),
                name: "认证大V".into(),
                avatar_url: "https://i0.hdslb.com/v.jpg".into(),
                sign: "官方".into(),
                fans: 5_000_000,
                videos: 200,
                level: 6,
                official_desc: Some("官方认证".into()),
                is_live: false,
                is_following: false,
            }],
            page,
            total: 1,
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
    async fn live_areas(&self) -> Result<Vec<LiveParentArea>, SourceError> {
        Ok(vec![LiveParentArea {
            id: 2,
            name: "网游".into(),
            sub_areas: vec![LiveSubArea {
                id: 86,
                parent_id: 2,
                name: "英雄联盟".into(),
                hot: true,
            }],
        }])
    }
    async fn live_popular_by_area_and_sub(
        &self,
        page: u32,
        parent_area_id: u32,
        area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        self.live_calls
            .lock()
            .unwrap()
            .push((page, parent_area_id, area_id));
        Ok(LiveRoomsPage {
            items: vec![LiveRoomSummary {
                room_id: 7734200,
                uid: "1001".into(),
                title: "英雄联盟专场".into(),
                uname: "召唤师".into(),
                avatar_url: "https://i0.hdslb.com/a.jpg".into(),
                cover_url: "https://i0.hdslb.com/c.jpg".into(),
                online: 10_000,
                area_name: "英雄联盟".into(),
                parent_area_name: "网游".into(),
                live_status: 1,
            }],
            page,
            has_more: false,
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

#[tokio::test]
async fn sprint25_rpc_staff_pgc_seasons_live_sub_areas_and_search_users_filter() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Sprint25MockSource::default());
    let host = make_host(dir.path(), source.clone()).await;

    // 1. Handshake capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for cap in [
        "video-staff",
        "pgc-multi-seasons",
        "live-sub-areas",
        "search-users-filter",
    ] {
        assert!(caps.contains(&cap), "missing capability {cap}");
    }

    // 2. Pillar 1A: video.getDetail emits proxied staff when len > 1, [] for single UP
    let collab = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1STAFF2501" }))
        .await
        .unwrap();
    let staff = collab["staff"].as_array().unwrap();
    assert_eq!(staff.len(), 2);
    assert!(
        staff[0]["avatarUrl"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let solo = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1SOLO" }))
        .await
        .unwrap();
    assert!(solo["staff"].as_array().unwrap().is_empty());

    // 3. Pillar 1B: pgc.seasons proxied when len > 1, [] when len <= 1
    let multi_pgc = host
        .dispatch("video.getDetail", json!({ "videoId": "ss34430" }))
        .await
        .unwrap();
    let seasons = multi_pgc["pgc"]["seasons"].as_array().unwrap();
    assert_eq!(seasons.len(), 2);
    assert!(
        seasons[0]["coverUrl"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let single_pgc = host
        .dispatch("video.getDetail", json!({ "videoId": "ss23850" }))
        .await
        .unwrap();
    assert!(single_pgc["pgc"]["seasons"].as_array().unwrap().is_empty());

    // 4. Pillar 2: live.areas exposes subAreas & live.popular forwards areaId
    let areas = host.dispatch("live.areas", json!({})).await.unwrap();
    let sub = &areas["items"][0]["subAreas"][0];
    assert_eq!(sub["id"], 86);
    assert_eq!(sub["parentId"], 2);
    assert_eq!(sub["name"], "英雄联盟");
    assert_eq!(sub["hot"], true);

    let rooms = host
        .dispatch(
            "live.popular",
            json!({ "page": 1, "parentAreaId": 2, "areaId": 86 }),
        )
        .await
        .unwrap();
    assert_eq!(rooms["items"][0]["areaName"], "英雄联盟");
    assert_eq!(*source.live_calls.lock().unwrap(), vec![(1, 2, 86)]);

    // 5. Pillar 3: search.users forwards order & userType
    let users = host
        .dispatch(
            "search.users",
            json!({ "query": "音乐", "page": 1, "order": "fans", "userType": 3 }),
        )
        .await
        .unwrap();
    assert_eq!(users["items"][0]["mid"], "946974");
    assert_eq!(
        *source.user_search_calls.lock().unwrap(),
        vec![("音乐".into(), 1, Some("fans".into()), Some(3))]
    );
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint25_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // Staff & single UP
    let collab = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1FIXTURE002" }))
        .await
        .unwrap();
    assert_eq!(collab["staff"].as_array().unwrap().len(), 3);
    let solo = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1FIXTURE001" }))
        .await
        .unwrap();
    assert!(solo["staff"].as_array().unwrap().is_empty());

    // Multi-season & single-season PGC
    let multi = host
        .dispatch("video.getDetail", json!({ "videoId": "ss24439" }))
        .await
        .unwrap();
    assert_eq!(multi["pgc"]["seasons"].as_array().unwrap().len(), 3);
    let single = host
        .dispatch("video.getDetail", json!({ "videoId": "ss23850" }))
        .await
        .unwrap();
    assert!(single["pgc"]["seasons"].as_array().unwrap().is_empty());

    // Live sub-areas & areaId filtering
    let areas = host.dispatch("live.areas", json!({})).await.unwrap();
    let net_game = areas["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == 2)
        .expect("网游");
    assert_eq!(net_game["subAreas"].as_array().unwrap().len(), 3);
    let lol = host
        .dispatch("live.popular", json!({ "parentAreaId": 2, "areaId": 86 }))
        .await
        .unwrap();
    assert_eq!(lol["items"][0]["areaName"], "英雄联盟");

    // Search users sort & type
    let verified = host
        .dispatch(
            "search.users",
            json!({ "query": "音乐", "order": "fans", "userType": 3 }),
        )
        .await
        .unwrap();
    assert_eq!(verified["items"].as_array().unwrap().len(), 1);
    let normal = host
        .dispatch(
            "search.users",
            json!({ "query": "音乐", "userType": 2 }),
        )
        .await
        .unwrap();
    assert_eq!(normal["items"].as_array().unwrap().len(), 1);
    assert_eq!(normal["items"][0]["videos"], 0);
}
