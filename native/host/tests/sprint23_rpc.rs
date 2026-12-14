use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    AiSummaryOutline, AiSummaryPartOutline, CloudFavoriteDealResult, CloudFavoriteFolder,
    CloudFavoriteResourcesPage, CloudHistoryPage, CommentItem, CommentRepliesPage, CommentsPage,
    DanmakuItem, DanmakuSendRequest, DanmakuSendResult, EmoteItem, EmotePackage, EmotePanelResult,
    FeedPage, FollowingFeedPage, FollowingUp, HotSearchItem, InteractResult, SearchPage,
    SearchUsersPage, SpaceProfile, SpaceVideosPage, SubtitleCue, SubtitleTracksPage,
    VideoAiSummary, VideoDetail, VideoPart, VideoSummary, WatchLaterPage,
};
use miaobb_native_core::infrastructure::bilibili::QrLogin;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use miaobb_native_host::host::{HostConfig, NativeHost};
use miaobb_native_host::source::{
    DownloadObserver, LoginState, PlayableStream, SourceAdapter, SourceError, SourceUser,
};
use serde_json::{Value, json};

#[derive(Default)]
struct Sprint23MockSource {
    ai_calls: Mutex<Vec<(String, u64, Option<String>)>>,
    emote_calls: Mutex<Vec<String>>,
}

#[async_trait]
impl SourceAdapter for Sprint23MockSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://example.invalid/qr".into(),
            key: "k23".into(),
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
                title: "Sprint23 Video".into(),
                creator: "UP".into(),
                duration_ms: 240_000,
                cover_url: "https://i0.hdslb.com/c.jpg".into(),
                play_count: 1000,
                aid: Some(23_001),
                author_id: Some("10001".into()),
                author_avatar: None,
                danmaku_count: Some(10),
                pubdate: Some(1_700_000_000),
                rcmd_reason: None,
                editorial_note: None,
            },
            description: String::new(),
            parts: vec![VideoPart {
                cid: 23_010,
                title: "P1".into(),
                duration_ms: 240_000,
                page: 1,
            }],
            aid: Some(23_001),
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
    async fn video_ai_summary(
        &self,
        bvid: &str,
        cid: u64,
        up_mid: Option<&str>,
    ) -> Result<VideoAiSummary, SourceError> {
        self.ai_calls
            .lock()
            .unwrap()
            .push((bvid.to_owned(), cid, up_mid.map(str::to_owned)));
        Ok(VideoAiSummary {
            status: "available".into(),
            summary: "核心摘要".into(),
            outline: vec![AiSummaryOutline {
                title: "段落一".into(),
                timestamp: 30,
                part_outline: vec![AiSummaryPartOutline {
                    timestamp: 30,
                    content: "切入副歌".into(),
                }],
            }],
        })
    }
    async fn comments_emote_panel(
        &self,
        business: &str,
    ) -> Result<EmotePanelResult, SourceError> {
        self.emote_calls.lock().unwrap().push(business.to_owned());
        Ok(EmotePanelResult {
            business: business.to_owned(),
            packages: vec![
                EmotePackage {
                    id: 1,
                    name: "小黄脸".into(),
                    icon_url: Some("https://i0.hdslb.com/bfs/emote/pkg1.png".into()),
                    package_type: 1,
                    emotes: vec![EmoteItem {
                        id: 101,
                        text: "[doge]".into(),
                        url: Some("https://i0.hdslb.com/bfs/emote/doge.png".into()),
                        size: 1,
                        is_text: false,
                    }],
                },
                EmotePackage {
                    id: 4,
                    name: "颜文字".into(),
                    icon_url: None,
                    package_type: 4,
                    emotes: vec![EmoteItem {
                        id: 2185,
                        text: "( ゜- ゜)つロ".into(),
                        url: None,
                        size: 1,
                        is_text: true,
                    }],
                },
            ],
        })
    }
    fn session(&self) -> Option<String> {
        Some("SESSDATA=s23; bili_jct=csrf23; DedeUserID=40870994".into())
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
        "requestId": "req-23",
        "method": method,
        "payloadJson": payload.to_string(),
        "protocolVersion": 1,
    })
    .to_string();
    let raw = host.handle_envelope_json(&req).await;
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn sprint23_rpc_ai_summary_and_emote_panel_direct_https() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(Sprint23MockSource::default());
    let host = make_host(dir.path(), source.clone()).await;

    // 1. Handshake advertises Sprint 23 capabilities
    let hs = host.dispatch("system.handshake", json!({})).await.unwrap();
    let caps: Vec<&str> = hs["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(caps.contains(&"video-ai-summary"));
    assert!(caps.contains(&"comment-emote-panel"));

    // 2. video.aiSummary resolves cached cid & author_id when omitted
    let _ = host
        .dispatch("video.getDetail", json!({ "videoId": "BV1S23HOST1" }))
        .await
        .unwrap();
    let summary = host
        .dispatch("video.aiSummary", json!({ "bvid": "BV1S23HOST1" }))
        .await
        .unwrap();
    assert_eq!(summary["status"], "available");
    assert_eq!(summary["summary"], "核心摘要");
    assert_eq!(summary["outline"][0]["partOutline"][0]["timestamp"], 30);
    assert_eq!(
        *source.ai_calls.lock().unwrap(),
        vec![("BV1S23HOST1".to_owned(), 23_010, Some("10001".to_owned()))]
    );

    // 3. comments.emotePanel preserves direct https:// URLs (0 NativeMediaGateway slots) & text-only kaomoji
    let panel = host
        .dispatch("comments.emotePanel", json!({}))
        .await
        .unwrap();
    assert_eq!(panel["business"], "reply");
    assert_eq!(
        panel["packages"][0]["emotes"][0]["url"],
        "https://i0.hdslb.com/bfs/emote/doge.png"
    );
    assert_eq!(panel["packages"][0]["emotes"][0]["isText"], false);
    assert!(panel["packages"][1]["emotes"][0]["url"].is_null());
    assert_eq!(panel["packages"][1]["emotes"][0]["isText"], true);
    assert_eq!(*source.emote_calls.lock().unwrap(), vec!["reply".to_owned()]);

    // Invalid business rejected cleanly
    let bad = call_envelope(&host, "comments.emotePanel", json!({ "business": "live" })).await;
    assert_eq!(bad["error"]["code"], "INVALID_REQUEST");
}

#[cfg(feature = "test-fixtures")]
#[tokio::test]
async fn sprint23_fixture_source_parity() {
    let dir = tempfile::tempdir().unwrap();
    let host = NativeHost::new(HostConfig {
        platform: "desktop".into(),
        data_dir: dir.path().to_path_buf(),
        source_mode: Some("fixture".into()),
    })
    .await
    .unwrap();

    // AI summary 3 states
    let avail = host
        .dispatch("video.aiSummary", json!({ "bvid": "BV1FIXTURE001", "cid": 1000 }))
        .await
        .unwrap();
    assert_eq!(avail["status"], "available");
    assert!(!avail["outline"].as_array().unwrap().is_empty());

    let empty = host
        .dispatch("video.aiSummary", json!({ "bvid": "BV1EMPTY00001", "cid": 1000 }))
        .await
        .unwrap();
    assert_eq!(empty["status"], "empty");

    let unsup = host
        .dispatch("video.aiSummary", json!({ "bvid": "BV1UNSUP00001", "cid": 1000 }))
        .await
        .unwrap();
    assert_eq!(unsup["status"], "unsupported");

    // Emote panel fixture (yellow face + kaomoji)
    let panel = host
        .dispatch("comments.emotePanel", json!({ "business": "reply" }))
        .await
        .unwrap();
    let pkgs = panel["packages"].as_array().unwrap();
    assert_eq!(pkgs.len(), 2);
    assert_eq!(pkgs[0]["name"], "小黄脸");
    assert_eq!(pkgs[0]["emotes"][1]["size"], 2);
    assert_eq!(pkgs[1]["name"], "颜文字");
    assert!(pkgs[1]["emotes"][0]["url"].is_null());
    assert_eq!(pkgs[1]["emotes"][0]["isText"], true);
}
