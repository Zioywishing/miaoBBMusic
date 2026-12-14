use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage, FollowingFeedPage, FollowingUp, WatchLaterPage, CloudFavoriteVideo,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, HotSearchItem, InteractResult, SearchPage, SearchUserItem,
    SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation,
    VideoStats, VideoSummary,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    BilibiliSource, DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError,
    SourceUser,
};
use serde_json::{Value, json};

struct Sprint2MockSource {
    authed: bool,
    detail_calls: AtomicUsize,
    last_search_filter: Mutex<Option<(Option<String>, Option<u8>)>>,
    last_folders_rid: Mutex<Option<Option<u64>>>,
    last_danmaku_req: Mutex<Option<DanmakuSendRequest>>,
}

impl Sprint2MockSource {
    fn new(authed: bool) -> Self {
        Self {
            authed,
            detail_calls: AtomicUsize::new(0),
            last_search_filter: Mutex::new(None),
            last_folders_rid: Mutex::new(None),
            last_danmaku_req: Mutex::new(None),
        }
    }
}

fn summary(bvid: &str, aid: u64, title: &str) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: title.into(),
        creator: "音乐现场".into(),
        duration_ms: 210_000,
        play_count: 88_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/s2.jpg".into(),
        aid: Some(aid),
        author_id: Some("4200".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/up.jpg".into()),
        danmaku_count: Some(321),
        pubdate: Some(1_700_000_000),
        rcmd_reason: None,
        editorial_note: None,
    }
}

#[async_trait]
impl SourceAdapter for Sprint2MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://passport.bilibili.com/mock".into(),
            key: "k".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        if self.authed {
            Ok(Some(SourceUser {
                id: "88888".into(),
                name: "测试用户".into(),
                avatar_url: "https://i0.hdslb.com/bfs/face/me.jpg".into(),
            }))
        } else {
            Ok(None)
        }
    }

    async fn search(&self, _query: &str, page: u32) -> Result<SearchPage, SourceError> {
        Ok(SearchPage {
            items: vec![summary("BV1S2VID", 701, "晴天 Live")],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn search_filtered(
        &self,
        _query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
    ) -> Result<SearchPage, SourceError> {
        *self.last_search_filter.lock().unwrap() =
            Some((order.map(str::to_owned), duration));
        Ok(SearchPage {
            items: vec![summary("BV1S2FILT", 702, "筛选现场")],
            page,
            total: 40,
            has_more: page == 1,
        })
    }

    async fn search_users(&self, _query: &str, page: u32) -> Result<SearchUsersPage, SourceError> {
        Ok(SearchUsersPage {
            items: vec![SearchUserItem {
                mid: "99001".into(),
                name: "音乐台官号".into(),
                avatar_url: "https://i1.hdslb.com/bfs/face/u.jpg".into(),
                sign: "音乐现场搬运".into(),
                fans: 120_000,
                videos: 55,
                level: 6,
                official_desc: Some("知名音乐UP主".into()),
                is_live: true,
                is_following: false,
            }],
            page,
            total: 25,
            has_more: page == 1,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        self.detail_calls.fetch_add(1, Ordering::SeqCst);
        let s = summary(video_id, 999_001, "详情回退标题");
        Ok(VideoDetail {
            aid: s.aid,
            author_id: s.author_id.clone(),
            author_avatar: s.author_avatar.clone(),
            pubdate: s.pubdate,
            stats: Some(VideoStats::default()),
            relation: Some(VideoRelation::default()),
            season: None,
            summary: s,
            description: "desc".into(),
            parts: vec![VideoPart {
                cid: 500_001,
                page: 1,
                title: "P1".into(),
                duration_ms: 210_000,
            }],
            pgc: None,
            staff: Vec::new(),
        })
    }

    async fn playable(
        &self,
        _video_id: &str,
        _part_id: &str,
        _quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        Ok(PlayableStream {
            url: String::new(),
            backup_urls: Vec::new(),
            content_type: "audio/wav".into(),
            cookie_header: None,
            bytes: Some(vec![0; 64]),
            quality: 64,
            referer: None,
        })
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        _observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        Ok(vec![])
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
        _next: u64,
        _offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        Ok(CommentsPage {
            aid,
            total: 0,
            next: 0,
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

    async fn danmaku_list(&self, _cid: u64) -> Result<Vec<DanmakuItem>, SourceError> {
        Ok(Vec::new())
    }

    async fn search_hot(&self) -> Result<Vec<HotSearchItem>, SourceError> {
        Ok(Vec::new())
    }

    async fn search_suggest(&self, _term: &str) -> Result<Vec<String>, SourceError> {
        Ok(Vec::new())
    }

    async fn cloud_favorite_folders(
        &self,
        up_mid: &str,
        rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, SourceError> {
        *self.last_folders_rid.lock().unwrap() = Some(rid);
        Ok(vec![
            CloudFavoriteFolder {
                id: 3_709_891_227,
                fid: 37_098_912,
                mid: up_mid.to_owned(),
                title: "默认收藏夹".into(),
                intro: Some("精选现场".into()),
                cover_url: rid.is_none().then(|| "https://i0.hdslb.com/bfs/archive/f1.jpg".into()),
                media_count: 3,
                attr: 0,
                is_private: false,
                is_default: true,
                fav_state: rid.is_some(),
                ownership: "created".into(),
                owner_name: None,
            },
            CloudFavoriteFolder {
                id: 3_709_891_228,
                fid: 37_098_913,
                mid: up_mid.to_owned(),
                title: "私密歌单".into(),
                intro: None,
                cover_url: None,
                media_count: 1,
                attr: 3,
                is_private: true,
                is_default: false,
                fav_state: false,
                ownership: "created".into(),
                owner_name: None,
            },
        ])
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
            title: "默认收藏夹".into(),
            cover_url: Some("https://i0.hdslb.com/bfs/archive/f1.jpg".into()),
            media_count: 3,
            items: vec![
                CloudFavoriteVideo {
                    summary: summary("BV1CLOUD01", 8001, "云端视频1"),
                    invalid: false,
                    fav_time: Some(1_700_001_000),
                },
                CloudFavoriteVideo {
                    summary: summary("BV1CLOUD02", 8002, "云端视频2"),
                    invalid: false,
                    fav_time: Some(1_700_002_000),
                },
                CloudFavoriteVideo {
                    summary: VideoSummary {
                        bvid: "BV1INVALID".into(),
                        title: "已失效视频".into(),
                        ..Default::default()
                    },
                    invalid: true,
                    fav_time: Some(1_700_000_000),
                },
            ],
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
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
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
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        if request.text == "RATE_LIMIT" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 36703,
                message: "您的频率过快".into(),
            }));
        }
        if request.text == "CLOSED" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 36704,
                message: "禁止发送弹幕".into(),
            }));
        }
        *self.last_danmaku_req.lock().unwrap() = Some(request.clone());
        let dmid = format!("dm-{}", request.cid);
        Ok(DanmakuSendResult {
            cid: request.cid,
            dmid: dmid.clone(),
            item: DanmakuItem {
                id: dmid,
                time_ms: request.time_ms,
                mode: request.mode,
                font_size: request.font_size,
                color: format!("#{:06x}", request.color & 0x00FF_FFFF),
                timestamp: 1_700_000_500,
                text: request.text.clone(),
            },
        })
    }

    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError> {
        Ok(SubtitleTracksPage {
            bvid: bvid.unwrap_or("").to_owned(),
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
        self.authed.then(|| "SESSDATA=s; bili_jct=csrf".into())
    }

    fn logout(&self) {}
}

async fn envelope_call(host: &NativeHost, method: &str, payload: Value) -> Value {
    let req = json!({
        "requestId": format!("req-{method}"),
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

fn unwrap_result(envelope: &Value) -> Value {
    assert!(envelope["error"].is_null(), "unexpected error: {envelope}");
    serde_json::from_str(envelope["resultJson"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn sprint2_rpc_cloud_favorites_danmaku_send_search_and_zero_view_batch_import() {
    let temp = tempfile::tempdir().unwrap();
    let source = Arc::new(Sprint2MockSource::new(true));
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            source_mode: None,
        },
        SqliteUserDataStore::open_in_memory().unwrap(),
        source.clone(),
    )
    .await
    .unwrap();

    // 1. search.videos with order & duration filters
    let search = unwrap_result(
        &envelope_call(
            &host,
            "search.videos",
            json!({ "query": "晴天", "cursor": "", "order": "click", "duration": 2 }),
        )
        .await,
    );
    assert_eq!(search["items"][0]["bvid"], "BV1S2FILT");
    assert_eq!(search["nextCursor"], "page-2");
    assert_eq!(
        *source.last_search_filter.lock().unwrap(),
        Some((Some("click".into()), Some(2)))
    );

    // 2. search.users proxies avatar & returns nextCursor / hasMore
    let users = unwrap_result(
        &envelope_call(&host, "search.users", json!({ "query": "音乐", "page": 1 })).await,
    );
    assert_eq!(users["items"][0]["mid"], "99001");
    assert_eq!(users["items"][0]["name"], "音乐台官号");
    assert!(
        users["items"][0]["avatarResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(users["items"][0]["isLive"], true);
    assert_eq!(users["hasMore"], true);
    assert_eq!(users["nextCursor"], "page-2");

    // 3. cloudFavorites.folders (without rid -> list with proxied cover & intro)
    let folders = unwrap_result(&envelope_call(&host, "cloudFavorites.folders", json!({})).await);
    assert_eq!(folders["mid"], "88888");
    assert_eq!(folders["folders"].as_array().unwrap().len(), 2);
    assert!(
        folders["folders"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(folders["folders"][0]["intro"], "精选现场");
    assert_eq!(folders["folders"][0]["isDefault"], true);
    assert_eq!(folders["folders"][1]["isPrivate"], true);
    assert_eq!(*source.last_folders_rid.lock().unwrap(), Some(None));

    // 4. cloudFavorites.resources (+ PRD alias fav.cloud.resources) & batch import optimization!
    let resources = unwrap_result(
        &envelope_call(
            &host,
            "fav.cloud.resources",
            json!({ "folderId": 3_709_891_227_u64, "page": 1, "pageSize": 20 }),
        )
        .await,
    );
    assert_eq!(resources["folderId"], 3_709_891_227_u64);
    assert_eq!(resources["items"].as_array().unwrap().len(), 3);
    assert_eq!(resources["items"][0]["invalid"], false);
    assert_eq!(resources["items"][0]["favTime"], 1_700_001_000);
    assert!(
        resources["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(resources["items"][2]["invalid"], true);

    // Batch import both valid cloud videos into a local folder: MUST make 0 source.detail() calls!
    let created = unwrap_result(
        &envelope_call(
            &host,
            "favorite.createFolder",
            json!({ "parentId": "root", "name": "云端导入" }),
        )
        .await,
    );
    let local_folder = created["nodeId"].as_str().unwrap();
    for bvid in ["BV1CLOUD01", "BV1CLOUD02"] {
        unwrap_result(
            &envelope_call(
                &host,
                "favorite.addVideo",
                json!({ "folderId": local_folder, "videoId": bvid }),
            )
            .await,
        );
    }
    assert_eq!(
        source.detail_calls.load(Ordering::SeqCst),
        0,
        "batch importing cached cloud videos must not invoke /wbi/view detail()"
    );

    // 5. fav.cloud.folders alias with videoId auto-resolves aid from cache (still 0 detail() calls!)
    let folders_for_video = unwrap_result(
        &envelope_call(
            &host,
            "fav.cloud.folders",
            json!({ "videoId": "BV1CLOUD01" }),
        )
        .await,
    );
    assert_eq!(folders_for_video["folders"][0]["favState"], true);
    assert_eq!(*source.last_folders_rid.lock().unwrap(), Some(Some(8001)));
    assert_eq!(source.detail_calls.load(Ordering::SeqCst), 0);

    // 6. cloudFavorites.deal (+ alias fav.cloud.deal)
    let dealt = unwrap_result(
        &envelope_call(
            &host,
            "fav.cloud.deal",
            json!({
                "videoId": "BV1CLOUD01",
                "addFolderIds": [3_709_891_227_u64],
                "delFolderIds": [3_709_891_228_u64]
            }),
        )
        .await,
    );
    assert_eq!(dealt["aid"], 8001);
    assert_eq!(dealt["favorited"], true);
    assert_eq!(dealt["addedFolderIds"], json!([3_709_891_227_u64]));
    assert_eq!(dealt["removedFolderIds"], json!([3_709_891_228_u64]));

    // 7. danmaku.send (+ alias danmaku.post) with hex color & error mappings
    let sent = unwrap_result(
        &envelope_call(
            &host,
            "danmaku.post",
            json!({
                "partId": "500001",
                "videoId": "BV1CLOUD01",
                "text": "这首歌太神了",
                "timeMs": 12345.6,
                "color": "#66CCFF",
                "mode": 5
            }),
        )
        .await,
    );
    assert_eq!(sent["cid"], 500_001);
    assert_eq!(sent["dmid"], "dm-500001");
    assert_eq!(sent["item"]["color"], "#66ccff");
    assert_eq!(sent["item"]["mode"], 5);
    assert_eq!(sent["item"]["timeMs"], 12_346);
    assert_eq!(
        source.last_danmaku_req.lock().unwrap().as_ref().unwrap().color,
        0x66CCFF
    );

    // Empty / >100 chars rejected with INVALID_REQUEST
    let empty_err = envelope_call(
        &host,
        "danmaku.send",
        json!({ "cid": 500_001, "text": "   ", "timeMs": 100 }),
    )
    .await;
    assert_eq!(empty_err["error"]["code"], "INVALID_REQUEST");

    // Rate limit (36703) -> RATE_LIMITED, disabled (36704) -> DANMAKU_DISABLED
    let rate_err = envelope_call(
        &host,
        "danmaku.send",
        json!({ "cid": 500_001, "text": "RATE_LIMIT", "timeMs": 100 }),
    )
    .await;
    assert_eq!(rate_err["error"]["code"], "RATE_LIMITED");
    assert!(rate_err["error"]["message"].as_str().unwrap().contains("36703"));

    let closed_err = envelope_call(
        &host,
        "danmaku.send",
        json!({ "cid": 500_001, "text": "CLOSED", "timeMs": 100 }),
    )
    .await;
    assert_eq!(closed_err["error"]["code"], "DANMAKU_DISABLED");
}

#[tokio::test]
async fn sprint2_rpc_maps_unauthenticated_calls_to_auth_required() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            source_mode: None,
        },
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(Sprint2MockSource::new(false)),
    )
    .await
    .unwrap();

    let folders_err = envelope_call(&host, "cloudFavorites.folders", json!({})).await;
    assert_eq!(folders_err["error"]["code"], "AUTH_REQUIRED");
    assert_eq!(folders_err["error"]["userAction"], "login");

    let deal_err = envelope_call(
        &host,
        "cloudFavorites.deal",
        json!({ "aid": 555, "addFolderIds": [101] }),
    )
    .await;
    assert_eq!(deal_err["error"]["code"], "AUTH_REQUIRED");

    let dm_err = envelope_call(
        &host,
        "danmaku.send",
        json!({ "cid": 500_001, "text": "打卡", "timeMs": 1000 }),
    )
    .await;
    assert_eq!(dm_err["error"]["code"], "AUTH_REQUIRED");
}

/// Live smoke test for Sprint 2 public search endpoints. Run with:
/// `cargo test -p miaobb-native-host --test sprint2_rpc live_sprint2_search -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "requires live Bilibili service and network access"]
async fn live_sprint2_search_filters_and_users_deserialize_cleanly() {
    let source = BilibiliSource::new(None).expect("create anonymous Bilibili source");

    let filtered = source
        .search_filtered("周杰伦", 1, Some("click"), Some(1))
        .await
        .expect("fetch live filtered video search");
    assert!(
        !filtered.items.is_empty(),
        "filtered search (order=click, duration=1) should return results"
    );
    println!(
        "[live] search.videos(order=click,duration=1): {} items, total={}, first={} ({})",
        filtered.items.len(),
        filtered.total,
        filtered.items[0].bvid,
        filtered.items[0].title
    );

    let users = source
        .search_users("周杰伦", 1)
        .await
        .expect("fetch live user search");
    assert!(!users.items.is_empty(), "search_users should return results");
    println!(
        "[live] search.users: {} items, total={}, first={} (mid={}, fans={})",
        users.items.len(),
        users.total,
        users.items[0].name,
        users.items[0].mid,
        users.items[0].fans
    );
}
