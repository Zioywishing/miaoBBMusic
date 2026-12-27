use std::sync::Arc;

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoDetail, VideoPart, VideoRelation, VideoStats, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

struct Sprint6MockSource;

fn sample_video(bvid: &str, aid: u64, title: &str) -> VideoSummary {
    VideoSummary {
        bvid: bvid.into(),
        title: title.into(),
        creator: "音乐现场".into(),
        duration_ms: 245_000,
        play_count: 88_000,
        cover_url: "https://i0.hdslb.com/bfs/archive/s6.jpg".into(),
        aid: Some(aid),
        author_id: Some("9001".into()),
        author_avatar: Some("https://i0.hdslb.com/bfs/face/s6.jpg".into()),
        danmaku_count: Some(320),
        pubdate: Some(1_710_000_000),
        rcmd_reason: Some("本周热门推荐".into()),
        editorial_note: None,
    }
}

#[async_trait]
impl SourceAdapter for Sprint6MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k6".into(),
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
            items: vec![sample_video("BV1S6SEARCH", 101, "搜索曲")],
            page,
            total: 1,
            has_more: false,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        let (canonical_bvid, aid, title) = if video_id.eq_ignore_ascii_case("av170001") {
            ("BV17x411w7KC", 170001_u64, "AV 解析详情")
        } else {
            (video_id, 60001_u64, "晴天 Live")
        };
        let summary = sample_video(canonical_bvid, aid, title);
        Ok(VideoDetail {
            aid: Some(aid),
            author_id: summary.author_id.clone(),
            author_avatar: summary.author_avatar.clone(),
            pubdate: summary.pubdate,
            stats: Some(VideoStats {
                view: 88_000,
                like: 5_000,
                coin: 1_200,
                favorite: 3_400,
                reply: 220,
                danmaku: 320,
                share: 150,
            }),
            relation: Some(VideoRelation::default()),
            season: None,
            summary,
            description: "Sprint 6 测试详情".into(),
            parts: vec![VideoPart {
                cid: 1001,
                page: 1,
                title: "完整版".into(),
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
        quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        Ok(PlayableStream {
            url: String::new(),
            backup_urls: Vec::new(),
            content_type: "audio/wav".into(),
            cookie_header: None,
            bytes: Some(vec![0, 1, 2, 3]),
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
        Ok(vec![0, 1, 2, 3])
    }

    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        let chart_label = match category {
            "weekly" => Some("2026第403期 12.04 - 12.10".into()),
            "rank_music" => Some("音乐区热门榜".into()),
            "rank_cover" => Some("翻唱区热门榜".into()),
            _ => None,
        };
        Ok(FeedPage {
            category: category.to_owned(),
            items: vec![sample_video("BV1CHART001", 7001, "榜单第一名")],
            page,
            fresh_idx,
            has_more: false,
            chart_label,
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
        Err(SourceError::NotAuthenticated)
    }

    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn interact_video(
        &self,
        _bvid: &str,
        _action: &str,
        _multiply: u8,
        _select_like: bool,
        _target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn space_profile(&self, _mid: &str) -> Result<SpaceProfile, SourceError> {
        Err(SourceError::NotAuthenticated)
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
            mid: mid.to_owned(),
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

    async fn send_danmaku(
        &self,
        _request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        Err(SourceError::NotAuthenticated)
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
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_favorite_resources(
        &self,
        _media_id: u64,
        _page: u32,
        _page_size: u32,
        _keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_favorite_deal(
        &self,
        _rid: u64,
        _add_media_ids: &[u64],
        _del_media_ids: &[u64],
    ) -> Result<CloudFavoriteDealResult, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError> {
        Ok(SubtitleTracksPage {
            bvid: bvid.unwrap_or_default().to_owned(),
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
        Err(SourceError::NotAuthenticated)
    }

    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_add(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_history_list(
        &self,
        _max: Option<u64>,
        _view_at: Option<u64>,
        _page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    async fn cloud_history_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Err(SourceError::NotAuthenticated)
    }

    fn session(&self) -> Option<String> {
        None
    }

    fn logout(&self) {}
}

async fn make_host(dir: &std::path::Path) -> Arc<NativeHost> {
    let store = SqliteUserDataStore::open(&dir.join("user-data.sqlite3")).unwrap();
    NativeHost::with_parts(
        HostConfig {
            platform: "desktop".into(),
            data_dir: dir.to_path_buf(),
            source_mode: None,
        },
        store,
        Arc::new(Sprint6MockSource),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn sprint6_charts_chart_label_av_detail_and_settings_validation() {
    let temp = tempfile::tempdir().unwrap();
    let host = make_host(temp.path()).await;

    // 1. feed.recommended + feed.home alias expose chartLabel for weekly / rank_music / rank_cover
    let weekly = host
        .dispatch("feed.recommended", json!({ "category": "weekly", "page": 1 }))
        .await
        .unwrap();
    assert_eq!(weekly["category"], "weekly");
    assert_eq!(weekly["chartLabel"], "2026第403期 12.04 - 12.10");
    assert!(
        weekly["items"][0]["coverResourceId"]
            .as_str()
            .unwrap()
            .starts_with("http://127.0.0.1:")
    );

    let rank_music = host
        .dispatch("feed.home", json!({ "category": "rank_music", "page": 1 }))
        .await
        .unwrap();
    assert_eq!(rank_music["category"], "rank_music");
    assert_eq!(rank_music["chartLabel"], "音乐区热门榜");

    let rank_cover = host
        .dispatch("feed.recommended", json!({ "category": "rank_cover", "page": 1 }))
        .await
        .unwrap();
    assert_eq!(rank_cover["category"], "rank_cover");
    assert_eq!(rank_cover["chartLabel"], "翻唱区热门榜");

    // Non-chart category omits chartLabel
    let popular = host
        .dispatch("feed.recommended", json!({ "category": "popular", "page": 1 }))
        .await
        .unwrap();
    assert!(popular.get("chartLabel").is_none());

    // 2. lastFeedCategory accepts chart categories
    let updated = host
        .dispatch("settings.update", json!({ "lastFeedCategory": "rank_music" }))
        .await
        .unwrap();
    assert_eq!(updated["lastFeedCategory"], "rank_music");

    // 3. av<digits> detail lookup resolves canonical BV...
    let detail = host
        .dispatch("video.getDetail", json!({ "videoId": "av170001" }))
        .await
        .unwrap();
    assert_eq!(detail["bvid"], "BV17x411w7KC");
    assert_eq!(detail["aid"], 170001);
}

#[tokio::test]
async fn sprint6_library_export_import_m3u8_and_error_envelopes() {
    let src_dir = tempfile::tempdir().unwrap();
    let src_host = make_host(src_dir.path()).await;

    // Seed folder, video (with newline injection attempt), and A-B bookmark
    let created = src_host
        .dispatch(
            "favorite.createFolder",
            json!({ "parentId": "root", "name": "练唱歌单\n#EXT-X-FAKE" }),
        )
        .await
        .unwrap();
    let folder_id = created["nodeId"].as_str().unwrap().to_owned();

    src_host
        .dispatch(
            "favorite.addVideo",
            json!({
                "folderId": folder_id,
                "videoId": "BV1S6TEST",
                "title": "晴天 Live\r\n#EXTINF:1,bad",
                "creator": "音乐现场",
                "durationMs": 245_000,
                "coverUrl": "https://i0.hdslb.com/bfs/archive/s6.jpg"
            }),
        )
        .await
        .unwrap();

    src_host
        .dispatch(
            "bookmarks.save",
            json!({
                "videoId": "BV1S6TEST",
                "partId": "1001",
                "label": "副歌段落",
                "startMs": 15_000,
                "endMs": 45_000
            }),
        )
        .await
        .unwrap();

    // 1. library.exportM3u8 sanitizes directive injection cleanly
    let m3u8 = src_host
        .dispatch("library.exportM3u8", json!({ "nodeId": folder_id }))
        .await
        .unwrap();
    assert_eq!(m3u8["count"], 1);
    assert_eq!(m3u8["mimeType"], "audio/x-mpegurl");
    let m3u8_lines: Vec<&str> = m3u8["content"].as_str().unwrap().lines().collect();
    assert_eq!(m3u8_lines.len(), 4);
    assert_eq!(m3u8_lines[0], "#EXTM3U");
    assert_eq!(m3u8_lines[1], "#PLAYLIST:练唱歌单 #EXT-X-FAKE");
    assert_eq!(
        m3u8_lines[2],
        "#EXTINF:245,音乐现场 - 晴天 Live #EXTINF:1,bad"
    );
    assert_eq!(m3u8_lines[3], "https://www.bilibili.com/video/BV1S6TEST");

    // 2. library.exportJson produces portable schemaVersion: 1 JSON
    let exported = src_host
        .dispatch("library.exportJson", json!({}))
        .await
        .unwrap();
    assert_eq!(exported["stats"]["folders"], 1);
    assert_eq!(exported["stats"]["videos"], 1);
    assert_eq!(exported["stats"]["bookmarks"], 1);
    let content = exported["content"].as_str().unwrap().to_owned();

    // 3. Import into a fresh host in merge mode, check revision & persistence across restart
    let dst_dir = tempfile::tempdir().unwrap();
    let dst_host = make_host(dst_dir.path()).await;
    let snap_before = dst_host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    let rev_before = snap_before["revision"].as_str().unwrap().to_owned();

    let imported = dst_host
        .dispatch(
            "library.importJson",
            json!({ "content": content, "mode": "merge" }),
        )
        .await
        .unwrap();
    assert_eq!(imported["importedFolders"], 1);
    assert_eq!(imported["importedVideos"], 1);
    assert_eq!(imported["importedBookmarks"], 1);
    assert_eq!(imported["skippedDuplicates"], 0);
    assert_ne!(imported["revision"].as_str().unwrap(), rev_before);

    // Subfolder mode mounts under "导入的收藏 · YYYY-MM-DD"
    let sub_imported = dst_host
        .dispatch(
            "library.importJson",
            json!({ "content": content, "mode": "subfolder" }),
        )
        .await
        .unwrap();
    assert_eq!(sub_imported["importedFolders"], 2);

    // 4. Malformed payload returns exact INVALID_BACKUP_FORMAT error envelope with 0 partial writes
    let bad_req = json!({
        "requestId": "req-bad-backup",
        "method": "library.importJson",
        "payloadJson": json!({ "content": "{not-valid-json", "mode": "merge" }).to_string(),
        "protocolVersion": 1
    })
    .to_string();
    let bad_resp: Value = serde_json::from_str(&dst_host.handle_envelope_json(&bad_req).await).unwrap();
    assert_eq!(bad_resp["error"]["code"], "INVALID_BACKUP_FORMAT");
    assert_eq!(bad_resp["error"]["category"], "validation");
    assert_eq!(bad_resp["error"]["retryable"], false);

    // Drop and reopen host to confirm full SQLite durability
    drop(dst_host);
    let reopened = make_host(dst_dir.path()).await;
    let snap_after = reopened
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    let root_children = snap_after["favorites"]["children"].as_array().unwrap();
    assert_eq!(root_children.len(), 2);
    assert!(root_children
        .iter()
        .any(|c| c["name"].as_str().unwrap().starts_with("导入的收藏 · ")));
    let bms = reopened
        .dispatch(
            "bookmarks.list",
            json!({ "videoId": "BV1S6TEST", "partId": "1001" }),
        )
        .await
        .unwrap();
    assert_eq!(bms["items"].as_array().unwrap().len(), 1);
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint6_fixture_source_supports_charts_and_av_ids() {
    let temp = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: temp.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let weekly = host
        .dispatch("feed.recommended", json!({ "category": "weekly", "page": 1 }))
        .await
        .unwrap();
    assert_eq!(weekly["chartLabel"], "2026第403期 12.04 - 12.10");
    assert!(!weekly["items"].as_array().unwrap().is_empty());

    let detail = host
        .dispatch("video.getDetail", json!({ "videoId": "av100001" }))
        .await
        .unwrap();
    assert!(!detail["bvid"].as_str().unwrap().is_empty());
}
