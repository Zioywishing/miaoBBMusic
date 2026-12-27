use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    PgcFollowItem, PgcFollowPage, PgcMeta, RelationTag, SearchPage, SearchUsersPage, SpaceProfile,
    SpaceRelationUser, SpaceRelationsPage, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoCloudProgress, VideoDetail, VideoPart, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Sprint21MockSource {
    inject_tag_err: Mutex<Option<i64>>,
    status_updates: Mutex<Vec<(u64, u8)>>,
    set_tags_calls: Mutex<Vec<(String, Vec<i64>)>>,
}

#[async_trait]
impl SourceAdapter for Sprint21MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k21".into(),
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
        let is_pgc = bvid.starts_with("ep");
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: if is_pgc { "人生一串" } else { "多P测试" }.into(),
                creator: "UP".into(),
                duration_ms: 300_000,
                cover_url: "https://i0.hdslb.com/c.jpg".into(),
                play_count: 1000,
                aid: Some(2100),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(10),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![
                VideoPart {
                    cid: 21001,
                    title: "P1".into(),
                    duration_ms: 180_000,
                    page: 1,
                },
                VideoPart {
                    cid: 21002,
                    title: "P2".into(),
                    duration_ms: 120_000,
                    page: 2,
                },
            ],
            aid: Some(2100),
            author_id: Some("10001".into()),
            author_avatar: None,
            pubdate: Some(1_700_000_000),
            stats: None,
            relation: None,
            season: None,
            pgc: is_pgc.then(|| PgcMeta {
                season_id: 24_439,
                ep_id: 216_794,
                media_id: 102_392,
                season_type: 3,
                season_title: "人生一串".into(),
                ep_title: "第1集".into(),
                badge: None,
                publish_status: "全6集".into(),
                rating_score: Some("9.8".into()),
                following: true,
                is_preview: false,
                can_interact: true,
                last_ep_id: Some(216_794),
                last_time_ms: Some(125_000),
                last_finished: false,
                follow_status: Some(2),
                seasons: Vec::new(),
            }),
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
    async fn video_cloud_progress(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<Option<VideoCloudProgress>, SourceError> {
        Ok(Some(VideoCloudProgress {
            position_ms: 95_000,
            cid: Some(if cid == 21001 { 21002 } else { cid }),
            finished: false,
        }))
    }
    async fn pgc_follow_list_filtered(
        &self,
        _vmid: &str,
        follow_type: u8,
        follow_status: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        let all = vec![
            PgcFollowItem {
                season_id: 23_850,
                media_id: 100_850,
                title: "在看番".into(),
                cover_url: "https://i0.hdslb.com/a.jpg".into(),
                season_type: 1,
                season_type_name: "番剧".into(),
                areas: vec!["日本".into()],
                badge: None,
                is_finish: true,
                total_count: 12,
                index_show: "全12话".into(),
                progress: "第3话".into(),
                first_ep_id: Some(199_612),
                follow_status: 2,
            },
            PgcFollowItem {
                season_id: 99_900,
                media_id: 99_900,
                title: "看过番".into(),
                cover_url: "https://i0.hdslb.com/b.jpg".into(),
                season_type: 1,
                season_type_name: "番剧".into(),
                areas: vec!["日本".into()],
                badge: None,
                is_finish: true,
                total_count: 24,
                index_show: "全24话".into(),
                progress: "已看完".into(),
                first_ep_id: Some(999_001),
                follow_status: 3,
            },
        ];
        let items: Vec<_> = all
            .into_iter()
            .filter(|i| follow_status == 0 || i.follow_status == follow_status)
            .collect();
        let total = items.len() as u64;
        Ok(PgcFollowPage {
            follow_type,
            follow_status,
            items,
            page,
            page_size,
            total,
            has_more: false,
        })
    }
    async fn pgc_follow_status_update(
        &self,
        season_id: u64,
        status: u8,
    ) -> Result<u8, SourceError> {
        self.status_updates.lock().unwrap().push((season_id, status));
        Ok(status)
    }
    async fn relation_tags(&self) -> Result<Vec<RelationTag>, SourceError> {
        Ok(vec![
            RelationTag {
                tag_id: -10,
                name: "特别关注".into(),
                count: 1,
                tip: String::new(),
                is_special: true,
                is_default: false,
            },
            RelationTag {
                tag_id: 0,
                name: "默认分组".into(),
                count: 5,
                tip: String::new(),
                is_special: false,
                is_default: true,
            },
            RelationTag {
                tag_id: 501,
                name: "乐队现场".into(),
                count: 2,
                tip: String::new(),
                is_special: false,
                is_default: false,
            },
        ])
    }
    async fn relation_tag_members(
        &self,
        tag_id: i64,
        page: u32,
        _page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        let items = if tag_id == -10 {
            vec![SpaceRelationUser {
                mid: "10001".into(),
                name: "特别关注UP".into(),
                avatar_url: "https://i0.hdslb.com/u1.jpg".into(),
                sign: "Live".into(),
                following: true,
                mutual: true,
                mtime: 1_700_000_000,
            }]
        } else {
            Vec::new()
        };
        let total = items.len() as u64;
        Ok(SpaceRelationsPage {
            items,
            page,
            total,
            has_more: false,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }
    async fn relation_user_tags(&self, _fid: &str) -> Result<Vec<i64>, SourceError> {
        Ok(vec![-10, 501])
    }
    async fn relation_set_user_tags(
        &self,
        fid: &str,
        tag_ids: &[i64],
    ) -> Result<Vec<i64>, SourceError> {
        let normalized = if tag_ids.is_empty() {
            vec![0]
        } else {
            tag_ids.to_vec()
        };
        self.set_tags_calls
            .lock()
            .unwrap()
            .push((fid.to_owned(), normalized.clone()));
        Ok(normalized)
    }
    async fn relation_create_tag(&self, name: &str) -> Result<RelationTag, SourceError> {
        if let Some(code) = self.inject_tag_err.lock().unwrap().take() {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code,
                message: format!("tag err {code}"),
            }));
        }
        Ok(RelationTag {
            tag_id: 777,
            name: name.into(),
            count: 0,
            tip: String::new(),
            is_special: false,
            is_default: false,
        })
    }
    async fn relation_rename_tag(&self, _tag_id: i64, _name: &str) -> Result<(), SourceError> {
        if let Some(code) = self.inject_tag_err.lock().unwrap().take() {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code,
                message: format!("tag err {code}"),
            }));
        }
        Ok(())
    }
    async fn relation_delete_tag(&self, _tag_id: i64) -> Result<(), SourceError> {
        Ok(())
    }
    fn session(&self) -> Option<String> {
        Some("SESSDATA=s21; bili_jct=csrf21; DedeUserID=40870994".into())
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
        "requestId": "req-21",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint21_rpc_cloud_progress_pgc_follow_status_and_relation_tags_guards() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint21MockSource::default());
    let host = make_host(dir.path(), mock.clone()).await;

    // 1. Capabilities include Sprint 21 markers
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for expected in ["cloud-video-progress", "pgc-follow-status", "relation-tags"] {
        assert!(caps.contains(&expected), "missing capability {expected}");
    }

    // 2. Pillar 1: video.cloudProgress resolves cid from cached detail when omitted & returns cross-part cid
    let _detail = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1S21MULTI" }))
        .await
        .unwrap();
    let cp = host
        .dispatch("video.cloudProgress", json!({ "videoId": "BV1S21MULTI" }))
        .await
        .unwrap();
    assert_eq!(cp["progress"]["positionMs"], 95_000);
    assert_eq!(cp["progress"]["cid"], 21002);
    assert_eq!(cp["progress"]["finished"], false);

    // PGC detail includes lastEpId, lastTimeMs, lastFinished, followStatus
    let pgc_detail = host
        .dispatch("video.getDetail", json!({ "videoId": "ep216794" }))
        .await
        .unwrap();
    assert_eq!(pgc_detail["pgc"]["lastEpId"], 216_794);
    assert_eq!(pgc_detail["pgc"]["lastTimeMs"], 125_000);
    assert_eq!(pgc_detail["pgc"]["lastFinished"], false);
    assert_eq!(pgc_detail["pgc"]["followStatus"], 2);

    // 3. Pillar 2: pgc.followList supports followStatus filter & pgc.followStatusUpdate updates status
    let list_all = host
        .dispatch("pgc.followList", json!({ "followType": 1, "followStatus": 0 }))
        .await
        .unwrap();
    assert_eq!(list_all["followStatus"], 0);
    assert_eq!(list_all["items"].as_array().unwrap().len(), 2);

    let list_done = host
        .dispatch("pgc.followList", json!({ "followType": 1, "followStatus": 3 }))
        .await
        .unwrap();
    assert_eq!(list_done["followStatus"], 3);
    assert_eq!(list_done["items"].as_array().unwrap().len(), 1);
    assert_eq!(list_done["items"][0]["followStatus"], 3);

    let upd = host
        .dispatch(
            "pgc.followStatusUpdate",
            json!({ "seasonId": 24_439, "status": 3 }),
        )
        .await
        .unwrap();
    assert_eq!(upd["seasonId"], 24_439);
    assert_eq!(upd["status"], 3);

    // Alias pgc.updateFollowStatus works identically
    let upd2 = host
        .dispatch(
            "pgc.updateFollowStatus",
            json!({ "seasonId": 24_439, "status": 1 }),
        )
        .await
        .unwrap();
    assert_eq!(upd2["status"], 1);
    assert_eq!(*mock.status_updates.lock().unwrap(), vec![(24_439, 3), (24_439, 1)]);

    // 4. Pillar 3: relation.* full CRUD + negative tagId (-10) + system tag hard guard + error_dto 22101..=22106
    let tags = host.dispatch("relation.tags", json!({})).await.unwrap();
    assert_eq!(tags["items"].as_array().unwrap().len(), 3);
    assert_eq!(tags["items"][0]["tagId"], -10);
    assert_eq!(tags["items"][0]["isSpecial"], true);

    let members = host
        .dispatch("relation.tagMembers", json!({ "tagId": -10, "page": 1, "pageSize": 20 }))
        .await
        .unwrap();
    assert_eq!(members["items"].as_array().unwrap().len(), 1);
    assert!(members["items"][0]["avatarUrl"]
        .as_str()
        .unwrap()
        .starts_with("http://127.0.0.1"));

    let utags = host
        .dispatch("relation.userTags", json!({ "fid": "10001" }))
        .await
        .unwrap();
    assert_eq!(utags["tagIds"], json!([-10, 501]));

    let set_res = host
        .dispatch("relation.setUserTags", json!({ "fid": "10001", "tagIds": [-10] }))
        .await
        .unwrap();
    assert_eq!(set_res["tagIds"], json!([-10]));

    let created = host
        .dispatch("relation.createTag", json!({ "name": "古典精选" }))
        .await
        .unwrap();
    assert_eq!(created["tagId"], 777);

    assert_eq!(
        host.dispatch("relation.renameTag", json!({ "tagId": 777, "name": "重命名" }))
            .await
            .unwrap()["updated"],
        true
    );
    assert_eq!(
        host.dispatch("relation.deleteTag", json!({ "tagId": 777 }))
            .await
            .unwrap()["deleted"],
        true
    );

    // Hard guard: system tags (-10, 0) cannot be renamed or deleted
    for bad_id in [-10, 0] {
        let ren_env = call_envelope(
            &host,
            "relation.renameTag",
            json!({ "tagId": bad_id, "name": "非法修改" }),
        )
        .await;
        assert_eq!(ren_env["error"]["code"], "INVALID_REQUEST");
        let del_env = call_envelope(&host, "relation.deleteTag", json!({ "tagId": bad_id })).await;
        assert_eq!(del_env["error"]["code"], "INVALID_REQUEST");
    }

    // Structured error_dto mappings for 22101..=22106
    for (code, expected) in [
        (22101, "RELATION_TAG_NOT_FOUND"),
        (22102, "RELATION_TAG_DUPLICATE"),
        (22103, "RELATION_TAG_LIMIT_EXCEEDED"),
        (22104, "RELATION_TAG_INVALID_NAME"),
        (22106, "RELATION_TAG_DUPLICATE"),
    ] {
        *mock.inject_tag_err.lock().unwrap() = Some(code);
        let env = call_envelope(&host, "relation.createTag", json!({ "name": "测试组" })).await;
        assert_eq!(env["error"]["code"], expected, "code {code}");
    }
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint21_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    let cp = host
        .dispatch("video.cloudProgress", json!({ "videoId": "BV1FIXTURE001", "cid": 1000 }))
        .await
        .unwrap();
    assert_eq!(cp["progress"]["positionMs"], 88_000);

    let list2 = host
        .dispatch("pgc.followList", json!({ "followType": 1, "followStatus": 2 }))
        .await
        .unwrap();
    assert_eq!(list2["items"].as_array().unwrap().len(), 1);
    assert_eq!(list2["items"][0]["seasonId"], 23_850);

    let upd = host
        .dispatch("pgc.followStatusUpdate", json!({ "seasonId": 23_850, "status": 1 }))
        .await
        .unwrap();
    assert_eq!(upd["status"], 1);
    let list1 = host
        .dispatch("pgc.followList", json!({ "followType": 1, "followStatus": 1 }))
        .await
        .unwrap();
    assert_eq!(list1["items"].as_array().unwrap().len(), 1);

    let tags = host.dispatch("relation.tags", json!({})).await.unwrap();
    assert_eq!(tags["items"].as_array().unwrap().len(), 3);
    let special_members = host
        .dispatch("relation.tagMembers", json!({ "tagId": -10 }))
        .await
        .unwrap();
    assert_eq!(special_members["items"].as_array().unwrap().len(), 1);

    let created = host
        .dispatch("relation.createTag", json!({ "name": "新分组" }))
        .await
        .unwrap();
    let new_id = created["tagId"].as_i64().unwrap();
    assert!(new_id > 0);
    assert_eq!(
        host.dispatch("relation.renameTag", json!({ "tagId": new_id, "name": "改名分组" }))
            .await
            .unwrap()["updated"],
        true
    );
    assert_eq!(
        host.dispatch("relation.deleteTag", json!({ "tagId": new_id }))
            .await
            .unwrap()["deleted"],
        true
    );
}
