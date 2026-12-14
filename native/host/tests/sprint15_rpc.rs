use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudHistoryPage,
    CommentItem, CommentRepliesPage, CommentsPage, DanmakuItem, DanmakuSendRequest,
    DanmakuSendResult, FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult,
    PgcMeta, SearchPage, SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue,
    SubtitleTracksPage, VideoDetail, VideoPart, VideoRelation, VideoSeason, VideoSeasonEpisode,
    VideoSeasonSection, VideoStats, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::{BilibiliError, QrLogin};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, PlaybackSources, SourceAdapter, SourceError,
    SourceUser,
};
use serde_json::{Value, json};

struct Sprint15MockSource {
    pgc_following: Mutex<HashSet<u64>>,
    folders: Mutex<Vec<CloudFavoriteFolder>>,
    next_id: Mutex<u64>,
    last_ep_id: Mutex<Option<u64>>,
}

impl Sprint15MockSource {
    fn new() -> Self {
        Self {
            pgc_following: Mutex::new(HashSet::new()),
            folders: Mutex::new(vec![
                CloudFavoriteFolder {
                    id: 1001,
                    fid: 10,
                    mid: "10001".into(),
                    title: "默认收藏夹".into(),
                    intro: Some("常用歌单".into()),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/s15.jpg".into()),
                    media_count: 5,
                    attr: 0,
                    is_private: false,
                    is_default: true,
                    fav_state: false,
                    ownership: "created".into(),
                    owner_name: None,
                },
                CloudFavoriteFolder {
                    id: 1002,
                    fid: 11,
                    mid: "10001".into(),
                    title: "自建非默认夹".into(),
                    intro: Some("可编辑可删除".into()),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/s15.jpg".into()),
                    media_count: 2,
                    attr: 3,
                    is_private: true,
                    is_default: false,
                    fav_state: false,
                    ownership: "created".into(),
                    owner_name: None,
                },
                CloudFavoriteFolder {
                    id: 2001,
                    fid: 20,
                    mid: "88888".into(),
                    title: "订阅的公开歌单".into(),
                    intro: Some("只读订阅夹".into()),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/s15.jpg".into()),
                    media_count: 18,
                    attr: 0,
                    is_private: false,
                    is_default: false,
                    fav_state: false,
                    ownership: "collected".into(),
                    owner_name: Some("乐评人".into()),
                },
            ]),
            next_id: Mutex::new(3001),
            last_ep_id: Mutex::new(None),
        }
    }
}

#[async_trait]
impl SourceAdapter for Sprint15MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k15".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Waiting)
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(Some(SourceUser {
            id: "10001".into(),
            name: "测试用户".into(),
            avatar_url: "https://i0.hdslb.com/bfs/face/s15.jpg".into(),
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

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        let following = self.pgc_following.lock().unwrap().contains(&24439);
        if video_id == "ep216794" || video_id == "ss24439" || video_id == "BV16s411j727" {
            return Ok(VideoDetail {
                summary: VideoSummary {
                    bvid: if video_id == "BV16s411j727" {
                        "BV16s411j727".into()
                    } else {
                        "BV16s411j727".into()
                    },
                    title: "《人生一串》第1集 无肉不欢".into(),
                    creator: "哔哩哔哩纪录片".into(),
                    duration_ms: 1_869_000,
                    play_count: 142_000_000,
                    cover_url: "https://i0.hdslb.com/bfs/archive/doc.jpg".into(),
                    aid: Some(25_241_484),
                    author_id: Some("7584632".into()),
                    author_avatar: Some("https://i0.hdslb.com/bfs/face/doc.jpg".into()),
                    danmaku_count: Some(580_000),
                    pubdate: Some(1_529_492_400),
                    rcmd_reason: None,
                    editorial_note: None,
                },
                description: "纪录片简介".into(),
                parts: vec![VideoPart {
                    cid: 44_308_001,
                    page: 1,
                    title: "第1集 无肉不欢".into(),
                    duration_ms: 1_869_000,
                }],
                aid: Some(25_241_484),
                author_id: Some("7584632".into()),
                author_avatar: Some("https://i0.hdslb.com/bfs/face/doc.jpg".into()),
                pubdate: Some(1_529_492_400),
                stats: Some(VideoStats {
                    view: 142_000_000,
                    like: 2_300_000,
                    coin: 850_000,
                    favorite: 4_100_000,
                    reply: 98_000,
                    danmaku: 580_000,
                    share: 310_000,
                }),
                relation: Some(VideoRelation {
                    liked: false,
                    coined: 0,
                    favorited: false,
                    following,
                }),
                season: Some(VideoSeason {
                    season_id: 24_439,
                    title: "人生一串".into(),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/doc.jpg".into()),
                    ep_count: 2,
                    sections: vec![VideoSeasonSection {
                        section_id: 0,
                        title: "正片".into(),
                        episodes: vec![VideoSeasonEpisode {
                            ep_id: 216_794,
                            aid: 25_241_484,
                            bvid: "BV16s411j727".into(),
                            cid: 44_308_001,
                            title: "第1集 无肉不欢".into(),
                            duration_ms: 1_869_000,
                            cover_url: "https://i0.hdslb.com/bfs/archive/doc.jpg".into(),
                            badge: Some("限免".into()),
                            is_pgc: true,
                        }],
                    }],
                }),
                pgc: Some(PgcMeta {
                    season_id: 24_439,
                    ep_id: 216_794,
                    media_id: 102_392,
                    season_type: 3,
                    season_title: "人生一串".into(),
                    ep_title: "第1集 无肉不欢".into(),
                    badge: None,
                    publish_status: "已完结, 全6集".into(),
                    rating_score: Some("9.8".into()),
                    following,
                    is_preview: false,
                    can_interact: true,
                    last_ep_id: None,
                    last_time_ms: None,
                    last_finished: false,
                    follow_status: None,
                    seasons: Vec::new(),
                }),
                staff: Vec::new(),
            });
        }
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: video_id.into(),
                title: "普通视频".into(),
                creator: "UP".into(),
                duration_ms: 120_000,
                play_count: 1000,
                cover_url: "https://i0.hdslb.com/bfs/archive/s15.jpg".into(),
                aid: Some(150001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(10),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 150001,
                page: 1,
                title: "P1".into(),
                duration_ms: 120_000,
            }],
            aid: Some(150001),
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
            url: "https://upos-sz-mirrorcos.bilivideo.com/s15.m4s".into(),
            backup_urls: Vec::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            referer: None,
            bytes: Some(vec![1, 2, 3, 4]),
            quality,
        })
    }

    async fn playback_sources_for_request(
        &self,
        video_id: &str,
        _part_id: &str,
        quality: u32,
        _audio_quality: Option<u32>,
        _allow_flac: bool,
        _allow_hevc: bool,
        ep_id: Option<u64>,
    ) -> Result<PlaybackSources, SourceError> {
        *self.last_ep_id.lock().unwrap() = ep_id;
        if video_id == "BV1CHEESE001" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "PLAYBACK_CHEESE_UNSUPPORTED: B 站课堂内容暂不支持站内播放".into(),
            }));
        }
        let is_preview = video_id == "ep199612" || ep_id == Some(199_612);
        let referer = ep_id.map(|ep| format!("https://www.bilibili.com/bangumi/play/ep{ep}"));
        Ok(PlaybackSources {
            video: PlayableStream {
                url: "https://upos-sz-mirrorcos.bilivideo.com/pgc-v.m4s".into(),
                backup_urls: Vec::new(),
                content_type: "video/mp4".into(),
                cookie_header: None,
                referer: referer.clone(),
                bytes: None,
                quality,
            },
            audio: Some(PlayableStream {
                url: "https://upos-sz-mirrorcos.bilivideo.com/pgc-a.m4s".into(),
                backup_urls: Vec::new(),
                content_type: "audio/mp4".into(),
                cookie_header: None,
                referer,
                bytes: None,
                quality: 30280,
            }),
            selection: miaobb_contracts::generated::MediaQualitySelection {
                video_quality: quality,
                audio_quality: 30280,
                video_qualities: vec![quality],
                audio_qualities: vec![30280],
            },
            stream_info: None,
            is_preview,
        })
    }

    async fn pgc_follow(&self, season_id: u64, follow: bool) -> Result<bool, SourceError> {
        let mut set = self.pgc_following.lock().unwrap();
        if follow {
            set.insert(season_id);
        } else {
            set.remove(&season_id);
        }
        Ok(follow)
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        _observer: Option<DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        Ok(vec![0, 1, 2])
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

    async fn related_videos(&self, _bvid: &str) -> Result<Vec<VideoSummary>, SourceError> {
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
        _mid: &str,
        page: u32,
        page_size: u32,
        _order: &str,
        _keyword: Option<&str>,
    ) -> Result<SpaceVideosPage, SourceError> {
        Ok(SpaceVideosPage {
            mid: _mid.into(),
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
        rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, SourceError> {
        let is_picker = rid.filter(|&v| v > 0).is_some();
        Ok(self
            .folders
            .lock()
            .unwrap()
            .iter()
            .filter(|f| !is_picker || f.ownership == "created")
            .cloned()
            .collect())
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

    async fn cloud_favorite_create(
        &self,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        let mut next = self.next_id.lock().unwrap();
        let id = *next;
        *next += 1;
        let folder = CloudFavoriteFolder {
            id,
            fid: id / 100,
            mid: "10001".into(),
            title: title.trim().to_owned(),
            intro: intro.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
            cover_url: Some("https://i0.hdslb.com/bfs/archive/s15.jpg".into()),
            media_count: 0,
            attr: if is_private { 3 } else { 2 },
            is_private,
            is_default: false,
            fav_state: false,
            ownership: "created".into(),
            owner_name: None,
        };
        self.folders.lock().unwrap().push(folder.clone());
        Ok(folder)
    }

    async fn cloud_favorite_edit(
        &self,
        folder_id: u64,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        let mut folders = self.folders.lock().unwrap();
        let folder = folders
            .iter_mut()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| {
                SourceError::Bilibili(BilibiliError::Api {
                    code: -404,
                    message: "not found".into(),
                })
            })?;
        folder.title = title.trim().to_owned();
        folder.intro = intro.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        folder.is_private = is_private;
        Ok(folder.clone())
    }

    async fn cloud_favorite_delete(&self, folder_id: u64) -> Result<(), SourceError> {
        self.folders.lock().unwrap().retain(|f| f.id != folder_id);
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

    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
        Ok(())
    }

    fn session(&self) -> Option<String> {
        Some("SESSDATA=mock; bili_jct=mock_csrf".into())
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
        "requestId": "req-15",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint15_pgc_detail_resolve_preview_follow_and_cheese_error() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint15MockSource::new());
    let host = make_host(dir.path(), mock.clone()).await;

    // Handshake advertises Sprint 15 capabilities
    let handshake = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps = handshake["capabilities"].as_array().unwrap();
    for cap in ["pgc-playback", "cloud-favorites-crud", "player-gestures"] {
        assert!(caps.iter().any(|c| c.as_str() == Some(cap)), "missing capability {cap}");
    }

    // 1. PGC detail includes pgc metadata + episode badge/isPgc
    let detail = host
        .dispatch("video.getDetail", json!({ "videoId": "BV16s411j727" }))
        .await
        .unwrap();
    assert_eq!(detail["id"], "BV16s411j727");
    assert_eq!(detail["pgc"]["seasonId"], 24_439);
    assert_eq!(detail["pgc"]["epId"], 216_794);
    assert_eq!(detail["pgc"]["ratingScore"], "9.8");
    assert_eq!(detail["pgc"]["following"], false);
    assert_eq!(detail["season"]["sections"][0]["episodes"][0]["isPgc"], true);
    assert_eq!(detail["season"]["sections"][0]["episodes"][0]["badge"], "限免");

    // 2. media.resolve passes epId and returns isPreview
    let resolved = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "ep216794", "partId": "44308001", "quality": 80, "epId": 216794 }),
        )
        .await
        .unwrap();
    assert_eq!(*mock.last_ep_id.lock().unwrap(), Some(216_794));
    assert_eq!(resolved["isPreview"], false);

    let vip_resolved = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "ep199612", "partId": "150001", "quality": 80, "epId": 199612 }),
        )
        .await
        .unwrap();
    assert_eq!(vip_resolved["isPreview"], true);

    // 3. pgc.follow toggles following state and updates cached detail
    let followed = host
        .dispatch("pgc.follow", json!({ "seasonId": 24439, "follow": true }))
        .await
        .unwrap();
    assert_eq!(followed["seasonId"], 24_439);
    assert_eq!(followed["following"], true);
    let detail_after = host
        .dispatch("video.getDetail", json!({ "videoId": "ep216794" }))
        .await
        .unwrap();
    assert_eq!(detail_after["pgc"]["following"], true);

    // 4. Cheese video maps to dedicated PLAYBACK_CHEESE_UNSUPPORTED error code
    let cheese_env = call_envelope(
        &host,
        "media.resolve",
        json!({ "videoId": "BV1CHEESE001", "partId": "150001", "quality": 80 }),
    )
    .await;
    assert_eq!(cheese_env["error"]["code"], "PLAYBACK_CHEESE_UNSUPPORTED");
    assert_eq!(cheese_env["error"]["category"], "playback");
}

#[tokio::test]
async fn sprint15_cloud_favorites_crud_and_dual_side_guards() {
    let dir = tempfile::tempdir().unwrap();
    let mock = Arc::new(Sprint15MockSource::new());
    let host = make_host(dir.path(), mock).await;

    // 1. Library list returns created + collected folders (and caches cloud_folder_meta!)
    let list = host
        .dispatch("cloudFavorites.folders", json!({}))
        .await
        .unwrap();
    let folders = list["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 3);
    assert_eq!(folders[0]["ownership"], "created");
    assert_eq!(folders[0]["isDefault"], true);
    assert_eq!(folders[2]["ownership"], "collected");
    assert_eq!(folders[2]["ownerName"], "乐评人");

    // 2. Picker list (rid provided) returns strictly created folders only
    let picker = host
        .dispatch("cloudFavorites.folders", json!({ "aid": 25241484 }))
        .await
        .unwrap();
    let picker_folders = picker["folders"].as_array().unwrap();
    assert_eq!(picker_folders.len(), 2);
    assert!(picker_folders.iter().all(|f| f["ownership"] == "created"));

    // 3. Guard: CANNOT edit collected folder (caught by cached cloud_folder_meta even without payload ownership!)
    let edit_collected = call_envelope(
        &host,
        "cloudFavorites.edit",
        json!({ "folderId": 2001, "title": "尝试修改", "isPrivate": false }),
    )
    .await;
    assert_eq!(edit_collected["error"]["code"], "INVALID_REQUEST");
    assert!(edit_collected["error"]["message"].as_str().unwrap().contains("只读浏览"));

    // 4. Guard: CANNOT delete collected folder
    let del_collected = call_envelope(
        &host,
        "cloudFavorites.delete",
        json!({ "folderId": 2001 }),
    )
    .await;
    assert_eq!(del_collected["error"]["code"], "INVALID_REQUEST");
    assert!(del_collected["error"]["message"].as_str().unwrap().contains("只读浏览"));

    // 5. Guard: CANNOT delete default folder (both via cache and via explicit flag)
    let del_default = call_envelope(
        &host,
        "cloudFavorites.delete",
        json!({ "folderId": 1001 }),
    )
    .await;
    assert_eq!(del_default["error"]["code"], "INVALID_REQUEST");
    assert!(del_default["error"]["message"].as_str().unwrap().contains("默认收藏夹不可删除"));

    // 6. Guard: Title length 1..=20 and intro 0..=200 enforced
    let bad_title = call_envelope(
        &host,
        "cloudFavorites.create",
        json!({ "title": "   ", "intro": "" }),
    )
    .await;
    assert_eq!(bad_title["error"]["code"], "INVALID_REQUEST");
    let long_title = call_envelope(
        &host,
        "cloudFavorites.create",
        json!({ "title": "一二三四五六七八九十一二三四五六七八九十一" }),
    )
    .await;
    assert_eq!(long_title["error"]["code"], "INVALID_REQUEST");

    // 7. Create -> Edit -> Delete created folder succeeds
    let created = host
        .dispatch(
            "cloudFavorites.create",
            json!({ "title": "摇滚现场", "intro": "精选Live", "isPrivate": true }),
        )
        .await
        .unwrap();
    let new_id = created["folder"]["id"].as_u64().unwrap();
    assert_eq!(created["folder"]["title"], "摇滚现场");
    assert_eq!(created["folder"]["isPrivate"], true);
    assert_eq!(created["folder"]["ownership"], "created");

    let edited = host
        .dispatch(
            "cloudFavorites.edit",
            json!({ "folderId": new_id, "title": "摇滚精选", "intro": "公开歌单", "isPrivate": false }),
        )
        .await
        .unwrap();
    assert_eq!(edited["folder"]["title"], "摇滚精选");
    assert_eq!(edited["folder"]["isPrivate"], false);

    let deleted = host
        .dispatch("cloudFavorites.delete", json!({ "folderId": new_id }))
        .await
        .unwrap();
    assert_eq!(deleted["deleted"], true);
    assert_eq!(deleted["folderId"], new_id);
}

#[tokio::test]
async fn sprint15_enable_player_gestures_defaults_true_and_persists_in_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    {
        let host = make_host(dir.path(), Arc::new(Sprint15MockSource::new())).await;
        let boot = host.dispatch("app.getBootstrapSnapshot", json!({})).await.unwrap();
        assert_eq!(boot["settings"]["enablePlayerGestures"], true);

        let updated = host
            .dispatch("settings.update", json!({ "enablePlayerGestures": false }))
            .await
            .unwrap();
        assert_eq!(updated["enablePlayerGestures"], false);
    }
    // Re-open host on same SQLite DB -> setting persists!
    {
        let host = make_host(dir.path(), Arc::new(Sprint15MockSource::new())).await;
        let boot = host.dispatch("app.getBootstrapSnapshot", json!({})).await.unwrap();
        assert_eq!(boot["settings"]["enablePlayerGestures"], false);

        let restored = host
            .dispatch("settings.update", json!({ "enablePlayerGestures": true }))
            .await
            .unwrap();
        assert_eq!(restored["enablePlayerGestures"], true);
    }
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint15_fixture_source_parity_for_pgc_and_cloud_favorites_crud() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // Fixture PGC documentary & VIP preview & old anime
    let doc = host
        .dispatch("video.getDetail", json!({ "videoId": "ep216794" }))
        .await
        .unwrap();
    assert_eq!(doc["pgc"]["seasonId"], 24_439);
    assert_eq!(doc["pgc"]["epId"], 216_794);
    assert_eq!(doc["durationMs"], 1_869_000);

    let old_anime = host
        .dispatch("video.getDetail", json!({ "videoId": "ep999001" }))
        .await
        .unwrap();
    assert!(old_anime["aid"].is_null());
    assert_eq!(old_anime["pgc"]["canInteract"], false);

    let vip_play = host
        .dispatch(
            "media.resolve",
            json!({ "videoId": "ep199612", "partId": "40199612", "quality": 80, "epId": 199612 }),
        )
        .await
        .unwrap();
    assert_eq!(vip_play["isPreview"], true);

    // Fixture cloud folders: created + collected + CRUD
    let folders = host
        .dispatch("cloudFavorites.folders", json!({}))
        .await
        .unwrap();
    let arr = folders["folders"].as_array().unwrap();
    assert!(arr.iter().any(|f| f["ownership"] == "created"));
    assert!(arr.iter().any(|f| f["ownership"] == "collected"));

    let created = host
        .dispatch(
            "cloudFavorites.create",
            json!({ "title": "Fixture歌单", "intro": "测试", "isPrivate": false }),
        )
        .await
        .unwrap();
    let id = created["folder"]["id"].as_u64().unwrap();
    let del = host
        .dispatch("cloudFavorites.delete", json!({ "folderId": id }))
        .await
        .unwrap();
    assert_eq!(del["deleted"], true);
}
