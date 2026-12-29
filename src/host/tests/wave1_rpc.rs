use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage, FollowingFeedPage, FollowingUp, WatchLaterPage, CommentEmote,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest, DynamicImage,
    DanmakuSendResult, FeedPage, HotSearchItem, InteractResult, SearchPage, SearchUsersPage,
    SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation, VideoStats, VideoSummary,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct MockSource;

fn sample_video(bvid: &str, aid: u64) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: "晴天 Live".into(),
        creator: "音乐现场".into(),
        duration_ms: 245_000,
        play_count: 100_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/sample.jpg".into(),
        aid: Some(aid),
        author_id: Some("4200".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/up.jpg".into()),
        danmaku_count: Some(888),
        pubdate: Some(1_700_000_000),
        rcmd_reason: Some("百万播放".into()),
        editorial_note: None,
    }
}

#[async_trait]
impl SourceAdapter for MockSource {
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
            items: vec![sample_video("BV1SEARCH", 101)],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        let summary = sample_video(video_id, 555_555);
        Ok(VideoDetail {
            aid: summary.aid,
            author_id: summary.author_id.clone(),
            author_avatar: summary.author_avatar.clone(),
            pubdate: summary.pubdate,
            stats: Some(VideoStats {
                view: 100_000,
                like: 5_000,
                coin: 1_200,
                favorite: 3_400,
                reply: 210,
                danmaku: 888,
                share: 300,
            }),
            relation: Some(VideoRelation {
                liked: false,
                coined: 0,
                favorited: false,
                following: false,
            }),
            season: None,
            summary,
            description: "现场版本".into(),
            parts: vec![VideoPart {
                cid: 777_001,
                page: 1,
                title: "P1".into(),
                duration_ms: 245_000,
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
            items: vec![sample_video("BV1FEED", 202)],
            page,
            fresh_idx,
            has_more: true,
            chart_label: None,
        })
    }

    async fn related_videos(&self, _video_id: &str) -> Result<Vec<VideoSummary>, SourceError> {
        Ok(vec![sample_video("BV1RELATED", 303)])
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
            total: 1,
            next: 1,
            next_offset: Some("next-cur".into()),
            is_end: false,
            pinned: None,
            items: vec![CommentItem {
                rpid: 9001,
                root: 0,
                parent: 0,
                member_mid: "4200".into(),
                member_name: "音乐现场".into(),
                member_avatar: "https://i0.hdslb.com/bfs/face/up.jpg".into(),
                member_level: 6,
                is_up: true,
                is_pinned: false,
                message: "好听[doge]".into(),
                emotes: vec![CommentEmote {
                    text: "[doge]".into(),
                    url: "https://i0.hdslb.com/bfs/emote/doge.png".into(),
                    size: 1,
                }],
                pictures: vec![DynamicImage {
                    url: "https://i0.hdslb.com/bfs/new_dyn/pic.webp".into(),
                    width: 540,
                    height: 720,
                }],
                mentions: Default::default(),
                like_count: 99,
                liked: false,
                up_liked: false,
                reply_count: 1,
                ctime: 1_700_000_000,
                location: Some("IP属地：北京".into()),
                replies_preview: Vec::new(),
            }],
            oid_str: aid.to_string(),
            reply_type: 1,
        })
    }

    async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        Ok(CommentRepliesPage {
            aid,
            root: None,
            items: vec![CommentItem {
                rpid: 9002,
                root,
                parent: root,
                member_mid: "11".into(),
                member_name: "听众".into(),
                member_avatar: "https://i0.hdslb.com/bfs/face/u.jpg".into(),
                member_level: 5,
                is_up: false,
                is_pinned: false,
                message: "确实".into(),
                emotes: Vec::new(),
                pictures: Vec::new(),
                mentions: Default::default(),
                like_count: 2,
                liked: false,
                up_liked: false,
                reply_count: 0,
                ctime: 1_700_000_010,
                location: None,
                replies_preview: Vec::new(),
            }],
            page,
            page_size,
            total: 1,
            has_more: false,
        })
    }

    async fn post_comment(
        &self,
        _aid: u64,
        message: &str,
        root: Option<u64>,
        parent: Option<u64>,
    ) -> Result<CommentItem, SourceError> {
        Ok(CommentItem {
            rpid: 9999,
            root: root.unwrap_or(0),
            parent: parent.unwrap_or(0),
            member_mid: "1".into(),
            member_name: "我".into(),
            member_avatar: String::new(),
            member_level: 6,
            is_up: false,
            is_pinned: false,
            message: message.into(),
            emotes: Vec::new(),
            pictures: Vec::new(),
                mentions: Default::default(),
            like_count: 0,
            liked: false,
            up_liked: false,
            reply_count: 0,
            ctime: 1_700_000_020,
            location: None,
            replies_preview: Vec::new(),
        })
    }

    async fn like_comment(&self, _aid: u64, _rpid: u64, _liked: bool) -> Result<(), SourceError> {
        Ok(())
    }

    async fn interact_video(
        &self,
        _video_id: &str,
        action: &str,
        multiply: u8,
        _select_like: bool,
        _target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError> {
        Ok(InteractResult {
            action: action.into(),
            liked: Some(action == "like" || action == "triple"),
            coined: (action == "coin" || action == "triple").then_some(u32::from(multiply)),
            favorited: (action == "triple").then_some(true),
            following: (action == "follow").then_some(true),
            message: None,
        })
    }

    async fn space_profile(&self, mid: &str) -> Result<SpaceProfile, SourceError> {
        Ok(SpaceProfile {
            mid: mid.into(),
            name: "音乐现场".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/up.jpg".into(),
            sign: "现场音乐".into(),
            level: 6,
            fans: 50_000,
            following_count: 10,
            archive_count: 25,
            like_num: 300_000,
            top_photo: Some("https://i0.hdslb.com/bfs/space/top.jpg".into()),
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
            items: vec![sample_video("BV1SPACE", 404)],
            page,
            page_size,
            total: 1,
            has_more: false,
        })
    }

    async fn danmaku_list(&self, cid: u64) -> Result<Vec<DanmakuItem>, SourceError> {
        Ok(vec![DanmakuItem {
            id: format!("{cid}-1"),
            time_ms: 1200,
            mode: 1,
            font_size: 25,
            color: "#ffffff".into(),
            timestamp: 1_700_000_000,
            text: "弹幕测试".into(),
        }])
    }

    async fn search_hot(&self) -> Result<Vec<HotSearchItem>, SourceError> {
        Ok(vec![HotSearchItem {
            keyword: "晴天".into(),
            show_name: "晴天现场".into(),
            icon: Some("https://i0.hdslb.com/bfs/hot.png".into()),
            position: 1,
        }])
    }

    async fn search_suggest(&self, term: &str) -> Result<Vec<String>, SourceError> {
        Ok(vec![format!("{term} 现场")])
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
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        let dmid = format!("mock-{}", request.cid);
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
        None
    }

    fn logout(&self) {}
}

async fn rpc(host: &NativeHost, method: &str, payload: Value) -> Value {
    host.dispatch(method, payload)
        .await
        .unwrap_or_else(|err| panic!("RPC {method} failed: {err}"))
}

#[tokio::test]
async fn wave1_rpc_methods_proxy_media_resolve_aid_and_persist_history_across_restarts() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("user-data.sqlite3");
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: None,
    };

    let host = NativeHost::with_parts(
        config.clone(),
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(MockSource),
    )
    .await
    .unwrap();

    // Feed + Related + Detail enriched DTO
    let feed = rpc(
        &host,
        "feed.recommended",
        json!({ "category": "music", "page": 1, "freshIdx": 1 }),
    )
    .await;
    assert_eq!(feed["category"], "music");
    assert_eq!(feed["items"][0]["bvid"], "BV1FEED");
    assert_eq!(feed["items"][0]["aid"], 202);
    assert!(feed["items"][0]["coverResourceId"].as_str().unwrap().starts_with("http://127.0.0.1:"));
    assert!(feed["items"][0]["authorAvatar"].as_str().unwrap().starts_with("http://127.0.0.1:"));

    let detail = rpc(&host, "video.getDetail", json!({ "videoId": "BV1DETAIL" })).await;
    assert_eq!(detail["aid"], 555_555);
    assert_eq!(detail["stats"]["like"], 5_000);
    assert_eq!(detail["relation"]["coined"], 0);

    let related = rpc(&host, "video.related", json!({ "videoId": "BV1DETAIL" })).await;
    assert_eq!(related["items"][0]["bvid"], "BV1RELATED");

    // Comments auto-resolve aid from videoId (even for uncached videoId) + proxy emotes/pictures/avatars
    let comments = rpc(
        &host,
        "comments.list",
        json!({ "videoId": "BV1UNCACHED", "sort": "hot" }),
    )
    .await;
    assert_eq!(comments["aid"], 555_555);
    assert_eq!(comments["nextOffset"], "next-cur");
    assert!(comments["items"][0]["memberAvatar"].as_str().unwrap().starts_with("http://127.0.0.1:"));
    assert!(comments["items"][0]["emotes"][0]["url"].as_str().unwrap().starts_with("http://127.0.0.1:"));
    assert_eq!(comments["items"][0]["pictureMeta"], serde_json::json!([{"width":540,"height":720}]));
    assert!(comments["items"][0]["pictures"][0].as_str().unwrap().starts_with("http://127.0.0.1:"));

    let replies = rpc(
        &host,
        "comments.replies",
        json!({ "videoId": "BV1UNCACHED", "root": 9001, "page": 1, "pageSize": 10 }),
    )
    .await;
    assert_eq!(replies["items"][0]["rpid"], 9002);

    let posted = rpc(
        &host,
        "comments.post",
        json!({ "videoId": "BV1UNCACHED", "message": "新评论" }),
    )
    .await;
    assert_eq!(posted["comment"]["rpid"], 9999);

    let liked_comment = rpc(
        &host,
        "comments.like",
        json!({ "aid": 555_555, "rpid": 9001, "liked": true }),
    )
    .await;
    assert_eq!(liked_comment["liked"], true);

    // Video interact
    let interact = rpc(
        &host,
        "video.interact",
        json!({ "videoId": "BV1DETAIL", "action": "triple" }),
    )
    .await;
    assert_eq!(interact["liked"], true);
    assert_eq!(interact["favorited"], true);

    // Space profile & videos
    let profile = rpc(&host, "space.profile", json!({ "mid": "4200" })).await;
    assert_eq!(profile["name"], "音乐现场");
    assert!(profile["avatarResourceId"].as_str().unwrap().starts_with("http://127.0.0.1:"));
    assert!(profile["topPhotoResourceId"].as_str().unwrap().starts_with("http://127.0.0.1:"));

    let space_videos = rpc(
        &host,
        "space.videos",
        json!({ "mid": "4200", "page": 1, "pageSize": 20, "order": "pubdate" }),
    )
    .await;
    assert_eq!(space_videos["items"][0]["bvid"], "BV1SPACE");

    // Danmaku
    let dm = rpc(&host, "danmaku.list", json!({ "partId": "777001" })).await;
    assert_eq!(dm["cid"], 777_001);
    assert_eq!(dm["items"][0]["text"], "弹幕测试");

    // Search hot / suggest / history
    let hot = rpc(&host, "search.hot", json!({})).await;
    assert_eq!(hot["items"][0]["keyword"], "晴天");
    assert!(hot["items"][0]["iconResourceId"].as_str().unwrap().starts_with("http://127.0.0.1:"));

    let suggest = rpc(&host, "search.suggest", json!({ "term": "晴天" })).await;
    assert_eq!(suggest["items"][0], "晴天 现场");

    rpc(&host, "search.history.add", json!({ "keyword": "周杰伦" })).await;
    let sh = rpc(&host, "search.history.list", json!({})).await;
    assert_eq!(sh["items"], json!(["周杰伦"]));
    rpc(&host, "search.history.remove", json!({ "keyword": "周杰伦" })).await;
    rpc(&host, "search.history.add", json!({ "keyword": "现场" })).await;
    let sh_cleared = rpc(&host, "search.history.clear", json!({})).await;
    assert_eq!(sh_cleared["items"], json!([]));

    // Watch history: pass a LOCAL proxy cover URL; verify raw HTTPS cover is stored and re-registered after restart!
    let first_cover = detail["coverResourceId"].as_str().unwrap().to_owned();
    let upserted = rpc(
        &host,
        "history.upsert",
        json!({
            "videoId": "BV1DETAIL",
            "partId": "777001",
            "coverUrl": first_cover,
            "positionMs": 42_000,
        }),
    )
    .await;
    assert_eq!(upserted["item"]["title"], "晴天 Live");
    assert_eq!(upserted["item"]["positionMs"], 42_000);
    drop(host);

    // Restart with a fresh NativeHost (new media gateway port/registry)
    let restarted = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(MockSource),
    )
    .await
    .unwrap();
    let listed = rpc(&restarted, "history.list", json!({})).await;
    assert_eq!(listed["items"].as_array().unwrap().len(), 1);
    let restarted_cover = listed["items"][0]["coverResourceId"].as_str().unwrap();
    assert!(restarted_cover.starts_with("http://127.0.0.1:"));
    assert_ne!(restarted_cover, first_cover);

    let after_remove = rpc(&restarted, "history.remove", json!({ "videoId": "BV1DETAIL" })).await;
    assert!(after_remove["items"].as_array().unwrap().is_empty());
    let after_clear = rpc(&restarted, "history.clear", json!({})).await;
    assert!(after_clear["items"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn settings_update_persists_extended_wave1_preferences_across_restart() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("user-data.sqlite3");
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: None,
    };

    let host = NativeHost::with_parts(
        config.clone(),
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(MockSource),
    )
    .await
    .unwrap();

    // Verify themeMode = "system" sets followSystem = true
    let sys_updated = rpc(
        &host,
        "settings.update",
        json!({ "themeMode": "system" }),
    )
    .await;
    assert_eq!(sys_updated["themeMode"], "system");
    assert_eq!(sys_updated["followSystem"], true);

    // Update all Wave 1 optional settings including themeMode = "dark" -> followSystem = false
    let updated = rpc(
        &host,
        "settings.update",
        json!({
            "resumePlayback": false,
            "themeMode": "dark",
            "autoNext": true,
            "playMode": "shuffle",
            "danmaku": { "enabled": true, "opacity": 0.85, "fontSize": 22 },
            "audioEffects": { "preset": "live", "eqGains": [2, 1, 0, -1, 2] },
        }),
    )
    .await;
    assert_eq!(updated["resumePlayback"], false);
    assert_eq!(updated["followSystem"], false);
    assert_eq!(updated["themeMode"], "dark");
    assert_eq!(updated["autoNext"], true);
    assert_eq!(updated["playMode"], "shuffle");
    assert_eq!(updated["danmaku"]["opacity"], 0.85);
    // Legacy audioEffects patches are silently tolerated without error and never emitted
    assert!(updated.get("audioEffects").is_none());
    drop(host);

    // Reload with a fresh NativeHost (even if SQLite holds a legacy extra key) and verify persistence
    let legacy_store = SqliteUserDataStore::open(&db_path).unwrap();
    let mut stored_settings = legacy_store.load_settings().unwrap();
    stored_settings
        .extra
        .insert("audioEffects".into(), json!({ "preset": "rock", "bands": [3, 2, 1] }));
    legacy_store.save_settings(&stored_settings).unwrap();
    let restarted = NativeHost::with_parts(config, legacy_store, Arc::new(MockSource))
        .await
        .unwrap();
    let snapshot = rpc(&restarted, "app.getCoreSnapshot", json!({})).await;
    let settings = &snapshot["settings"];
    assert_eq!(settings["resumePlayback"], false);
    assert_eq!(settings["followSystem"], false);
    assert_eq!(settings["themeMode"], "dark");
    assert_eq!(settings["autoNext"], true);
    assert_eq!(settings["playMode"], "shuffle");
    assert_eq!(settings["danmaku"]["enabled"], true);
    assert!(settings.get("audioEffects").is_none());

    // Verify passing null clears an optional key without affecting others
    let cleared = rpc(
        &restarted,
        "settings.update",
        json!({ "danmaku": null, "followSystem": true }),
    )
    .await;
    assert_eq!(cleared["followSystem"], true);
    assert_eq!(cleared["themeMode"], "dark");
    assert!(cleared.get("danmaku").is_none());
}
