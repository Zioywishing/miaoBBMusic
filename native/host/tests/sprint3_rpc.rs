use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage, FollowingFeedPage, FollowingUp, WatchLaterPage, CommentItem,
    CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest, DanmakuSendResult, FeedPage,
    HotSearchItem, InteractResult, SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage,
    SubtitleCue, SubtitleTrack, SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation,
    VideoStats, VideoSummary,
};
use miaobb_native_core::infrastructure::bilibili::{
    BilibiliError, QrLogin, is_allowed_subtitle_url, normalize_subtitle_fetch_url,
};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    BilibiliSource, DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError,
    SourceUser,
};
use serde_json::{Value, json};

struct Sprint3MockSource {
    need_login_subtitles: bool,
    fetch_calls: AtomicUsize,
}

impl Sprint3MockSource {
    fn new(need_login_subtitles: bool) -> Self {
        Self {
            need_login_subtitles,
            fetch_calls: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl SourceAdapter for Sprint3MockSource {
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
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: video_id.into(),
                title: "练唱曲目".into(),
                creator: "音乐台".into(),
                duration_ms: 200_000,
                play_count: 1000,
                cover_url: "https://i0.hdslb.com/cover.jpg".into(),
                aid: Some(12345),
                ..Default::default()
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 777001,
                page: 1,
                title: "P1".into(),
                duration_ms: 200_000,
            }],
            aid: Some(12345),
            author_id: None,
            author_avatar: None,
            pubdate: None,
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
        if self.need_login_subtitles {
            return Ok(SubtitleTracksPage {
                bvid: bvid.unwrap_or("").to_owned(),
                cid,
                need_login: true,
                tracks: Vec::new(),
                chapters: Vec::new(),
            });
        }
        Ok(SubtitleTracksPage {
            bvid: bvid.unwrap_or("").to_owned(),
            cid,
            need_login: false,
            tracks: vec![SubtitleTrack {
                id: "t-zh".into(),
                lan: "zh-CN".into(),
                lan_doc: "中文（简体）".into(),
                is_ai: false,
                subtitle_url: "https://aisubtitle.hdslb.com/bfs/subtitle/t-zh.json".into(),
                ai_type: 0,
                ai_status: 0,
            }],
            chapters: Vec::new(),
        })
    }

    async fn fetch_subtitle_cues(&self, url: &str) -> Result<Vec<SubtitleCue>, SourceError> {
        let normalized = normalize_subtitle_fetch_url(url);
        let parsed = reqwest::Url::parse(&normalized)
            .map_err(|_| SourceError::Bilibili(BilibiliError::InvalidSubtitleUrl))?;
        if !is_allowed_subtitle_url(&parsed, None) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidSubtitleUrl));
        }
        self.fetch_calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![
            SubtitleCue {
                index: 0,
                from_ms: 1_000,
                to_ms: 4_500,
                text: "第一句歌词".into(),
            },
            SubtitleCue {
                index: 1,
                from_ms: 5_000,
                to_ms: 9_000,
                text: "第二句歌词".into(),
            },
        ])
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
async fn sprint3_subtitles_caching_ssrf_bookmarks_and_settings_persistence() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("user-data.sqlite3");
    let config = HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: None,
    };

    let source = Arc::new(Sprint3MockSource::new(false));
    let host = NativeHost::with_parts(
        config.clone(),
        SqliteUserDataStore::open(&db_path).unwrap(),
        source.clone(),
    )
    .await
    .unwrap();

    // 1. subtitles.list (+ alias subtitle.tracks)
    let tracks = unwrap_result(
        &envelope_call(
            &host,
            "subtitle.tracks",
            json!({ "videoId": "BV1PRACTICE", "partId": "777001" }),
        )
        .await,
    );
    assert_eq!(tracks["bvid"], "BV1PRACTICE");
    assert_eq!(tracks["cid"], 777_001);
    assert_eq!(tracks["needLogin"], false);
    assert_eq!(tracks["tracks"][0]["lan"], "zh-CN");
    assert_eq!(tracks["tracks"][0]["isAi"], false);
    assert_eq!(
        tracks["tracks"][0]["subtitleUrl"],
        "https://aisubtitle.hdslb.com/bfs/subtitle/t-zh.json"
    );
    assert_eq!(
        tracks["tracks"][0]["url"],
        "https://aisubtitle.hdslb.com/bfs/subtitle/t-zh.json"
    );

    // 2. subtitles.fetch (+ alias subtitle.fetch) + 32-entry bounded cache hit
    let fetched1 = unwrap_result(
        &envelope_call(
            &host,
            "subtitles.fetch",
            json!({ "url": "//aisubtitle.hdslb.com/bfs/subtitle/t-zh.json" }),
        )
        .await,
    );
    assert_eq!(fetched1["cues"].as_array().unwrap().len(), 2);
    assert_eq!(fetched1["cues"][0]["index"], 0);
    assert_eq!(fetched1["cues"][0]["fromMs"], 1_000);
    assert_eq!(fetched1["cues"][0]["text"], "第一句歌词");
    assert_eq!(fetched1["cues"][0]["content"], "第一句歌词");
    assert_eq!(source.fetch_calls.load(Ordering::SeqCst), 1);

    // Second fetch with same normalized URL hits HostState cache (0 additional upstream calls!)
    let _fetched2 = unwrap_result(
        &envelope_call(
            &host,
            "subtitle.fetch",
            json!({ "url": "https://aisubtitle.hdslb.com/bfs/subtitle/t-zh.json" }),
        )
        .await,
    );
    assert_eq!(source.fetch_calls.load(Ordering::SeqCst), 1);

    // Fill cache past 32 entries to verify eviction of oldest entry
    for i in 0..32 {
        unwrap_result(
            &envelope_call(
                &host,
                "subtitles.fetch",
                json!({ "url": format!("https://i0.hdslb.com/bfs/subtitle/fill-{i}.json") }),
            )
            .await,
        );
    }
    assert_eq!(source.fetch_calls.load(Ordering::SeqCst), 33);
    // Original entry was evicted -> triggers fresh fetch (34)
    unwrap_result(
        &envelope_call(
            &host,
            "subtitles.fetch",
            json!({ "url": "https://aisubtitle.hdslb.com/bfs/subtitle/t-zh.json" }),
        )
        .await,
    );
    assert_eq!(source.fetch_calls.load(Ordering::SeqCst), 34);

    // 3. SSRF rejection returns INVALID_REQUEST
    let ssrf_err = envelope_call(
        &host,
        "subtitles.fetch",
        json!({ "url": "http://169.254.169.254/latest/meta-data" }),
    )
    .await;
    assert_eq!(ssrf_err["error"]["code"], "INVALID_REQUEST");

    // 4. Offline unauthenticated practice A-B bookmarks CRUD + validation + restart durability
    let bad_range = envelope_call(
        &host,
        "bookmarks.save",
        json!({ "videoId": "BV1PRACTICE", "startMs": 10_000, "endMs": 10_000 }),
    )
    .await;
    assert_eq!(bad_range["error"]["code"], "INVALID_REQUEST");

    let saved1 = unwrap_result(
        &envelope_call(
            &host,
            "bookmarks.save",
            json!({
                "videoId": "BV1PRACTICE",
                "partId": "777001",
                "label": "",
                "startMs": 65_000,
                "endMs": 85_000
            }),
        )
        .await,
    );
    assert_eq!(saved1["item"]["label"], "片段 01:05–01:25");
    let id1 = saved1["item"]["id"].as_str().unwrap().to_owned();

    let saved2 = unwrap_result(
        &envelope_call(
            &host,
            "bookmarks.save",
            json!({
                "videoId": "BV1PRACTICE",
                "partId": "777001",
                "label": "副歌第一段",
                "startMs": 20_000,
                "endMs": 40_000
            }),
        )
        .await,
    );
    // Returned sorted ascending by startMs
    assert_eq!(saved2["items"][0]["label"], "副歌第一段");
    assert_eq!(saved2["items"][1]["id"], id1);

    // 5. Subtitle settings persisted in settings.update
    let updated_settings = unwrap_result(
        &envelope_call(
            &host,
            "settings.update",
            json!({
                "subtitleEnabled": true,
                "subtitlePreferredLan": "ai-zh"
            }),
        )
        .await,
    );
    assert_eq!(updated_settings["subtitleEnabled"], true);
    assert_eq!(updated_settings["subtitlePreferredLan"], "ai-zh");

    drop(host);

    // Restart with fresh NativeHost (guest source with need_login_subtitles = true)
    let restarted = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(Sprint3MockSource::new(true)),
    )
    .await
    .unwrap();

    // Verify guest needLogin response
    let guest_tracks = unwrap_result(
        &envelope_call(
            &restarted,
            "subtitles.list",
            json!({ "bvid": "BV1PRACTICE", "cid": 777_001 }),
        )
        .await,
    );
    assert_eq!(guest_tracks["needLogin"], true);
    assert!(guest_tracks["tracks"].as_array().unwrap().is_empty());

    // Verify bookmarks survived restart & bookmarks.delete alias removes cleanly
    let listed = unwrap_result(
        &envelope_call(
            &restarted,
            "bookmarks.list",
            json!({ "videoId": "BV1PRACTICE", "partId": "777001" }),
        )
        .await,
    );
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);

    let after_del = unwrap_result(
        &envelope_call(
            &restarted,
            "bookmarks.delete",
            json!({ "videoId": "BV1PRACTICE", "partId": "777001", "id": id1 }),
        )
        .await,
    );
    assert_eq!(after_del["removedId"], id1);
    assert_eq!(after_del["items"].as_array().unwrap().len(), 1);

    // Verify subtitle settings survived restart in app.getCoreSnapshot
    let snapshot = unwrap_result(&envelope_call(&restarted, "app.getCoreSnapshot", json!({})).await);
    assert_eq!(snapshot["settings"]["subtitleEnabled"], true);
    assert_eq!(snapshot["settings"]["subtitlePreferredLan"], "ai-zh");
}

/// Live smoke test for Sprint 3 `/x/player/wbi/v2` subtitle listing. Run with:
/// `cargo test -p miaobb-native-host --test sprint3_rpc live_sprint3_subtitle -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "requires live Bilibili service and network access"]
async fn live_sprint3_subtitle_tracks_deserialize_cleanly() {
    let source = BilibiliSource::new(None).expect("create anonymous Bilibili source");
    let page = source
        .subtitle_tracks(Some("BV1GJ411x7h7"), None, 137_649_199)
        .await
        .expect("fetch live player/wbi/v2 subtitle tracks");
    println!(
        "[live] subtitles.list: bvid={} cid={} need_login={} tracks={}",
        page.bvid,
        page.cid,
        page.need_login,
        page.tracks.len()
    );
    assert_eq!(page.cid, 137_649_199);
}

#[tokio::test]
async fn sprint3_5_feature_switches_defaults_roundtrip_alias_sync_and_unknown_key_stripping() {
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
        Arc::new(Sprint3MockSource::new(false)),
    )
    .await
    .unwrap();

    // 1. Fresh DB exposes exact Sprint 3.5 minimalist defaults for all 10 switches
    let initial_snapshot =
        unwrap_result(&envelope_call(&host, "app.getCoreSnapshot", json!({})).await);
    let initial = &initial_snapshot["settings"];
    assert_eq!(initial["showHomeCategories"], false);
    assert_eq!(initial["showSearchDiscovery"], false);
    assert_eq!(initial["showDanmaku"], false);
    assert_eq!(initial["showSubtitles"], false);
    assert_eq!(initial["autoPlayNext"], false);
    assert_eq!(initial["showCommentBadges"], false);
    assert_eq!(initial["showResumePrompt"], false);
    assert_eq!(initial["enableMiniPlayer"], true);
    assert_eq!(initial["showComments"], true);
    assert_eq!(initial["showRelated"], true);

    // 2. Unknown keys and invalid non-bool types are stripped/ignored without failing
    let sanitized = unwrap_result(
        &envelope_call(
            &host,
            "settings.update",
            json!({
                "unknownExtraFlag": true,
                "audioEffects": { "preset": "bass" },
                "showHomeCategories": "not-a-bool",
                "enableMiniPlayer": 123,
            }),
        )
        .await,
    );
    assert!(sanitized.get("unknownExtraFlag").is_none());
    assert!(sanitized.get("audioEffects").is_none());
    assert_eq!(sanitized["showHomeCategories"], false);
    assert_eq!(sanitized["enableMiniPlayer"], true);

    // 3. Invert ALL 10 switches + verify alias mirrors (autoPlayNext -> autoNext, showSubtitles -> subtitleEnabled)
    let flipped = unwrap_result(
        &envelope_call(
            &host,
            "settings.update",
            json!({
                "showHomeCategories": true,
                "showSearchDiscovery": true,
                "showDanmaku": true,
                "showSubtitles": true,
                "autoPlayNext": true,
                "enableMiniPlayer": false,
                "showComments": false,
                "showRelated": false,
                "showCommentBadges": true,
                "showResumePrompt": true,
            }),
        )
        .await,
    );
    assert_eq!(flipped["showHomeCategories"], true);
    assert_eq!(flipped["showSearchDiscovery"], true);
    assert_eq!(flipped["showDanmaku"], true);
    assert_eq!(flipped["showSubtitles"], true);
    assert_eq!(flipped["subtitleEnabled"], true);
    assert_eq!(flipped["autoPlayNext"], true);
    assert_eq!(flipped["autoNext"], true);
    assert_eq!(flipped["enableMiniPlayer"], false);
    assert_eq!(flipped["showComments"], false);
    assert_eq!(flipped["showRelated"], false);
    assert_eq!(flipped["showCommentBadges"], true);
    assert_eq!(flipped["showResumePrompt"], true);
    drop(host);

    // 4. Restart with a fresh NativeHost to verify SQLite round-trip durability
    let restarted = NativeHost::with_parts(
        config.clone(),
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(Sprint3MockSource::new(false)),
    )
    .await
    .unwrap();
    let persisted = unwrap_result(&envelope_call(&restarted, "app.getCoreSnapshot", json!({})).await);
    let ps = &persisted["settings"];
    assert_eq!(ps["showHomeCategories"], true);
    assert_eq!(ps["showSearchDiscovery"], true);
    assert_eq!(ps["showDanmaku"], true);
    assert_eq!(ps["showSubtitles"], true);
    assert_eq!(ps["subtitleEnabled"], true);
    assert_eq!(ps["autoPlayNext"], true);
    assert_eq!(ps["autoNext"], true);
    assert_eq!(ps["enableMiniPlayer"], false);
    assert_eq!(ps["showComments"], false);
    assert_eq!(ps["showRelated"], false);
    assert_eq!(ps["showCommentBadges"], true);
    assert_eq!(ps["showResumePrompt"], true);

    // 5. Alias sync (autoNext <-> autoPlayNext, subtitleEnabled <-> showSubtitles)
    //    AND strict parent -> child hierarchy (showDanmaku -> danmaku.enabled, never reverse!)
    let rev = unwrap_result(
        &envelope_call(
            &restarted,
            "settings.update",
            json!({
                "autoNext": false,
                "subtitleEnabled": false,
                "danmaku": { "enabled": false, "opacity": 0.7 },
            }),
        )
        .await,
    );
    assert_eq!(rev["autoNext"], false);
    assert_eq!(rev["autoPlayNext"], false);
    assert_eq!(rev["subtitleEnabled"], false);
    assert_eq!(rev["showSubtitles"], false);
    // In-player danmaku.enabled = false MUST NOT overwrite global showDanmaku = true!
    assert_eq!(rev["showDanmaku"], true);
    assert_eq!(rev["danmaku"]["enabled"], false);

    // Turning off parent showDanmaku = false forces child danmaku.enabled = false
    let dm_off = unwrap_result(
        &envelope_call(&restarted, "settings.update", json!({ "showDanmaku": false })).await,
    );
    assert_eq!(dm_off["showDanmaku"], false);
    assert_eq!(dm_off["danmaku"]["enabled"], false);

    // Turning on parent showDanmaku = true (without explicit danmaku.enabled) restores danmaku.enabled = true
    let dm_on = unwrap_result(
        &envelope_call(&restarted, "settings.update", json!({ "showDanmaku": true })).await,
    );
    assert_eq!(dm_on["showDanmaku"], true);
    assert_eq!(dm_on["danmaku"]["enabled"], true);

    // Explicit showDanmaku = true + danmaku.enabled = false respects the explicit child toggle
    let dm_explicit = unwrap_result(
        &envelope_call(
            &restarted,
            "settings.update",
            json!({ "showDanmaku": true, "danmaku": { "enabled": false, "opacity": 0.7 } }),
        )
        .await,
    );
    assert_eq!(dm_explicit["showDanmaku"], true);
    assert_eq!(dm_explicit["danmaku"]["enabled"], false);

    // Passing null restores default values (enableMiniPlayer -> true, showComments -> true)
    let reset = unwrap_result(
        &envelope_call(
            &restarted,
            "settings.update",
            json!({ "enableMiniPlayer": null, "showComments": null, "autoPlayNext": null }),
        )
        .await,
    );
    assert_eq!(reset["enableMiniPlayer"], true);
    assert_eq!(reset["showComments"], true);
    assert_eq!(reset["autoPlayNext"], false);
    assert!(reset.get("autoNext").is_none());
    drop(restarted);

    // 6. Legacy pre-3.5 SQLite database compatibility (only legacy keys stored, no 3.5 keys)
    let legacy_temp = tempfile::tempdir().unwrap();
    let legacy_db = legacy_temp.path().join("legacy.sqlite3");
    {
        let store = SqliteUserDataStore::open(&legacy_db).unwrap();
        let mut s = store.load_settings().unwrap();
        s.extra.insert("autoNext".into(), json!(true));
        s.extra.insert("subtitleEnabled".into(), json!(true));
        s.extra
            .insert("danmaku".into(), json!({ "enabled": true, "opacity": 0.9 }));
        s.extra
            .insert("unknownLegacyBlob".into(), json!({ "foo": "bar" }));
        store.save_settings(&s).unwrap();
    }
    let legacy_host = NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: legacy_temp.path().to_path_buf(),
            source_mode: None,
        },
        SqliteUserDataStore::open(&legacy_db).unwrap(),
        Arc::new(Sprint3MockSource::new(false)),
    )
    .await
    .unwrap();
    let legacy_snap =
        unwrap_result(&envelope_call(&legacy_host, "app.getCoreSnapshot", json!({})).await);
    let ls = &legacy_snap["settings"];
    assert_eq!(ls["autoPlayNext"], true);
    assert_eq!(ls["showSubtitles"], true);
    // Legacy danmaku.enabled without showDanmaku still defaults showDanmaku to minimalist false
    assert_eq!(ls["showDanmaku"], false);
    assert!(ls.get("unknownLegacyBlob").is_none());
}

#[tokio::test]
async fn sprint5_settings_last_feed_category_and_mobile_nav_position_persist_and_validate() {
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
        Arc::new(Sprint3MockSource::new(false)),
    )
    .await
    .unwrap();

    // 1. Fresh DB defaults: mobileNavPosition == "auto", lastFeedCategory omitted, all 11 switches intact
    let snap0 = unwrap_result(&envelope_call(&host, "app.getCoreSnapshot", json!({})).await);
    assert_eq!(snap0["settings"]["mobileNavPosition"], "auto");
    assert_eq!(snap0["settings"]["glassMode"], "auto");
    assert_eq!(snap0["settings"]["showSearchHistory"], true);
    assert!(snap0["settings"].get("lastFeedCategory").is_none());
    assert_eq!(snap0["settings"]["showHomeCategories"], false);
    assert_eq!(snap0["settings"]["showFollowingNav"], false);
    assert_eq!(snap0["settings"]["enableMiniPlayer"], true);

    // 2. Valid enum values persist cleanly
    let updated = unwrap_result(
        &envelope_call(
            &host,
            "settings.update",
            json!({
                "lastFeedCategory": "music",
                "mobileNavPosition": "bottom",
                "glassMode": "blur",
                "showSearchHistory": false,
            }),
        )
        .await,
    );
    assert_eq!(updated["lastFeedCategory"], "music");
    assert_eq!(updated["mobileNavPosition"], "bottom");
    assert_eq!(updated["glassMode"], "blur");

    // 3. Invalid enum strings or wrong types are silently ignored without overwriting valid values
    let invalid = unwrap_result(
        &envelope_call(
            &host,
            "settings.update",
            json!({
                "lastFeedCategory": "nonexistent-tab",
                "mobileNavPosition": "left",
                "glassMode": "unsupported",
                "showSearchDiscovery": true,
            }),
        )
        .await,
    );
    assert_eq!(invalid["lastFeedCategory"], "music");
    assert_eq!(invalid["mobileNavPosition"], "bottom");
    assert_eq!(invalid["glassMode"], "blur");
    assert_eq!(invalid["showSearchHistory"], false);

    let non_string = unwrap_result(
        &envelope_call(
            &host,
            "settings.update",
            json!({
                "lastFeedCategory": 42,
                "mobileNavPosition": false,
            }),
        )
        .await,
    );
    assert_eq!(non_string["lastFeedCategory"], "music");
    assert_eq!(non_string["mobileNavPosition"], "bottom");
    drop(host);

    // 4. Persisted across restart in SQLite
    let restarted = NativeHost::with_parts(
        config,
        SqliteUserDataStore::open(&db_path).unwrap(),
        Arc::new(Sprint3MockSource::new(false)),
    )
    .await
    .unwrap();
    let snap1 = unwrap_result(&envelope_call(&restarted, "app.getCoreSnapshot", json!({})).await);
    assert_eq!(snap1["settings"]["lastFeedCategory"], "music");
    assert_eq!(snap1["settings"]["mobileNavPosition"], "bottom");
    assert_eq!(snap1["settings"]["glassMode"], "blur");
    assert_eq!(snap1["settings"]["showSearchHistory"], false);

    // 5. Passing null clears lastFeedCategory and resets mobileNavPosition back to "auto"
    let reset = unwrap_result(
        &envelope_call(
            &restarted,
            "settings.update",
            json!({
                "lastFeedCategory": null,
                "mobileNavPosition": null,
                "glassMode": null,
            }),
        )
        .await,
    );
    assert!(reset.get("lastFeedCategory").is_none());
    assert_eq!(reset["mobileNavPosition"], "auto");
    assert_eq!(reset["glassMode"], "auto");
}
