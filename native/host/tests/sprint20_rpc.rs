use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    LivePlayCandidate, LivePlayInfo, LiveQualityOption, SearchPage, SearchUsersPage, SpaceProfile,
    SpaceVideosPage, SubtitleCue, SubtitleTracksPage, VideoDetail, VideoPart, VideoSummary,
    WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Sprint20MockSource {
    cleaned_folders: Mutex<Vec<u64>>,
    moved_calls: Mutex<Vec<(u64, u64, Vec<u64>)>>,
    copied_calls: Mutex<Vec<(u64, u64, Vec<u64>)>>,
    watch_later_cleared: Mutex<bool>,
    inject_copy_code: Mutex<Option<i64>>,
    inject_watch_later_add_code: Mutex<Option<i64>>,
}

#[async_trait]
impl SourceAdapter for Sprint20MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k20".into(),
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
            items: Vec::new(),
            page,
            total: 0,
            has_more: false,
        })
    }
    async fn detail(&self, bvid: &str) -> Result<VideoDetail, SourceError> {
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: "Detail".into(),
                creator: "UP".into(),
                duration_ms: 180_000,
                cover_url: "https://i0.hdslb.com/c.jpg".into(),
                play_count: 1000,
                aid: Some(1001),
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
                title: "P1".into(),
                duration_ms: 180_000,
                page: 1,
            }],
            aid: Some(1001),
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
            total: 0,
            page,
            page_size,
            has_more: false,
            items: Vec::new(),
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
    async fn like_comment(
        &self,
        _aid: u64,
        _rpid: u64,
        _like: bool,
    ) -> Result<(), SourceError> {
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
        Ok(vec![
            CloudFavoriteFolder {
                id: 101,
                fid: 10,
                mid: "40870994".into(),
                title: "默认收藏夹".into(),
                intro: None,
                cover_url: None,
                media_count: 10,
                attr: 0,
                is_private: false,
                is_default: true,
                fav_state: false,
                ownership: "created".into(),
                owner_name: None,
            },
            CloudFavoriteFolder {
                id: 202,
                fid: 20,
                mid: "40870994".into(),
                title: "精选音乐".into(),
                intro: None,
                cover_url: None,
                media_count: 5,
                attr: 2,
                is_private: false,
                is_default: false,
                fav_state: false,
                ownership: "created".into(),
                owner_name: None,
            },
            CloudFavoriteFolder {
                id: 303,
                fid: 30,
                mid: "99999".into(),
                title: "订阅他人夹".into(),
                intro: None,
                cover_url: None,
                media_count: 8,
                attr: 0,
                is_private: false,
                is_default: false,
                fav_state: true,
                ownership: "collected".into(),
                owner_name: Some("别人".into()),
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
            folder_id,
            title: "夹".into(),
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
            favorited: !add_folder_ids.is_empty(),
            prompt: false,
        })
    }
    async fn cloud_favorite_clean_invalid(&self, folder_id: u64) -> Result<(), SourceError> {
        self.cleaned_folders.lock().unwrap().push(folder_id);
        Ok(())
    }
    async fn cloud_favorite_move_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), SourceError> {
        self.moved_calls
            .lock()
            .unwrap()
            .push((src_folder_id, target_folder_id, aids.to_vec()));
        Ok(())
    }
    async fn cloud_favorite_copy_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), SourceError> {
        if let Some(code) = self.inject_copy_code.lock().unwrap().take() {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code,
                message: format!("injected fav error {code}"),
            }));
        }
        self.copied_calls
            .lock()
            .unwrap()
            .push((src_folder_id, target_folder_id, aids.to_vec()));
        Ok(())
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
        if let Some(code) = self.inject_watch_later_add_code.lock().unwrap().take() {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code,
                message: format!("watch later full {code}"),
            }));
        }
        Ok(())
    }
    async fn watch_later_remove(&self, _aid: u64) -> Result<(), SourceError> {
        Ok(())
    }
    async fn watch_later_clear_viewed(&self) -> Result<(), SourceError> {
        Ok(())
    }
    async fn watch_later_clear_all(&self) -> Result<(), SourceError> {
        *self.watch_later_cleared.lock().unwrap() = true;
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
    async fn live_play_info(
        &self,
        room_id: u64,
        qn: Option<u32>,
    ) -> Result<LivePlayInfo, SourceError> {
        Ok(LivePlayInfo {
            room_id,
            current_qn: qn.unwrap_or(10_000),
            accept_qn: vec![
                LiveQualityOption {
                    qn: 10_000,
                    label: "原画".into(),
                },
                LiveQualityOption {
                    qn: 400,
                    label: "蓝光".into(),
                },
            ],
            stream_kind: "hls-fmp4".into(),
            urls: vec![
                format!("https://d1--cn-gotcha204-4.bilivideo.com/live/{room_id}/1.m3u8"),
                format!("https://d1--cn-gotcha209.bilivideo.com/live/{room_id}/2.m3u8"),
                format!("https://d1--cn-gotcha04.bilivideo.com/live/{room_id}/3.m3u8"),
                format!("https://d1--cn-gotcha208b.bilivideo.com/live/{room_id}/4.m3u8"),
                format!("https://d1--cn-gotcha999.bilivideo.com/live/{room_id}/5.m3u8"),
            ],
            candidates: vec![
                LivePlayCandidate {
                    stream_kind: "hls-fmp4".into(),
                    codec: "avc".into(),
                    urls: vec![
                        format!("https://d1--cn-gotcha204-4.bilivideo.com/live/{room_id}/1.m3u8"),
                        format!("https://d1--cn-gotcha209.bilivideo.com/live/{room_id}/2.m3u8"),
                        format!("https://d1--cn-gotcha04.bilivideo.com/live/{room_id}/3.m3u8"),
                        format!("https://d1--cn-gotcha208b.bilivideo.com/live/{room_id}/4.m3u8"),
                        format!("https://d1--cn-gotcha999.bilivideo.com/live/{room_id}/5.m3u8"),
                    ],
                },
                LivePlayCandidate {
                    stream_kind: "hls-ts".into(),
                    codec: "avc".into(),
                    urls: vec![
                        format!("https://d1--cn-ts1.bilivideo.com/live/{room_id}/ts1.m3u8"),
                        format!("https://d1--cn-ts2.bilivideo.com/live/{room_id}/ts2.m3u8"),
                    ],
                },
                LivePlayCandidate {
                    stream_kind: "hls-fmp4".into(),
                    codec: "hevc".into(),
                    urls: vec![
                        format!("https://d1--cn-hevc1.bilivideo.com/live/{room_id}/hevc1.m3u8"),
                    ],
                },
                LivePlayCandidate {
                    stream_kind: "flv".into(),
                    codec: "avc".into(),
                    urls: vec![
                        format!("https://d1--cn-flv1.bilivideo.com/live/{room_id}/flv1.flv"),
                    ],
                },
            ],
        })
    }
    fn session(&self) -> Option<String> {
        Some("SESSDATA=mock; bili_jct=mock_csrf; DedeUserID=40870994".into())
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
        "requestId": "req-20",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint20_rpc_multi_format_live_lines_quality_pref_cloud_fav_organize_and_watch_later_clear() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint20MockSource::default());
    let host = make_host(dir.path(), mock.clone()).await;

    // 1. Capabilities include all Sprint 20 markers
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for expected in [
        "live-nested-hls-proxy",
        "live-multi-format-lines",
        "live-quality-pref",
        "cloud-favorites-organize",
        "watch-later-clear-all",
    ] {
        assert!(caps.contains(&expected), "missing capability {expected}");
    }

    // 2. live.playInfo registers up to 6 lines: 4 primary hls-fmp4/avc + compat hls-ts/avc + compat hls-fmp4/hevc
    let play = host
        .dispatch("live.playInfo", json!({ "roomId": 7_734_200, "qn": 10_000 }))
        .await
        .unwrap();
    let lines = play["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[0]["label"], "主线");
    assert_eq!(lines[0]["streamKind"], "hls-fmp4");
    assert_eq!(lines[0]["codec"], "avc");
    assert_eq!(lines[3]["label"], "线路 4");
    assert_eq!(lines[4]["label"], "兼容线路 5");
    assert_eq!(lines[4]["streamKind"], "hls-ts");
    assert_eq!(lines[4]["codec"], "avc");
    assert_eq!(lines[5]["label"], "兼容线路 6");
    assert_eq!(lines[5]["streamKind"], "hls-fmp4");
    assert_eq!(lines[5]["codec"], "hevc");

    let all_sids: Vec<Value> = lines.iter().map(|l| l["sourceId"].clone()).collect();
    let rel = host
        .dispatch("live.releasePlay", json!({ "sourceIds": all_sids }))
        .await
        .unwrap();
    assert_eq!(rel["released"], true);
    assert_eq!(rel["releasedCount"], 6);

    // Re-releasing confirms zero leaked proxy handles
    let rel2 = host
        .dispatch("live.releasePlay", json!({ "sourceId": play["sourceId"] }))
        .await
        .unwrap();
    assert_eq!(rel2["releasedCount"], 0);

    // 3. preferredLiveQuality defaults to 0, persists valid qn, ignores invalid qn, null resets to 0
    let snap0 = host
        .dispatch("app.getBootstrapSnapshot", json!({}))
        .await
        .unwrap();
    assert_eq!(snap0["settings"]["preferredLiveQuality"], 0);

    let updated = host
        .dispatch("settings.update", json!({ "preferredLiveQuality": 400 }))
        .await
        .unwrap();
    assert_eq!(updated["preferredLiveQuality"], 400);

    // Invalid qn ignored (keeps 400)
    let ignored = host
        .dispatch("settings.update", json!({ "preferredLiveQuality": 999 }))
        .await
        .unwrap();
    assert_eq!(ignored["preferredLiveQuality"], 400);

    // null resets back to 0
    let reset = host
        .dispatch("settings.update", json!({ "preferredLiveQuality": null }))
        .await
        .unwrap();
    assert_eq!(reset["preferredLiveQuality"], 0);

    // 4. Populate cloud_folder_meta via fav.cloud.folders so dual-side collected guard is active
    let _folders = host.dispatch("fav.cloud.folders", json!({})).await.unwrap();

    // Clean invalid on default created folder succeeds; on collected folder fails with INVALID_REQUEST
    let clean_ok = host
        .dispatch("fav.cloud.cleanInvalid", json!({ "folderId": 101 }))
        .await
        .unwrap();
    assert_eq!(clean_ok["cleaned"], true);
    assert_eq!(*mock.cleaned_folders.lock().unwrap(), vec![101]);

    let clean_collected_env = call_envelope(
        &host,
        "fav.cloud.cleanInvalid",
        json!({ "folderId": 303 }),
    )
    .await;
    assert_eq!(clean_collected_env["error"]["code"], "INVALID_REQUEST");

    // Move & copy resources between created folders succeed; collected target fails
    let mv_ok = host
        .dispatch(
            "fav.cloud.moveResources",
            json!({ "srcFolderId": 101, "targetFolderId": 202, "aids": [111, 222, 111] }),
        )
        .await
        .unwrap();
    assert_eq!(mv_ok["moved"], true);
    assert_eq!(
        *mock.moved_calls.lock().unwrap(),
        vec![(101, 202, vec![111, 222])]
    );

    let cp_ok = host
        .dispatch(
            "fav.cloud.copyResources",
            json!({ "srcFolderId": 101, "targetFolderId": 202, "aids": [333] }),
        )
        .await
        .unwrap();
    assert_eq!(cp_ok["copied"], true);
    assert_eq!(*mock.copied_calls.lock().unwrap(), vec![(101, 202, vec![333])]);

    let mv_collected_env = call_envelope(
        &host,
        "fav.cloud.moveResources",
        json!({ "srcFolderId": 101, "targetFolderId": 303, "aids": [111] }),
    )
    .await;
    assert_eq!(mv_collected_env["error"]["code"], "INVALID_REQUEST");

    // Structured error_dto mappings: 11201 -> FAV_ALREADY_EXISTS, 11202 -> FAV_LIMIT_EXCEEDED, 90001 -> WATCH_LATER_FULL
    *mock.inject_copy_code.lock().unwrap() = Some(11201);
    let env_11201 = call_envelope(
        &host,
        "fav.cloud.copyResources",
        json!({ "srcFolderId": 101, "targetFolderId": 202, "aids": [333] }),
    )
    .await;
    assert_eq!(env_11201["error"]["code"], "FAV_ALREADY_EXISTS");

    *mock.inject_copy_code.lock().unwrap() = Some(11202);
    let env_11202 = call_envelope(
        &host,
        "fav.cloud.copyResources",
        json!({ "srcFolderId": 101, "targetFolderId": 202, "aids": [333] }),
    )
    .await;
    assert_eq!(env_11202["error"]["code"], "FAV_LIMIT_EXCEEDED");

    *mock.inject_watch_later_add_code.lock().unwrap() = Some(90001);
    let env_90001 = call_envelope(&host, "watchLater.add", json!({ "aid": 1001 })).await;
    assert_eq!(env_90001["error"]["code"], "WATCH_LATER_FULL");

    // 5. watchLater.clearAll clears watch later
    let cleared = host
        .dispatch("watchLater.clearAll", json!({}))
        .await
        .unwrap();
    assert_eq!(cleared["cleared"], true);
    assert!(*mock.watch_later_cleared.lock().unwrap());
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint20_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig { platform: "desktop".into(), data_dir: dir.path().to_path_buf(), source_mode: Some("fixture".into()) }).await.unwrap();

    // Room 7734200 exposes 6 multi-format lines (4 hls-fmp4/avc + hls-ts/avc + hls-fmp4/hevc)
    let play = host
        .dispatch("live.playInfo", json!({ "roomId": 7_734_200 }))
        .await
        .unwrap();
    let lines = play["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 6);
    assert_eq!(lines[4]["streamKind"], "hls-ts");
    assert_eq!(lines[5]["codec"], "hevc");
    let rel = host
        .dispatch("live.releasePlay", json!({ "sourceId": play["sourceId"] }))
        .await
        .unwrap();
    assert_eq!(rel["releasedCount"], 6);

    // Cloud fav organize + watchLater.clearAll
    assert_eq!(
        host.dispatch("fav.cloud.cleanInvalid", json!({ "folderId": 3_709_891_227u64 }))
            .await
            .unwrap()["cleaned"],
        true
    );
    assert_eq!(
        host.dispatch(
            "fav.cloud.moveResources",
            json!({ "srcFolderId": 3_709_891_227u64, "targetFolderId": 3_709_891_228u64, "aids": [100_001] })
        )
        .await
        .unwrap()["moved"],
        true
    );
    assert_eq!(
        host.dispatch(
            "fav.cloud.copyResources",
            json!({ "srcFolderId": 3_709_891_227u64, "targetFolderId": 3_709_891_228u64, "aids": [100_002] })
        )
        .await
        .unwrap()["copied"],
        true
    );
    assert_eq!(
        host.dispatch("watchLater.clearAll", json!({}))
            .await
            .unwrap()["cleared"],
        true
    );
    let wl = host.dispatch("watchLater.list", json!({})).await.unwrap();
    assert_eq!(wl["total"], 0);
}
