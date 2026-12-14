use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryItem,
    CloudHistoryPage, CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem,
    DanmakuSendRequest, DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp,
    FollowingVideoItem, HotSearchItem, InteractResult, SearchPage, SearchUsersPage, SpaceProfile,
    SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation,
    VideoSeason, VideoSeasonEpisode, VideoSeasonSection, VideoStats, VideoSummary, WatchLaterItem,
    WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    BilibiliSource, DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError,
    SourceUser,
};
use serde_json::{Value, json};

struct Sprint4MockSource {
    authed: bool,
    detail_calls: AtomicUsize,
}

impl Sprint4MockSource {
    fn new(authed: bool) -> Self {
        Self {
            authed,
            detail_calls: AtomicUsize::new(0),
        }
    }
}

fn sample_summary(bvid: &str, aid: u64, title: &str) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: title.into(),
        creator: "音乐现场".into(),
        duration_ms: 200_000,
        play_count: 12_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/s4.jpg".into(),
        aid: Some(aid),
        author_id: Some("888".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/up.jpg".into()),
        danmaku_count: Some(90),
        pubdate: Some(1_700_000_000),
        rcmd_reason: None,
        editorial_note: None,
    }
}

#[async_trait]
impl SourceAdapter for Sprint4MockSource {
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

    async fn search_users(&self, _query: &str, page: u32) -> Result<SearchUsersPage, SourceError> {
        Ok(SearchUsersPage {
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        self.detail_calls.fetch_add(1, Ordering::SeqCst);
        let s = sample_summary(video_id, 90001, "合集第一集");
        Ok(VideoDetail {
            aid: s.aid,
            author_id: s.author_id.clone(),
            author_avatar: s.author_avatar.clone(),
            pubdate: s.pubdate,
            stats: Some(VideoStats::default()),
            relation: Some(VideoRelation::default()),
            season: Some(VideoSeason {
                season_id: 9_765_160,
                title: "精选现场合集".into(),
                cover_url: Some("https://archive.biliimg.com/bfs/archive/season.jpg".into()),
                ep_count: 2,
                sections: vec![VideoSeasonSection {
                    section_id: 1,
                    title: "正片".into(),
                    episodes: vec![
                        VideoSeasonEpisode {
                            ep_id: 101,
                            aid: 90001,
                            bvid: video_id.into(),
                            cid: 7001,
                            title: "合集第一集".into(),
                            duration_ms: 200_000,
                            cover_url: "https://i2.hdslb.com/ep1.jpg".into(),
                            badge: None,
                            is_pgc: false,
                        },
                        VideoSeasonEpisode {
                            ep_id: 102,
                            aid: 90002,
                            bvid: "BV1EP002".into(),
                            cid: 7002,
                            title: "合集第二集".into(),
                            duration_ms: 185_000,
                            cover_url: "https://i2.hdslb.com/ep2.jpg".into(),
                            badge: None,
                            is_pgc: false,
                        },
                    ],
                }],
            }),
            summary: s,
            description: "系列合集".into(),
            parts: vec![VideoPart {
                cid: 7001,
                page: 1,
                title: "P1".into(),
                duration_ms: 200_000,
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
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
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
                timestamp: 1_700_000_000,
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
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(())
    }

    async fn following_feed(
        &self,
        _offset: Option<&str>,
        _host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(FollowingFeedPage {
            items: vec![FollowingVideoItem {
                summary: sample_summary("BV1DYN100", 50001, "动态新歌"),
                dynamic_id: "dyn-100".into(),
                pub_ts: 1_700_000_100,
                pub_time_label: "2小时前".into(),
            }],
            offset: "next-off".into(),
            has_more: true,
        })
    }

    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(vec![FollowingUp {
            mid: "888".into(),
            name: "音乐现场".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/up.jpg".into(),
            has_update: true,
        }])
    }

    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(WatchLaterPage {
            total: 2,
            items: vec![
                WatchLaterItem {
                    summary: sample_summary("BV1WL001", 60001, "待看视频"),
                    part_id: Some("61001".into()),
                    progress_ms: 50_000,
                    progress_percent: 25,
                    watched: false,
                    add_at: 1_700_000_200,
                    invalid: false,
                },
                WatchLaterItem {
                    summary: sample_summary("BV1WL002", 60002, "已看完视频"),
                    part_id: Some("61002".into()),
                    progress_ms: 200_000,
                    progress_percent: 100,
                    watched: true,
                    add_at: 1_700_000_100,
                    invalid: false,
                },
            ],
        })
    }

    async fn watch_later_add(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<(), SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(())
    }

    async fn watch_later_remove(&self, _aid: u64) -> Result<(), SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(())
    }

    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(())
    }

    async fn cloud_history_list(
        &self,
        _max: Option<u64>,
        _view_at: Option<u64>,
        _page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
        Ok(CloudHistoryPage {
            items: vec![CloudHistoryItem {
                video_id: "BV1CH100".into(),
                aid: 70001,
                part_id: Some("71001".into()),
                title: "云端观看记录".into(),
                author_name: "音乐现场".into(),
                author_id: Some("888".into()),
                cover_url: "https://i0.hdslb.com/bfs/archive/ch.jpg".into(),
                duration_ms: 240_000,
                position_ms: 240_000,
                progress_percent: 100,
                finished: true,
                watched_at: 1_700_000_900,
                business: "archive".into(),
                kid: String::new(),
                ep_id: None,
                season_id: None,
                room_id: None,
                live_status: None,
                badge: None,
                show_title: None,
            }],
            max: 70001,
            view_at: 1_700_000_900,
            has_more: true,
            cursor_business: String::new(),
        })
    }

    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        if !self.authed {
            return Err(SourceError::Bilibili(BilibiliError::NotAuthenticated));
        }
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
async fn sprint4_rpc_following_watch_later_cloud_history_seasons_comment_delete_and_switch() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("user-data.sqlite3");
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: None,
    };
    let source = Arc::new(Sprint4MockSource::new(true));
    let host = NativeHost::with_parts(
        config.clone(),
        SqliteUserDataStore::open(&db_path).unwrap(),
        source.clone(),
    )
    .await
    .unwrap();

    // 1. Law 5 switch `showFollowingNav` defaults to false, persists true across restart, resets on null
    let snap0 = unwrap_result(&envelope_call(&host, "app.getCoreSnapshot", json!({})).await);
    assert_eq!(snap0["settings"]["showFollowingNav"], false);
    let updated_sw = unwrap_result(
        &envelope_call(&host, "settings.update", json!({ "showFollowingNav": true })).await,
    );
    assert_eq!(updated_sw["showFollowingNav"], true);

    // 2. following.feed (+ alias feed.following) & following.portal (+ alias feed.followingUps)
    let feed = unwrap_result(&envelope_call(&host, "feed.following", json!({})).await);
    assert_eq!(feed["offset"], "next-off");
    assert_eq!(feed["hasMore"], true);
    assert_eq!(feed["items"][0]["bvid"], "BV1DYN100");
    assert_eq!(feed["items"][0]["dynamicId"], "dyn-100");
    assert_eq!(feed["items"][0]["pubTimeLabel"], "2小时前");
    assert!(
        feed["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert!(
        feed["items"][0]["authorAvatar"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let portal = unwrap_result(&envelope_call(&host, "feed.followingUps", json!({})).await);
    assert_eq!(portal["items"][0]["mid"], "888");
    assert_eq!(portal["items"][0]["hasUpdate"], true);
    assert!(
        portal["items"][0]["avatarResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    // 3. watchLater.list/add/remove/clearViewed (+ PRD aliases)
    let wl = unwrap_result(&envelope_call(&host, "toview.list", json!({})).await);
    assert_eq!(wl["total"], 2);
    assert_eq!(wl["items"][0]["bvid"], "BV1WL001");
    assert_eq!(wl["items"][0]["watched"], false);
    assert_eq!(wl["items"][1]["watched"], true);
    assert_eq!(wl["items"][1]["progressPercent"], 100);

    let added = unwrap_result(
        &envelope_call(&host, "toview.add", json!({ "videoId": "BV1DYN100" })).await,
    );
    assert_eq!(added["added"], true);

    // Remove by videoId resolves cached aid without calling source.detail()
    let removed = unwrap_result(
        &envelope_call(&host, "toview.remove", json!({ "videoId": "BV1WL001" })).await,
    );
    assert_eq!(removed["removed"], true);
    assert_eq!(source.detail_calls.load(Ordering::SeqCst), 0);

    let cleared = unwrap_result(&envelope_call(&host, "toview.clearWatched", json!({})).await);
    assert_eq!(cleared["cleared"], true);

    // 4. history.cloudList & history.cloudRemove (+ aliases)
    let ch = unwrap_result(
        &envelope_call(&host, "history.cloud.list", json!({ "pageSize": 20 })).await,
    );
    assert_eq!(ch["hasMore"], true);
    assert_eq!(ch["max"], 70001);
    assert_eq!(ch["items"][0]["videoId"], "BV1CH100");
    assert_eq!(ch["items"][0]["finished"], true);
    assert!(
        ch["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    // Remove cloud history by videoId resolves cached aid with 0 detail() calls
    let ch_rem = unwrap_result(
        &envelope_call(&host, "history.cloud.remove", json!({ "videoId": "BV1CH100" })).await,
    );
    assert_eq!(ch_rem["removed"], true);
    assert_eq!(source.detail_calls.load(Ordering::SeqCst), 0);

    // 5. video.getDetail includes proxied ugc_season + caches episode aids
    let detail = unwrap_result(
        &envelope_call(&host, "video.getDetail", json!({ "videoId": "BV1EP001" })).await,
    );
    assert_eq!(detail["season"]["seasonId"], 9_765_160);
    assert_eq!(detail["season"]["epCount"], 2);
    assert!(
        detail["season"]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(
        detail["season"]["sections"][0]["episodes"][1]["videoId"],
        "BV1EP002"
    );
    assert_eq!(
        detail["season"]["sections"][0]["episodes"][1]["partId"],
        "7002"
    );
    assert!(
        detail["season"]["sections"][0]["episodes"][1]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );
    assert_eq!(source.detail_calls.load(Ordering::SeqCst), 1);

    // 6. comments.delete resolves cached episode aid without calling detail() again!
    let del_c = unwrap_result(
        &envelope_call(
            &host,
            "comments.delete",
            json!({ "videoId": "BV1EP002", "rpid": 55555 }),
        )
        .await,
    );
    assert_eq!(del_c["aid"], 90002);
    assert_eq!(del_c["rpid"], 55555);
    assert_eq!(del_c["deleted"], true);
    assert_eq!(source.detail_calls.load(Ordering::SeqCst), 1);
    drop(host);

    // Verify showFollowingNav persisted across restart and resets on null
    let restarted = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(Sprint4MockSource::new(true)),
    )
    .await
    .unwrap();
    let snap1 = unwrap_result(&envelope_call(&restarted, "app.getCoreSnapshot", json!({})).await);
    assert_eq!(snap1["settings"]["showFollowingNav"], true);
    let reset_sw = unwrap_result(
        &envelope_call(&restarted, "settings.update", json!({ "showFollowingNav": null })).await,
    );
    assert_eq!(reset_sw["showFollowingNav"], false);
}

#[tokio::test]
async fn sprint4_rpc_maps_unauthenticated_calls_to_auth_required() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: temp.path().to_path_buf(),
            source_mode: None,
        },
        SqliteUserDataStore::open_in_memory().unwrap(),
        Arc::new(Sprint4MockSource::new(false)),
    )
    .await
    .unwrap();

    for (method, payload) in [
        ("following.feed", json!({})),
        ("following.portal", json!({})),
        ("watchLater.list", json!({})),
        ("watchLater.add", json!({ "videoId": "BV1TEST" })),
        ("watchLater.remove", json!({ "aid": 1001 })),
        ("watchLater.clearViewed", json!({})),
        ("history.cloudList", json!({})),
        ("history.cloudRemove", json!({ "aid": 1001 })),
        ("comments.delete", json!({ "aid": 1001, "rpid": 555 })),
    ] {
        let err = envelope_call(&host, method, payload).await;
        assert_eq!(
            err["error"]["code"], "AUTH_REQUIRED",
            "expected AUTH_REQUIRED for {method}, got {err}"
        );
        assert_eq!(err["error"]["userAction"], "login");
    }
}

/// Live smoke test for Sprint 4 `ugc_season` parsing on `/x/web-interface/wbi/view`. Run with:
/// `cargo test -p miaobb-native-host --test sprint4_rpc live_sprint4_ugc_season -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "requires live Bilibili service and network access"]
async fn live_sprint4_ugc_season_deserializes_cleanly() {
    let source = BilibiliSource::new(None).expect("create anonymous Bilibili source");
    let detail = source
        .detail("BV1uPCvzzEGC")
        .await
        .expect("fetch live video detail with ugc_season");
    let season = detail.season.expect("BV1uPCvzzEGC should include ugc_season");
    println!(
        "[live] ugc_season: id={} title={} ep_count={} sections={}",
        season.season_id,
        season.title,
        season.ep_count,
        season.sections.len()
    );
    assert!(season.season_id > 0);
    assert!(!season.sections.is_empty());
}
