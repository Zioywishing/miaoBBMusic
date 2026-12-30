use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use miaobb_native_core::domain::catalog::{
    AiSummaryOutline, AiSummaryPartOutline, CloudFavoriteDealResult, CloudFavoriteFolder, CloudFavoriteResourcesPage, CloudFavoriteVideo,
    CloudHistoryItem, CloudHistoryPage, CloudHistorySearchPage, CommentEmote, CommentItem,
    CommentRepliesPage,
    CommentsPage, DanmakuItem, DanmakuSendRequest, DanmakuSendResult, DynamicArticleBlock,
    DynamicArticleDetail, DynamicFeedItem, DynamicFeedPage, DynamicImage, DynamicLiveCard,
    DynamicOriginItem, DynamicPgcCard, EmoteItem, EmotePackage, EmotePanelResult, FeedPage, FollowingFeedPage, FollowingLiveUser, FollowingPortalResult, FollowingUp,
    FollowingVideoItem, HotSearchItem, InteractResult, LiveDanmuHost, LiveDanmuInfo, LivePlayCandidate, LivePlayInfo,
    LiveParentArea, LiveQualityOption, LiveSubArea, LiveRoomDetail, LiveRoomSummary, LiveRoomsPage, MessageItem,
    MessageTarget,
    MessagesPage,
    MessagesUnread, PgcFollowItem, PgcFollowPage, PgcMeta, PgcSeasonRef, PgcTimelineDay, PgcTimelineEpisode,
    PgcTimelineResult, RelationTag, ResolvedShortLink, SearchPage,
    SearchLiveRoomItem, SearchLiveRoomsPage, SearchPgcItem, SearchPgcPage, SearchUserItem,
    SearchUsersPage, SpaceCollectionArchivesPage, SpaceCollectionSummary, SpaceCollectionsPage,
    SpaceFavoriteFoldersPage, SpaceProfile, SpaceRelationUser, SpaceRelationsPage, SpaceVideoCollectionPage, SpaceVideosPage,
    SubtitleCue, SubtitleTrack, SubtitleTracksPage, VideoAiSummary, VideoChapter, VideoCloudProgress, VideoDetail, VideoPart,
    VideoRelation, VideoSeason, VideoSeasonEpisode, VideoSeasonSection, VideoShotData, VideoStaffMember, VideoStats,
    VideoSummary, VideoTag, WatchLaterItem, WatchLaterPage, WeeklySeriesIssue,
};
use miaobb_native_core::infrastructure::bilibili::{
    BilibiliError, QrLogin, classify_bilibili_url, normalize_history_kid, parse_pgc_ep_id,
    parse_pgc_season_id, validate_short_link_entry,
};

use crate::source::{
    AUDIO_QUALITY_FLAC, AUDIO_QUALITY_HIGH_AAC, AUDIO_QUALITY_MED_AAC, AUDIO_QUALITY_STD_AAC,
    LoginState, MediaStreamInfo, PlayableStream, PlaybackSources, SourceAdapter, SourceError,
    SourceUser, audio_quality_rank,
};

pub(crate) mod android_live;

// Android profile routes and comment ownership use a decimal MID. Keep the
// existing test identity for consumers that key their stored fixtures by it.
#[cfg(target_os = "android")]
const FIXTURE_USER_ID: &str = "900999";
#[cfg(not(target_os = "android"))]
const FIXTURE_USER_ID: &str = "fixture-user";

pub struct FixtureSource {
    media: Option<std::path::PathBuf>,
    pgc_following: Mutex<HashSet<u64>>,
    pgc_unfollowed: Mutex<HashSet<u64>>,
    cloud_folders: Mutex<Vec<CloudFavoriteFolder>>,
    next_cloud_folder_id: Mutex<u64>,
    cloud_history: Mutex<Vec<CloudHistoryItem>>,
    cloud_history_paused: Mutex<bool>,
    subscribed_folders: Mutex<HashSet<u64>>,
    system_read: Mutex<bool>,
    watch_later_cleared: Mutex<bool>,
    pgc_follow_status: Mutex<HashMap<u64, u8>>,
    relation_tags: Mutex<Vec<RelationTag>>,
    relation_user_tags: Mutex<HashMap<String, Vec<i64>>>,
    next_relation_tag_id: Mutex<i64>,
}

impl FixtureSource {
    fn new(media: Option<std::path::PathBuf>) -> Self {
        let (_, default_items) = fixture_cloud_folder_items(3_709_891_227);
        let (_, private_items) = fixture_cloud_folder_items(3_709_891_228);
        Self {
            media,
            system_read: Mutex::new(false),
            pgc_following: Mutex::new(HashSet::new()),
            pgc_unfollowed: Mutex::new(HashSet::new()),
            cloud_folders: Mutex::new(vec![
                CloudFavoriteFolder {
                    id: 3_709_891_227,
                    fid: 37_098_912,
                    mid: "10001".into(),
                    title: "默认收藏夹".into(),
                    intro: Some("常用现场歌单".into()),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                    media_count: default_items.len() as u64,
                    attr: 0,
                    is_private: false,
                    is_default: true,
                    fav_state: false,
                    ownership: "created".into(),
                    owner_name: None,
                },
                CloudFavoriteFolder {
                    id: 3_709_891_228,
                    fid: 37_098_913,
                    mid: "10001".into(),
                    title: "深夜不插电".into(),
                    intro: Some("私密歌单".into()),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                    media_count: private_items.len() as u64,
                    attr: 3,
                    is_private: true,
                    is_default: false,
                    fav_state: false,
                    ownership: "created".into(),
                    owner_name: None,
                },
                CloudFavoriteFolder {
                    id: 3_900_000_001,
                    fid: 39_000_000,
                    mid: "20088".into(),
                    title: "公开古典音乐收藏".into(),
                    intro: Some("订阅的他人的公开收藏夹".into()),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                    media_count: 6,
                    attr: 0,
                    is_private: false,
                    is_default: false,
                    fav_state: false,
                    ownership: "collected".into(),
                    owner_name: Some("古典乐策展人".into()),
                },
            ]),
            next_cloud_folder_id: Mutex::new(3_709_891_300),
            cloud_history: Mutex::new(initial_fixture_cloud_history()),
            cloud_history_paused: Mutex::new(false),
            subscribed_folders: Mutex::new(HashSet::from([3_900_000_001])),
            watch_later_cleared: Mutex::new(false),
            pgc_follow_status: Mutex::new(HashMap::from([
                (23_850, 2),
                (99_900, 3),
                (24_439, 2),
            ])),
            relation_tags: Mutex::new(vec![
                RelationTag {
                    tag_id: -10,
                    name: "特别关注".into(),
                    count: 1,
                    tip: "特别关注的好友".into(),
                    is_special: true,
                    is_default: false,
                },
                RelationTag {
                    tag_id: 0,
                    name: "默认分组".into(),
                    count: 1,
                    tip: String::new(),
                    is_special: false,
                    is_default: true,
                },
                RelationTag {
                    tag_id: 101,
                    name: "音乐现场".into(),
                    count: 1,
                    tip: String::new(),
                    is_special: false,
                    is_default: false,
                },
            ]),
            relation_user_tags: Mutex::new(HashMap::from([
                ("10001".into(), vec![-10, 101]),
            ])),
            next_relation_tag_id: Mutex::new(200),
        }
    }
}

fn initial_fixture_cloud_history() -> Vec<CloudHistoryItem> {
    let all = videos();
    vec![
        CloudHistoryItem {
            video_id: all[0].bvid.clone(),
            aid: all[0].aid.unwrap_or(100_001),
            business: "archive".into(),
            kid: format!("archive_{}", all[0].aid.unwrap_or(100_001)),
            part_id: Some("1000".into()),
            title: all[0].title.clone(),
            author_name: all[0].creator.clone(),
            author_id: all[0].author_id.clone(),
            cover_url: all[0].cover_url.clone(),
            duration_ms: all[0].duration_ms,
            position_ms: 75_000,
            progress_percent: 31,
            finished: false,
            watched_at: 1_700_060_000,
            ep_id: None,
            season_id: None,
            room_id: None,
            live_status: None,
            badge: None,
            show_title: None,
        },
        CloudHistoryItem {
            video_id: "ep216794".into(),
            aid: 24_439,
            business: "pgc".into(),
            kid: "pgc_24439".into(),
            part_id: Some("44308001".into()),
            title: "人生一串".into(),
            author_name: "哔哩哔哩纪录片".into(),
            author_id: Some("7584632".into()),
            cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
            duration_ms: 1_869_000,
            position_ms: 420_000,
            progress_percent: 22,
            finished: false,
            watched_at: 1_700_058_000,
            ep_id: Some(216_794),
            season_id: Some(24_439),
            room_id: None,
            live_status: None,
            badge: Some("纪录片".into()),
            show_title: Some("第1集 无肉不欢".into()),
        },
        CloudHistoryItem {
            video_id: "live_22637261".into(),
            aid: 0,
            business: "live".into(),
            kid: "live_22637261".into(),
            part_id: None,
            title: "深夜钢琴即兴直播间".into(),
            author_name: "星夜乐坊".into(),
            author_id: Some("20088".into()),
            cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
            duration_ms: 0,
            position_ms: 0,
            progress_percent: 0,
            finished: false,
            watched_at: 1_700_056_000,
            ep_id: None,
            season_id: None,
            room_id: Some(22_637_261),
            live_status: Some(1),
            badge: Some("直播中".into()),
            show_title: None,
        },
        CloudHistoryItem {
            video_id: all[1].bvid.clone(),
            aid: all[1].aid.unwrap_or(100_002),
            business: "archive".into(),
            kid: format!("archive_{}", all[1].aid.unwrap_or(100_002)),
            part_id: Some("1000".into()),
            title: all[1].title.clone(),
            author_name: all[1].creator.clone(),
            author_id: all[1].author_id.clone(),
            cover_url: all[1].cover_url.clone(),
            duration_ms: all[1].duration_ms,
            position_ms: all[1].duration_ms,
            progress_percent: 100,
            finished: true,
            watched_at: 1_700_055_000,
            ep_id: None,
            season_id: None,
            room_id: None,
            live_status: None,
            badge: None,
            show_title: None,
        },
    ]
}

fn videos() -> Vec<VideoSummary> {
    (0..12)
        .map(|index| VideoSummary {
            bvid: format!("BV1FIXTURE{:03}", index + 1),
            title: ["晴天 · 现场版", "一路向北 · Live", "夜曲 · 乐队现场"][index % 3].into(),
            creator: ["音乐现场", "城市留声机", "深夜放映室"][index % 3].into(),
            duration_ms: 240_000 + index as u64 * 3_000,
            play_count: 1_257_000 - index as u64 * 61_000,
            cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
            aid: Some(100_000 + index as u64 + 1),
            author_id: Some(format!("{}", 10_000 + (index % 3) + 1)),
            author_avatar: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
            danmaku_count: Some(320 + index as u64 * 11),
            pubdate: Some(1_700_000_000 + index as u64 * 86_400),
            rcmd_reason: (index % 2 == 0).then(|| "百万播放".into()),
            editorial_note: None,
        })
        .collect()
}

fn fixture_pictures() -> Vec<miaobb_native_core::domain::catalog::DynamicImage> {
    [(900, 1600), (1440, 960), (1000, 1000)]
        .into_iter()
        .enumerate()
        .map(
            |(i, (width, height))| miaobb_native_core::domain::catalog::DynamicImage {
                url: format!(
                    "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-{}.jpg",
                    i + 1
                ),
                width,
                height,
            },
        )
        .collect()
}

fn fixture_comment(rpid: u64, root: u64, message: &str, is_pinned: bool) -> CommentItem {
    CommentItem {
        rpid,
        root,
        parent: root,
        member_mid: "10001".into(),
        member_name: "音乐现场".into(),
        member_avatar: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
        member_level: 6,
        is_up: is_pinned,
        is_pinned,
        message: message.into(),
        emotes: Vec::new(),
        pictures: if rpid == 900_002 {
            fixture_pictures()
        } else {
            Vec::new()
        },
        mentions: BTreeMap::new(),
        like_count: 42,
        liked: false,
        up_liked: false,
        reply_count: if root == 0 { 1 } else { 0 },
        ctime: 1_700_000_000,
        location: Some("IP属地：上海".into()),
        replies_preview: Vec::new(),
    }
}

#[async_trait]
impl SourceAdapter for FixtureSource {
    async fn start_login(&self) -> Result<QrLogin, SourceError> {
        Ok(QrLogin {
            url: "https://passport.bilibili.com/fixture".into(),
            key: "fixture-key".into(),
        })
    }

    async fn poll_login(&self, _key: &str) -> Result<LoginState, SourceError> {
        Ok(LoginState::Authenticated(fixture_user()))
    }

    async fn current_user(&self) -> Result<Option<SourceUser>, SourceError> {
        Ok(Some(fixture_user()))
    }

    async fn search(&self, _query: &str, page: u32) -> Result<SearchPage, SourceError> {
        let all = videos();
        let start = ((page.saturating_sub(1)) * 6) as usize;
        Ok(SearchPage {
            items: all.iter().skip(start).take(6).cloned().collect(),
            page,
            total: all.len() as u64,
            has_more: page < 2,
        })
    }

    async fn detail(&self, video_id: &str) -> Result<VideoDetail, SourceError> {
        let trimmed = video_id.trim();
        let is_pgc_doc = trimmed.eq_ignore_ascii_case("ep216794")
            || trimmed.eq_ignore_ascii_case("ep216795")
            || trimmed.eq_ignore_ascii_case("ss24439")
            || trimmed == "BV16s411j727";
        let is_pgc_vip = trimmed.eq_ignore_ascii_case("ep199612")
            || trimmed.eq_ignore_ascii_case("ss23850");
        let is_pgc_old_anime = trimmed.eq_ignore_ascii_case("ep999001");

        if is_pgc_doc || is_pgc_vip || is_pgc_old_anime {
            let following_set = self.pgc_following.lock().unwrap();
            if is_pgc_doc {
                let ep_id = if trimmed.eq_ignore_ascii_case("ep216795") {
                    216_795
                } else {
                    216_794
                };
                let cid = if ep_id == 216_795 { 44_308_002 } else { 44_308_001 };
                let ep_title = if ep_id == 216_795 {
                    "第2集 暗黑料理"
                } else {
                    "第1集 无肉不欢"
                };
                let following = following_set.contains(&24_439);
                let bvid = if trimmed == "BV16s411j727" {
                    "BV16s411j727".to_owned()
                } else if ep_id == 216_795 {
                    "BV16s411j728".to_owned()
                } else {
                    "BV16s411j727".to_owned()
                };
                return Ok(VideoDetail {
                    summary: VideoSummary {
                        bvid,
                        title: format!("《人生一串》{ep_title}"),
                        creator: "哔哩哔哩纪录片".into(),
                        duration_ms: 1_869_000,
                        play_count: 142_000_000,
                        cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                        aid: Some(25_241_484),
                        author_id: Some("7584632".into()),
                        author_avatar: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                        danmaku_count: Some(580_000),
                        pubdate: Some(1_529_492_400),
                        rcmd_reason: None,
                        editorial_note: None,
                    },
                    description: "市井烟火气，最抚凡人心。".into(),
                    parts: vec![VideoPart {
                        cid,
                        page: 1,
                        title: ep_title.into(),
                        duration_ms: 1_869_000,
                    }],
                    aid: Some(25_241_484),
                    author_id: Some("7584632".into()),
                    author_avatar: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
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
                        cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                        ep_count: 3,
                        sections: vec![
                            VideoSeasonSection {
                                section_id: 0,
                                title: "正片".into(),
                                episodes: vec![
                                    VideoSeasonEpisode {
                                        ep_id: 216_794,
                                        aid: 25_241_484,
                                        bvid: "BV16s411j727".into(),
                                        cid: 44_308_001,
                                        title: "第1集 无肉不欢".into(),
                                        duration_ms: 1_869_000,
                                        cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg"
                                            .into(),
                                        badge: None,
                                        is_pgc: true,
                                    },
                                    VideoSeasonEpisode {
                                        ep_id: 216_795,
                                        aid: 25_241_485,
                                        bvid: "BV16s411j728".into(),
                                        cid: 44_308_002,
                                        title: "第2集 暗黑料理".into(),
                                        duration_ms: 1_845_000,
                                        cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg"
                                            .into(),
                                        badge: Some("限免".into()),
                                        is_pgc: true,
                                    },
                                ],
                            },
                            VideoSeasonSection {
                                section_id: 301,
                                title: "预告与花絮".into(),
                                episodes: vec![VideoSeasonEpisode {
                                    ep_id: 216_799,
                                    aid: 25_241_499,
                                    bvid: "BV16s411j799".into(),
                                    cid: 44_308_099,
                                    title: "终极预告".into(),
                                    duration_ms: 95_000,
                                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                                    badge: Some("预告".into()),
                                    is_pgc: true,
                                }],
                            },
                        ],
                    }),
                    pgc: Some(PgcMeta {
                        season_id: 24_439,
                        ep_id,
                        media_id: 102_392,
                        season_type: 3,
                        season_title: "人生一串".into(),
                        ep_title: ep_title.into(),
                        badge: None,
                        publish_status: "已完结, 全6集".into(),
                        rating_score: Some("9.8".into()),
                        following,
                        is_preview: false,
                        can_interact: true,
                        last_ep_id: Some(216_794),
                        last_time_ms: Some(125_000),
                        last_finished: false,
                        follow_status: self.pgc_follow_status.lock().unwrap().get(&24_439).copied(),
                        seasons: vec![
                            PgcSeasonRef {
                                season_id: 24_439,
                                season_title: "第一季".into(),
                                badge: String::new(),
                                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                            },
                            PgcSeasonRef {
                                season_id: 28_199,
                                season_title: "第二季".into(),
                                badge: "会员".into(),
                                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                            },
                            PgcSeasonRef {
                                season_id: 39_423,
                                season_title: "第三季".into(),
                                badge: "会员".into(),
                                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                            },
                        ],
                    }),
                    staff: Vec::new(),
                });
            }
            if is_pgc_vip {
                let following = following_set.contains(&23_850);
                return Ok(VideoDetail {
                    summary: VideoSummary {
                        bvid: "BV1VIP199612".into(),
                        title: "《经典番剧》第1话 序章".into(),
                        creator: "哔哩哔哩番剧".into(),
                        duration_ms: 1_440_000,
                        play_count: 8_800_000,
                        cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                        aid: Some(25_000_001),
                        author_id: Some("928123".into()),
                        author_avatar: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                        danmaku_count: Some(92_000),
                        pubdate: Some(1_520_000_000),
                        rcmd_reason: None,
                        editorial_note: None,
                    },
                    description: "大会员专享番剧，支持试看前段。".into(),
                    parts: vec![VideoPart {
                        cid: 40_199_612,
                        page: 1,
                        title: "第1话 序章".into(),
                        duration_ms: 1_440_000,
                    }],
                    aid: Some(25_000_001),
                    author_id: Some("928123".into()),
                    author_avatar: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                    pubdate: Some(1_520_000_000),
                    stats: Some(VideoStats {
                        view: 8_800_000,
                        like: 320_000,
                        coin: 110_000,
                        favorite: 620_000,
                        reply: 12_000,
                        danmaku: 92_000,
                        share: 24_000,
                    }),
                    relation: Some(VideoRelation {
                        liked: false,
                        coined: 0,
                        favorited: false,
                        following,
                    }),
                    season: Some(VideoSeason {
                        season_id: 23_850,
                        title: "经典番剧".into(),
                        cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                        ep_count: 1,
                        sections: vec![VideoSeasonSection {
                            section_id: 0,
                            title: "正片".into(),
                            episodes: vec![VideoSeasonEpisode {
                                ep_id: 199_612,
                                aid: 25_000_001,
                                bvid: "BV1VIP199612".into(),
                                cid: 40_199_612,
                                title: "第1话 序章".into(),
                                duration_ms: 1_440_000,
                                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                                badge: Some("会员".into()),
                                is_pgc: true,
                            }],
                        }],
                    }),
                    pgc: Some(PgcMeta {
                        season_id: 23_850,
                        ep_id: 199_612,
                        media_id: 100_850,
                        season_type: 1,
                        season_title: "经典番剧".into(),
                        ep_title: "第1话 序章".into(),
                        badge: Some("会员".into()),
                        publish_status: "已完结, 全12话".into(),
                        rating_score: Some("9.5".into()),
                        following,
                        is_preview: true,
                        can_interact: true,
                        last_ep_id: Some(199_612),
                        last_time_ms: Some(90_000),
                        last_finished: false,
                        follow_status: self.pgc_follow_status.lock().unwrap().get(&23_850).copied(),
                        seasons: Vec::new(),
                    }),
                    staff: Vec::new(),
                });
            }
            // Old anime with aid == 0 (can_interact = false)
            let following = following_set.contains(&99_900);
            return Ok(VideoDetail {
                summary: VideoSummary {
                    bvid: "ep999001".into(),
                    title: "《怀旧经典老番》第1话".into(),
                    creator: "哔哩哔哩番剧".into(),
                    duration_ms: 1_400_000,
                    play_count: 500_000,
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    aid: None,
                    author_id: None,
                    author_avatar: None,
                    danmaku_count: Some(12_000),
                    pubdate: Some(1_300_000_000),
                    rcmd_reason: None,
                    editorial_note: None,
                },
                description: "无独立 aid 的经典番剧。".into(),
                parts: vec![VideoPart {
                    cid: 99_900_001,
                    page: 1,
                    title: "第1话".into(),
                    duration_ms: 1_400_000,
                }],
                aid: None,
                author_id: None,
                author_avatar: None,
                pubdate: Some(1_300_000_000),
                stats: Some(VideoStats {
                    view: 500_000,
                    like: 0,
                    coin: 0,
                    favorite: 45_000,
                    reply: 0,
                    danmaku: 12_000,
                    share: 1_200,
                }),
                relation: Some(VideoRelation {
                    liked: false,
                    coined: 0,
                    favorited: false,
                    following,
                }),
                season: None,
                pgc: Some(PgcMeta {
                    season_id: 99_900,
                    ep_id: 999_001,
                    media_id: 99_900,
                    season_type: 1,
                    season_title: "怀旧经典老番".into(),
                    ep_title: "第1话".into(),
                    badge: None,
                    publish_status: "已完结".into(),
                    rating_score: None,
                    following,
                    is_preview: false,
                    can_interact: false,
                    last_ep_id: Some(999_001),
                    last_time_ms: None,
                    last_finished: true,
                    follow_status: self.pgc_follow_status.lock().unwrap().get(&99_900).copied(),
                    seasons: Vec::new(),
                }),
                staff: Vec::new(),
            });
        }

        let parsed_aid = if trimmed.len() > 2 && trimmed.as_bytes()[..2].eq_ignore_ascii_case(b"av")
        {
            trimmed[2..].parse::<u64>().ok()
        } else {
            None
        };
        let summary = videos()
            .into_iter()
            .find(|video| {
                video.bvid == trimmed || (parsed_aid.is_some() && video.aid == parsed_aid)
            })
            .unwrap_or_else(|| videos()[0].clone());
        Ok(VideoDetail {
            aid: summary.aid,
            author_id: summary.author_id.clone(),
            author_avatar: summary.author_avatar.clone(),
            pubdate: summary.pubdate,
            stats: Some(VideoStats {
                view: summary.play_count,
                like: 52_000,
                coin: 12_000,
                favorite: 31_000,
                reply: 1_240,
                danmaku: summary.danmaku_count.unwrap_or(320),
                share: 4_800,
            }),
            relation: Some(VideoRelation::default()),
            season: Some(fixture_season()),
            pgc: None,
            staff: if summary.bvid == "BV1FIXTURE002" || trimmed == "BV1STAFF00001" {
                vec![
                    VideoStaffMember {
                        mid: "10001".into(),
                        title: "UP主".into(),
                        name: "音乐现场".into(),
                        avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                        follower: 128_000,
                    },
                    VideoStaffMember {
                        mid: "10002".into(),
                        title: "剪辑".into(),
                        name: "城市留声机".into(),
                        avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                        follower: 64_500,
                    },
                    VideoStaffMember {
                        mid: "10003".into(),
                        title: "混音".into(),
                        name: "原声吉他社".into(),
                        avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                        follower: 42_000,
                    },
                ]
            } else {
                Vec::new()
            },
            summary,
            description: "通过生产 Native Host Fixture Source 返回的详情。".into(),
            parts: (0_usize..4)
                .map(|index| VideoPart {
                    cid: 1000 + index as u64,
                    page: index as u32 + 1,
                    title: ["完整现场版", "舞台近景机位", "乐队纯享版", "返场特别版"][index]
                        .into(),
                    duration_ms: 60_000,
                })
                .collect(),
        })
    }

    async fn detail_with_options(
        &self,
        video_id: &str,
        include_relation: bool,
    ) -> Result<VideoDetail, SourceError> {
        let mut detail = self.detail(video_id).await?;
        if !include_relation && detail.pgc.is_none() {
            detail.relation = None;
        }
        Ok(detail)
    }

    async fn video_relation(
        &self,
        video_id: &str,
        _author_id: Option<&str>,
    ) -> Result<VideoRelation, SourceError> {
        Ok(self
            .detail(video_id)
            .await
            .ok()
            .and_then(|detail| detail.relation)
            .unwrap_or_default())
    }

    async fn playable(
        &self,
        _video_id: &str,
        _part_id: &str,
        _quality: u32,
    ) -> Result<PlayableStream, SourceError> {
        if let Some(path) = std::env::var_os("MIAOBB_FIXTURE_MEDIA")
            .map(std::path::PathBuf::from)
            .or_else(|| self.media.clone())
            .filter(|path| path.is_file())
        {
            return Ok(PlayableStream {
                url: String::new(),
                backup_urls: Vec::new(),
                content_type: "video/mp4".into(),
                cookie_header: None,
                referer: None,
                bytes: Some(std::fs::read(path)?),
                quality: 64,
            });
        }
        Ok(PlayableStream {
            url: String::new(),
            backup_urls: Vec::new(),
            content_type: "audio/wav".into(),
            cookie_header: None,
            referer: None,
            bytes: Some(fixture_wav(60)),
            quality: 64,
        })
    }

    async fn playback_sources(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
    ) -> Result<PlaybackSources, SourceError> {
        self.playback_sources_with_options(video_id, part_id, quality, audio_quality, true)
            .await
    }

    async fn playback_sources_with_options(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
    ) -> Result<PlaybackSources, SourceError> {
        let video = self.playable(video_id, part_id, quality).await?;
        let video_qualities = vec![32, 64, 80, 116, 120];
        let selected_video_q = video_qualities
            .iter()
            .copied()
            .rfind(|&q| q <= quality)
            .unwrap_or(64);
        let mut audio_qualities = vec![
            AUDIO_QUALITY_STD_AAC,
            AUDIO_QUALITY_MED_AAC,
            AUDIO_QUALITY_HIGH_AAC,
        ];
        if allow_flac {
            audio_qualities.push(AUDIO_QUALITY_FLAC);
        }
        audio_qualities.sort_unstable_by_key(|&q| audio_quality_rank(q));
        let requested_audio_rank = audio_quality
            .filter(|q| *q != 0)
            .map(audio_quality_rank)
            .unwrap_or(u32::MAX);
        let selected_audio_q = audio_qualities
            .iter()
            .copied()
            .rfind(|&q| audio_quality_rank(q) <= requested_audio_rank)
            .unwrap_or(AUDIO_QUALITY_HIGH_AAC);
        let (video_width, video_height, fps, video_bitrate_kbps) = match selected_video_q {
            120 => (3840, 2160, Some(60.0), 12_000),
            116 => (1920, 1080, Some(60.0), 6_000),
            80 => (1920, 1080, Some(30.0), 3_500),
            64 => (1280, 720, Some(30.0), 1_800),
            _ => (854, 480, Some(30.0), 900),
        };
        let (audio_codec, audio_codec_label, audio_bitrate_kbps) = match selected_audio_q {
            AUDIO_QUALITY_FLAC => ("fLaC", "Hi-Res FLAC", 1_536),
            AUDIO_QUALITY_HIGH_AAC => ("mp4a.40.2", "AAC-LC", 192),
            AUDIO_QUALITY_MED_AAC => ("mp4a.40.2", "AAC-LC", 132),
            _ => ("mp4a.40.2", "AAC-LC", 64),
        };
        Ok(PlaybackSources {
            selection: miaobb_contracts::generated::MediaQualitySelection {
                video_quality: selected_video_q,
                audio_quality: selected_audio_q,
                video_qualities,
                audio_qualities,
            },
            video,
            audio: None,
            stream_info: Some(MediaStreamInfo {
                video_quality: selected_video_q,
                video_codec: "avc1.640028".into(),
                video_codec_label: "H.264 (AVC)".into(),
                video_width,
                video_height,
                fps,
                video_bitrate_kbps,
                audio_quality: selected_audio_q,
                audio_codec: audio_codec.into(),
                audio_codec_label: audio_codec_label.into(),
                audio_bitrate_kbps,
            }),
            is_preview: false,
        })
    }

    async fn playback_sources_for_request(
        &self,
        video_id: &str,
        part_id: &str,
        quality: u32,
        audio_quality: Option<u32>,
        allow_flac: bool,
        allow_hevc: bool,
        ep_id: Option<u64>,
    ) -> Result<PlaybackSources, SourceError> {
        let trimmed = video_id.trim();
        if trimmed == "BV1CHEESE001" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "PLAYBACK_CHEESE_UNSUPPORTED: B 站课堂内容暂不支持站内播放".into(),
            }));
        }
        let mut sources = self
            .playback_sources_with_codecs(
                video_id,
                part_id,
                quality,
                audio_quality,
                allow_flac,
                allow_hevc,
            )
            .await?;
        let resolved_ep = ep_id
            .filter(|&v| v > 0)
            .or_else(|| parse_pgc_ep_id(trimmed))
            .or_else(|| match parse_pgc_season_id(trimmed) {
                Some(24_439) => Some(216_794),
                Some(23_850) => Some(199_612),
                _ => None,
            })
            .or_else(|| (trimmed == "BV16s411j727").then_some(216_794));
        if let Some(ep) = resolved_ep {
            let referer = format!("https://www.bilibili.com/bangumi/play/ep{ep}");
            sources.video.referer = Some(referer.clone());
            if let Some(audio) = sources.audio.as_mut() {
                audio.referer = Some(referer);
            }
            if ep == 199_612 {
                sources.is_preview = true;
            }
        }
        Ok(sources)
    }

    async fn pgc_follow(&self, season_id: u64, follow: bool) -> Result<bool, SourceError> {
        let mut set = self.pgc_following.lock().unwrap();
        let mut unfollowed = self.pgc_unfollowed.lock().unwrap();
        if follow {
            set.insert(season_id);
            unfollowed.remove(&season_id);
        } else {
            set.remove(&season_id);
            unfollowed.insert(season_id);
        }
        Ok(follow)
    }

    async fn pgc_follow_list(
        &self,
        vmid: &str,
        follow_type: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        self.pgc_follow_list_filtered(vmid, follow_type, 0, page, page_size)
            .await
    }

    async fn pgc_follow_list_filtered(
        &self,
        _vmid: &str,
        follow_type: u8,
        follow_status: u8,
        page: u32,
        page_size: u32,
    ) -> Result<PgcFollowPage, SourceError> {
        if !matches!(follow_type, 1 | 2) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(format!(
                "invalid follow_type: {follow_type}"
            ))));
        }
        if !matches!(follow_status, 0..=3) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(format!(
                "invalid follow_status: {follow_status}"
            ))));
        }
        let unfollowed = self.pgc_unfollowed.lock().unwrap().clone();
        let status_map = self.pgc_follow_status.lock().unwrap().clone();
        let all: Vec<PgcFollowItem> = if follow_type == 1 {
            vec![
                PgcFollowItem {
                    season_id: 23_850,
                    media_id: 100_850,
                    title: "经典番剧".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    season_type: 1,
                    season_type_name: "番剧".into(),
                    areas: vec!["日本".into()],
                    badge: Some("会员".into()),
                    is_finish: true,
                    total_count: 12,
                    index_show: "全12话".into(),
                    progress: "看到第3话 05:12".into(),
                    first_ep_id: Some(199_612),
                    follow_status: *status_map.get(&23_850).unwrap_or(&2),
                },
                PgcFollowItem {
                    season_id: 99_900,
                    media_id: 99_900,
                    title: "怀旧经典老番".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    season_type: 1,
                    season_type_name: "番剧".into(),
                    areas: vec!["日本".into()],
                    badge: None,
                    is_finish: true,
                    total_count: 24,
                    index_show: "全24话".into(),
                    progress: String::new(),
                    first_ep_id: Some(999_001),
                    follow_status: *status_map.get(&99_900).unwrap_or(&3),
                },
            ]
        } else {
            vec![PgcFollowItem {
                season_id: 24_439,
                media_id: 102_392,
                title: "人生一串".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                season_type: 3,
                season_type_name: "纪录片".into(),
                areas: vec!["中国大陆".into()],
                badge: Some("出品".into()),
                is_finish: true,
                total_count: 6,
                index_show: "全6集".into(),
                progress: "看到第2集 12:34".into(),
                first_ep_id: Some(216_794),
                follow_status: *status_map.get(&24_439).unwrap_or(&2),
            }]
        }
        .into_iter()
        .filter(|item| !unfollowed.contains(&item.season_id))
        .filter(|item| follow_status == 0 || item.follow_status == follow_status)
        .collect();
        let page = page.max(1);
        let page_size = page_size.clamp(1, 30);
        let total = all.len() as u64;
        let start = ((page - 1) * page_size) as usize;
        let items: Vec<PgcFollowItem> = all
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .collect();
        let has_more = u64::from(page) * u64::from(page_size) < total && !items.is_empty();
        Ok(PgcFollowPage {
            follow_type,
            follow_status,
            items,
            page,
            page_size,
            total,
            has_more,
        })
    }

    async fn pgc_follow_status_update(
        &self,
        season_id: u64,
        status: u8,
    ) -> Result<u8, SourceError> {
        if season_id == 0 || !matches!(status, 1 | 2 | 3) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "追番状态参数无效".into(),
            )));
        }
        self.pgc_follow_status
            .lock()
            .unwrap()
            .insert(season_id, status);
        Ok(status)
    }

    async fn pgc_timeline(
        &self,
        timeline_type: u8,
        before: u8,
        after: u8,
        _force_refresh: bool,
    ) -> Result<PgcTimelineResult, SourceError> {
        if !matches!(timeline_type, 1 | 4) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "时间表类型仅支持 1（番剧）或 4（国创）".into(),
            )));
        }
        let before = before.min(6) as i64;
        let after = after.min(6) as i64;
        let is_guochuang = timeline_type == 4;
        let base_ts: u64 = 1_797_177_600; // 12-14 Monday
        let mut days = Vec::new();
        for offset in -before..=after {
            let day_num = (14 + offset) as u32;
            let date = format!("12-{day_num:02}");
            let date_ts = (base_ts as i64 + offset * 86_400) as u64;
            let day_of_week = (((offset % 7) + 7) % 7 + 1) as u8;
            let is_today = offset == 0;
            let episodes = if offset == 0 {
                if is_guochuang {
                    vec![
                        PgcTimelineEpisode {
                            season_id: 40_001,
                            ep_id: 700_001,
                            title: "凡人修仙传 · 周年篇".into(),
                            cover_url: "https://i0.hdslb.com/bfs/bangumi/guochuang-today-1.jpg".into(),
                            pub_time: "11:00".into(),
                            pub_ts: date_ts + 11 * 3600,
                            pub_index: "第118话".into(),
                            published: true,
                            delayed: false,
                            delay_index: String::new(),
                            delay_reason: String::new(),
                            follows: "912万追番".into(),
                        },
                        PgcTimelineEpisode {
                            season_id: 40_002,
                            ep_id: 700_002,
                            title: "时光代理人 · 特别篇".into(),
                            cover_url: "https://i0.hdslb.com/bfs/bangumi/guochuang-today-2.jpg".into(),
                            pub_time: "20:00".into(),
                            pub_ts: date_ts + 20 * 3600,
                            pub_index: "第6话".into(),
                            published: false,
                            delayed: false,
                            delay_index: String::new(),
                            delay_reason: String::new(),
                            follows: String::new(),
                        },
                    ]
                } else {
                    vec![
                        PgcTimelineEpisode {
                            season_id: 34_430,
                            ep_id: 374_625,
                            title: "咒术回战".into(),
                            cover_url: "https://i0.hdslb.com/bfs/bangumi/anime-today-1.jpg".into(),
                            pub_time: "00:30".into(),
                            pub_ts: date_ts + 1800,
                            pub_index: "第12话".into(),
                            published: true,
                            delayed: false,
                            delay_index: String::new(),
                            delay_reason: String::new(),
                            follows: "528万追番".into(),
                        },
                        PgcTimelineEpisode {
                            season_id: 45_001,
                            ep_id: 800_002,
                            title: "葬送的芙莉莲 第二季".into(),
                            cover_url: "https://i0.hdslb.com/bfs/bangumi/anime-today-2.jpg".into(),
                            pub_time: "23:00".into(),
                            pub_ts: date_ts + 23 * 3600,
                            pub_index: "第8话".into(),
                            published: false,
                            delayed: false,
                            delay_index: String::new(),
                            delay_reason: String::new(),
                            follows: String::new(),
                        },
                        PgcTimelineEpisode {
                            season_id: 45_002,
                            ep_id: 800_003,
                            title: "孤独摇滚！剧场版前篇".into(),
                            cover_url: "https://i0.hdslb.com/bfs/bangumi/anime-today-3.jpg".into(),
                            pub_time: "23:30".into(),
                            pub_ts: date_ts + 23 * 3600 + 1800,
                            pub_index: "第9话".into(),
                            published: false,
                            delayed: true,
                            delay_index: "第9话".into(),
                            delay_reason: "本周停更一期".into(),
                            follows: "310万追番".into(),
                        },
                    ]
                }
            } else if offset == -1 {
                vec![PgcTimelineEpisode {
                    season_id: if is_guochuang { 40_003 } else { 45_003 },
                    ep_id: if is_guochuang { 700_003 } else { 800_004 },
                    title: if is_guochuang { "雾山五行" } else { "迷宫饭" }.into(),
                    cover_url: "https://i0.hdslb.com/bfs/bangumi/timeline-yesterday.jpg".into(),
                    pub_time: "18:00".into(),
                    pub_ts: date_ts + 18 * 3600,
                    pub_index: "第5话".into(),
                    published: true,
                    delayed: false,
                    delay_index: String::new(),
                    delay_reason: String::new(),
                    follows: "220万追番".into(),
                }]
            } else if offset == 1 {
                vec![PgcTimelineEpisode {
                    season_id: if is_guochuang { 40_004 } else { 45_004 },
                    ep_id: if is_guochuang { 700_004 } else { 800_005 },
                    title: if is_guochuang { "灵笼" } else { "药屋少女的呢喃" }.into(),
                    cover_url: "https://i0.hdslb.com/bfs/bangumi/timeline-tomorrow.jpg".into(),
                    pub_time: "21:00".into(),
                    pub_ts: date_ts + 21 * 3600,
                    pub_index: "第10话".into(),
                    published: false,
                    delayed: false,
                    delay_index: String::new(),
                    delay_reason: String::new(),
                    follows: "180万追番".into(),
                }]
            } else {
                Vec::new()
            };
            days.push(PgcTimelineDay {
                date,
                date_ts,
                day_of_week,
                is_today,
                episodes,
            });
        }
        Ok(PgcTimelineResult {
            timeline_type,
            days,
        })
    }

    async fn video_ai_summary(
        &self,
        bvid: &str,
        cid: u64,
        _up_mid: Option<&str>,
    ) -> Result<VideoAiSummary, SourceError> {
        let trimmed = bvid.trim();
        if trimmed.is_empty() || cid == 0 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "AI 总结参数无效".into(),
            )));
        }
        if trimmed == "BV1EMPTY00001" {
            return Ok(VideoAiSummary {
                status: "empty".into(),
                summary: String::new(),
                outline: Vec::new(),
            });
        }
        if trimmed == "BV1UNSUP00001" {
            return Ok(VideoAiSummary {
                status: "unsupported".into(),
                summary: String::new(),
                outline: Vec::new(),
            });
        }
        Ok(VideoAiSummary {
            status: "available".into(),
            summary: "本视频完整记录了不插电现场排练与编曲思路，重点拆解了前奏吉他扫弦与副歌鼓组动态衔接。".into(),
            outline: vec![
                AiSummaryOutline {
                    title: "前奏铺陈与乐器音色".into(),
                    timestamp: 18,
                    part_outline: vec![
                        AiSummaryPartOutline {
                            timestamp: 18,
                            content: "木吉他分解和弦建立空间感".into(),
                        },
                        AiSummaryPartOutline {
                            timestamp: 75,
                            content: "贝斯进入并托起低频律动".into(),
                        },
                    ],
                },
                AiSummaryOutline {
                    title: "副歌推进与高潮段落".into(),
                    timestamp: 142,
                    part_outline: vec![AiSummaryPartOutline {
                        timestamp: 142,
                        content: "鼓组切入与人声情绪推向顶点".into(),
                    }],
                },
            ],
        })
    }

    async fn comments_emote_panel(
        &self,
        business: &str,
    ) -> Result<EmotePanelResult, SourceError> {
        let biz = if business.trim().is_empty() {
            "reply"
        } else {
            business.trim()
        };
        if !matches!(biz, "reply" | "dynamic") {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "表情面板 business 仅支持 reply 或 dynamic".into(),
            )));
        }
        Ok(EmotePanelResult {
            business: biz.to_owned(),
            packages: vec![
                EmotePackage {
                    id: 1,
                    name: "小黄脸".into(),
                    icon_url: Some(
                        "https://i0.hdslb.com/bfs/emote/3087d273a78ccaff4bb1e9972e2ba2a7583c9f11.png"
                            .into(),
                    ),
                    package_type: 1,
                    emotes: vec![
                        EmoteItem {
                            id: 101,
                            text: "[doge]".into(),
                            url: Some("https://i0.hdslb.com/bfs/emote/doge.png".into()),
                            size: 1,
                            is_text: false,
                        },
                        EmoteItem {
                            id: 102,
                            text: "[热词系列_妙啊]".into(),
                            url: Some("https://i0.hdslb.com/bfs/emote/miao.png".into()),
                            size: 2,
                            is_text: false,
                        },
                    ],
                },
                EmotePackage {
                    id: 4,
                    name: "颜文字".into(),
                    icon_url: Some(
                        "https://i0.hdslb.com/bfs/emote/07c5bb57e45270c139172f6a590349d1c5aa9eb9.png"
                            .into(),
                    ),
                    package_type: 4,
                    emotes: vec![
                        EmoteItem {
                            id: 2185,
                            text: "( ゜- ゜)つロ".into(),
                            url: None,
                            size: 1,
                            is_text: true,
                        },
                        EmoteItem {
                            id: 2186,
                            text: "(⌒▽⌒)".into(),
                            url: None,
                            size: 1,
                            is_text: true,
                        },
                    ],
                },
            ],
        })
    }

    async fn video_cloud_progress(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<Option<VideoCloudProgress>, SourceError> {
        if cid == 0 {
            return Ok(None);
        }
        Ok(Some(VideoCloudProgress {
            position_ms: 88_000,
            cid: Some(cid),
            finished: false,
        }))
    }

    async fn relation_tags(&self) -> Result<Vec<RelationTag>, SourceError> {
        Ok(self.relation_tags.lock().unwrap().clone())
    }

    async fn relation_tag_members(
        &self,
        tag_id: i64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        let user_tags = self.relation_user_tags.lock().unwrap().clone();
        let all_users = vec![
            SpaceRelationUser {
                mid: "10001".into(),
                name: "音乐现场".into(),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                sign: "专注高品质现场录音".into(),
                following: true,
                mutual: true,
                mtime: 1_700_050_000,
            },
            SpaceRelationUser {
                mid: "10002".into(),
                name: "城市留声机".into(),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                sign: "复古旋律收藏".into(),
                following: true,
                mutual: false,
                mtime: 1_700_040_000,
            },
        ];
        let matched: Vec<SpaceRelationUser> = all_users
            .into_iter()
            .filter(|u| {
                let assigned = user_tags.get(&u.mid);
                if tag_id == 0 {
                    assigned.is_none_or(|v| v.is_empty() || v.contains(&0))
                } else {
                    assigned.is_some_and(|v| v.contains(&tag_id))
                }
            })
            .collect();
        let pn = page.max(1);
        let ps = page_size.clamp(1, 50);
        let total = matched.len() as u64;
        let start = ((pn - 1) * ps) as usize;
        let items: Vec<_> = matched.into_iter().skip(start).take(ps as usize).collect();
        let has_more = u64::from(pn) * u64::from(ps) < total && !items.is_empty();
        Ok(SpaceRelationsPage {
            items,
            page: pn,
            total,
            has_more,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }

    async fn relation_user_tags(&self, fid: &str) -> Result<Vec<i64>, SourceError> {
        let trimmed = fid.trim();
        if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "无效的用户 mid".into(),
            )));
        }
        Ok(self
            .relation_user_tags
            .lock()
            .unwrap()
            .get(trimmed)
            .cloned()
            .unwrap_or_default())
    }

    async fn relation_set_user_tags(
        &self,
        fid: &str,
        tag_ids: &[i64],
    ) -> Result<Vec<i64>, SourceError> {
        let trimmed = fid.trim();
        if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "无效的用户 mid".into(),
            )));
        }
        let mut normalized: Vec<i64> = Vec::new();
        for &id in tag_ids {
            if !normalized.contains(&id) {
                normalized.push(id);
            }
        }
        if normalized.len() > 1 && normalized.contains(&0) {
            normalized.retain(|&id| id != 0);
        }
        if normalized.is_empty() {
            normalized.push(0);
        }
        self.relation_user_tags
            .lock()
            .unwrap()
            .insert(trimmed.to_owned(), normalized.clone());
        Ok(normalized)
    }

    async fn relation_create_tag(&self, name: &str) -> Result<RelationTag, SourceError> {
        let trimmed = name.trim();
        let len = trimmed.chars().count();
        if len == 0 || len > 16 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "分组名称需为 1 至 16 个字符".into(),
            )));
        }
        let mut tags = self.relation_tags.lock().unwrap();
        if tags.iter().any(|t| t.name == trimmed) {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 22102,
                message: "分组名已存在".into(),
            }));
        }
        let mut next_id = self.next_relation_tag_id.lock().unwrap();
        let id = *next_id;
        *next_id += 1;
        let tag = RelationTag {
            tag_id: id,
            name: trimmed.to_owned(),
            count: 0,
            tip: String::new(),
            is_special: false,
            is_default: false,
        };
        tags.push(tag.clone());
        Ok(tag)
    }

    async fn relation_rename_tag(&self, tag_id: i64, name: &str) -> Result<(), SourceError> {
        if tag_id <= 0 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "系统分组不可重命名".into(),
            )));
        }
        let trimmed = name.trim();
        let len = trimmed.chars().count();
        if len == 0 || len > 16 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "分组名称需为 1 至 16 个字符".into(),
            )));
        }
        let mut tags = self.relation_tags.lock().unwrap();
        let Some(tag) = tags.iter_mut().find(|t| t.tag_id == tag_id) else {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 22101,
                message: "分组不存在".into(),
            }));
        };
        tag.name = trimmed.to_owned();
        Ok(())
    }

    async fn relation_delete_tag(&self, tag_id: i64) -> Result<(), SourceError> {
        if tag_id <= 0 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "系统分组不可删除".into(),
            )));
        }
        let mut tags = self.relation_tags.lock().unwrap();
        let before = tags.len();
        tags.retain(|t| t.tag_id != tag_id);
        if tags.len() == before {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 22101,
                message: "分组不存在".into(),
            }));
        }
        for ids in self.relation_user_tags.lock().unwrap().values_mut() {
            ids.retain(|&id| id != tag_id);
        }
        Ok(())
    }

    async fn search_pgc(
        &self,
        keyword: &str,
        search_type: &str,
        page: u32,
    ) -> Result<SearchPgcPage, SourceError> {
        if !matches!(search_type, "media_bangumi" | "media_ft") {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(format!(
                "unsupported search_type: {search_type}"
            ))));
        }
        let needle = keyword.trim().to_lowercase();
        let catalog = if search_type == "media_bangumi" {
            vec![
                SearchPgcItem {
                    season_id: 23_850,
                    media_id: 100_850,
                    title: "经典番剧".into(),
                    org_title: "Classic Anime".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    season_type: 1,
                    season_type_name: "番剧".into(),
                    areas: "日本".into(),
                    styles: vec!["奇幻".into(), "冒险".into()],
                    pubtime: 1_520_000_000,
                    index_show: "全12话".into(),
                    ep_count: 12,
                    score: Some("9.5".into()),
                    score_users: 42_000,
                    desc: "Fixture 番剧搜索样例。".into(),
                    badge: Some("会员专享".into()),
                },
                SearchPgcItem {
                    season_id: 28_747,
                    media_id: 28_229_233,
                    title: "凡人修仙传".into(),
                    org_title: "".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    season_type: 4,
                    season_type_name: "国创".into(),
                    areas: "中国大陆".into(),
                    styles: vec!["小说改".into(), "玄幻".into()],
                    pubtime: 1_595_692_800,
                    index_show: "更新至第120话".into(),
                    ep_count: 120,
                    score: Some("9.7".into()),
                    score_users: 280_000,
                    desc: "看机智的凡人小子韩立如何稳健发展、步步为营。".into(),
                    badge: Some("出品".into()),
                },
            ]
        } else {
            vec![SearchPgcItem {
                season_id: 24_439,
                media_id: 102_392,
                title: "人生一串".into(),
                org_title: "The Story of Chuaner".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                season_type: 3,
                season_type_name: "纪录片".into(),
                areas: "中国大陆".into(),
                styles: vec!["美食".into(), "社会".into()],
                pubtime: 1_529_492_400,
                index_show: "全6集".into(),
                ep_count: 6,
                score: Some("9.8".into()),
                score_users: 150_000,
                desc: "市井烟火气，最抚凡人心。".into(),
                badge: Some("出品".into()),
            }]
        };
        let filtered: Vec<SearchPgcItem> = if needle.is_empty() {
            catalog
        } else {
            let matched: Vec<_> = catalog
                .iter()
                .filter(|item| {
                    item.title.to_lowercase().contains(&needle)
                        || item.org_title.to_lowercase().contains(&needle)
                        || item.desc.to_lowercase().contains(&needle)
                })
                .cloned()
                .collect();
            if matched.is_empty() { catalog } else { matched }
        };
        let total = filtered.len() as u64;
        Ok(SearchPgcPage {
            search_type: search_type.to_owned(),
            items: if page <= 1 { filtered } else { Vec::new() },
            page: page.max(1),
            total,
            has_more: false,
        })
    }

    async fn resolve_short_link(&self, raw_url: &str) -> Result<ResolvedShortLink, SourceError> {
        let parsed = reqwest::Url::parse(raw_url.trim())
            .map_err(|_| SourceError::Bilibili(BilibiliError::InvalidShortLink("短链格式无效".into())))?;
        validate_short_link_entry(&parsed)?;
        let seg = parsed
            .path_segments()
            .and_then(|mut s| s.find(|part| !part.is_empty()))
            .unwrap_or("");
        let target_str = if seg.eq_ignore_ascii_case("ep216794") {
            "https://www.bilibili.com/bangumi/play/ep216794?t=83&spm_id_from=333"
        } else if seg.eq_ignore_ascii_case("ss24439") {
            "https://www.bilibili.com/bangumi/play/ss24439?vd_source=abc"
        } else if seg.eq_ignore_ascii_case("live12345") {
            "https://live.bilibili.com/12345?share_source=copy"
        } else if seg.eq_ignore_ascii_case("space946974") {
            "https://space.bilibili.com/946974?from=search"
        } else if seg.eq_ignore_ascii_case("cheese123") {
            "https://www.bilibili.com/cheese/play/ep12345"
        } else {
            "https://www.bilibili.com/video/BV1FIXTURE001?p=2&t=45&vd_source=track"
        };
        let target = reqwest::Url::parse(target_str).expect("valid fixture url");
        Ok(classify_bilibili_url(&target))
    }

    async fn download_audio(
        &self,
        _video_id: &str,
        _part_id: &str,
        observer: Option<crate::source::DownloadObserver>,
    ) -> Result<Vec<u8>, SourceError> {
        if let Some(observer) = observer {
            observer(13, Some(13));
        }
        Ok(b"fixture-media".to_vec())
    }

    async fn recommended_feed(
        &self,
        category: &str,
        page: u32,
        fresh_idx: u32,
    ) -> Result<FeedPage, SourceError> {
        let all = videos();
        let start = ((page.saturating_sub(1)) * 6) as usize;
        let chart_label = match category {
            "weekly" => Some("2026第403期 12.04 - 12.10".into()),
            "rank_music" => Some("音乐区热门榜".into()),
            "rank_cover" => Some("翻唱区热门榜".into()),
            _ => None,
        };
        Ok(FeedPage {
            category: category.to_owned(),
            items: all.iter().skip(start).take(6).cloned().collect(),
            page,
            fresh_idx,
            has_more: page < 2 && category != "rank_cover",
            chart_label,
        })
    }

    async fn related_videos(&self, video_id: &str) -> Result<Vec<VideoSummary>, SourceError> {
        Ok(videos()
            .into_iter()
            .filter(|video| video.bvid != video_id)
            .take(6)
            .collect())
    }

    async fn comments_main(
        &self,
        aid: u64,
        _sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        // Reserved paging fixture: alternating numeric and opaque cursors.
        if aid == 456_789_012_345 {
            let index = match (next, offset.unwrap_or_default()) {
                (0, "") => 1,
                (0, "cursor-b") => 2,
                (3, "") => 3,
                (0, "cursor-d") => 4,
                _ => return Err(SourceError::Bilibili(BilibiliError::Api {
                    code: -400,
                    message: "错误的分页游标".into(),
                })),
            };
            return Ok(CommentsPage {
                aid,
                oid_str: aid.to_string(),
                reply_type: 1,
                total: 4,
                next: if index == 2 { 3 } else { 0 },
                next_offset: match index {
                    1 => Some("cursor-b".into()),
                    3 => Some("cursor-d".into()),
                    _ => None,
                },
                is_end: index == 4,
                pinned: None,
                items: vec![fixture_comment(980_000 + index, 0, "连续分页", false)],
            });
        }
        let pinned = fixture_comment(900_001, 0, "欢迎来到现场音乐评论区", true);
        let mut sub_reply = fixture_comment(900_003, 900_002, "回复 @乐迷小安：同感，循环了一整晚", false);
        sub_reply.member_mid = "10002".into();
        sub_reply.member_name = "吉他听众".into();
        sub_reply.mentions.insert("乐迷小安".into(), "20001".into());
        let mut item = fixture_comment(900_002, 0, "这段吉他独奏太好听了！[doge]", false);
        item.up_liked = true;
        item.emotes = vec![CommentEmote {
            text: "[doge]".into(),
            url: "https://i0.hdslb.com/bfs/emote/doge.png".into(),
            size: 1,
        }];
        item.replies_preview = vec![sub_reply];
        Ok(CommentsPage {
            aid,
            oid_str: aid.to_string(),
            reply_type: 1,
            total: 2,
            next: next + 1,
            next_offset: None,
            is_end: true,
            pinned: Some(pinned),
            items: vec![item],
        })
    }

    async fn comments_main_typed(
        &self,
        oid: u64,
        reply_type: u32,
        sort: &str,
        next: u64,
        offset: Option<&str>,
    ) -> Result<CommentsPage, SourceError> {
        if oid == 404_404 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "啥都木有".into(),
            }));
        }
        if oid == 120_002 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 12002,
                message: "评论区已关闭".into(),
            }));
        }
        if reply_type == 1 {
            return self.comments_main(oid, sort, next, offset).await;
        }
        let mut item = fixture_comment(
            910_001,
            0,
            &format!("动态评论区测试（type={reply_type}, oid={oid}）[doge]"),
            false,
        );
        item.emotes = vec![CommentEmote {
            text: "[doge]".into(),
            url: "https://i0.hdslb.com/bfs/emote/doge.png".into(),
            size: 1,
        }];
        item.pictures = fixture_pictures();
        Ok(CommentsPage {
            aid: oid,
            oid_str: oid.to_string(),
            reply_type,
            total: 1,
            next: next + 1,
            next_offset: None,
            is_end: true,
            pinned: None,
            items: vec![item],
        })
    }

    async fn comments_replies(
        &self,
        aid: u64,
        root: u64,
        page: u32,
        page_size: u32,
    ) -> Result<CommentRepliesPage, SourceError> {
        if aid == 456_789_012_345 {
            return Ok(CommentRepliesPage {
                aid,
                root: Some(fixture_comment(root, 0, "连续分页", false)),
                items: vec![fixture_comment(990_000 + u64::from(page), root, "回复分页", false)],
                page,
                page_size,
                total: 3,
                has_more: page < 3,
            });
        }
        if root == 999_999_999 {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: 12006,
                message: "没有该评论".into(),
            }));
        }
        Ok(CommentRepliesPage {
            aid,
            root: Some(fixture_comment(root, 0, "这段吉他独奏太好听了！", false)),
            items: vec![fixture_comment(900_003, root, "同感，循环了一整晚", false)],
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
            rpid: 900_999,
            root: root.unwrap_or(0),
            parent: parent.unwrap_or(0),
            member_mid: FIXTURE_USER_ID.into(),
            member_name: "喵春".into(),
            member_avatar: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            member_level: 6,
            is_up: false,
            is_pinned: false,
            message: message.to_owned(),
            emotes: Vec::new(),
            pictures: Vec::new(),
            mentions: BTreeMap::new(),
            like_count: 0,
            liked: false,
            up_liked: false,
            reply_count: 0,
            ctime: 1_700_000_100,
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
        select_like: bool,
        _target_mid: Option<&str>,
    ) -> Result<InteractResult, SourceError> {
        Ok(match action {
            "like" => InteractResult {
                action: "like".into(),
                liked: Some(true),
                coined: None,
                favorited: None,
                following: None,
                message: None,
            },
            "unlike" => InteractResult {
                action: "unlike".into(),
                liked: Some(false),
                coined: None,
                favorited: None,
                following: None,
                message: None,
            },
            "coin" => InteractResult {
                action: "coin".into(),
                liked: select_like.then_some(true),
                coined: Some(u32::from(multiply.clamp(1, 2))),
                favorited: None,
                following: None,
                message: None,
            },
            "triple" => InteractResult {
                action: "triple".into(),
                liked: Some(true),
                coined: Some(2),
                favorited: Some(true),
                following: None,
                message: None,
            },
            "follow" => InteractResult {
                action: "follow".into(),
                liked: None,
                coined: None,
                favorited: None,
                following: Some(true),
                message: None,
            },
            "unfollow" => InteractResult {
                action: "unfollow".into(),
                liked: None,
                coined: None,
                favorited: None,
                following: Some(false),
                message: None,
            },
            other => InteractResult {
                action: other.to_owned(),
                liked: None,
                coined: None,
                favorited: None,
                following: None,
                message: None,
            },
        })
    }

    async fn space_profile(&self, mid: &str) -> Result<SpaceProfile, SourceError> {
        Ok(SpaceProfile {
            mid: mid.to_owned(),
            name: if mid == FIXTURE_USER_ID { fixture_user().name } else { "音乐现场".into() },
            avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            sign: "高质量现场演出精选".into(),
            level: 6,
            fans: 128_000,
            following_count: 24,
            archive_count: 12,
            like_num: 540_000,
            top_photo: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
            following: false,
        })
    }

    async fn space_videos(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        _order: &str,
        keyword: Option<&str>,
    ) -> Result<SpaceVideosPage, SourceError> {
        let mut items = videos();
        if let Some(kw) = keyword.filter(|s| !s.trim().is_empty()) {
            items.retain(|video| video.title.contains(kw));
        }
        let total = items.len() as u64;
        let start = ((page.saturating_sub(1)) * page_size) as usize;
        let page_items: Vec<_> = items
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .collect();
        let has_more = u64::from(page) * u64::from(page_size) < total;
        Ok(SpaceVideosPage {
            mid: mid.to_owned(),
            items: page_items,
            page,
            page_size,
            total,
            has_more,
        })
    }

    async fn danmaku_list(&self, cid: u64) -> Result<Vec<DanmakuItem>, SourceError> {
        Ok(vec![
            DanmakuItem {
                id: format!("{cid}-1"),
                time_ms: 1_500,
                mode: 1,
                font_size: 25,
                color: "#ffffff".into(),
                timestamp: 1_700_000_000,
                text: "前排打卡！".into(),
            },
            DanmakuItem {
                id: format!("{cid}-2"),
                time_ms: 8_200,
                mode: 5,
                font_size: 25,
                color: "#fb7299".into(),
                timestamp: 1_700_000_010,
                text: "现场氛围拉满".into(),
            },
        ])
    }

    async fn search_hot(&self) -> Result<Vec<HotSearchItem>, SourceError> {
        Ok(vec![
            HotSearchItem {
                keyword: "周杰伦 现场".into(),
                show_name: "周杰伦 现场".into(),
                icon: None,
                position: 1,
            },
            HotSearchItem {
                keyword: "乐队现场".into(),
                show_name: "乐队现场".into(),
                icon: None,
                position: 2,
            },
        ])
    }

    async fn search_suggest(&self, term: &str) -> Result<Vec<String>, SourceError> {
        Ok(vec![
            format!("{term} 现场"),
            format!("{term} Live"),
            format!("{term} 纯享"),
        ])
    }

    async fn search_filtered_with_tid(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
    ) -> Result<SearchPage, SourceError> {
        let mut res = self.search_filtered(query, page, order, duration).await?;
        if let Some(t) = tid.filter(|&v| v > 0) {
            if t == 36 {
                res.items.truncate(2);
                res.total = res.items.len() as u64;
                res.has_more = false;
            }
        }
        Ok(res)
    }

    async fn search_filtered_with_pubtime(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
        tid: Option<u32>,
        pubtime_range: Option<&str>,
    ) -> Result<SearchPage, SourceError> {
        let mut res = self
            .search_filtered_with_tid(query, page, order, duration, tid)
            .await?;
        let cap = match pubtime_range.map(str::trim) {
            Some("1d") => Some(1),
            Some("7d") => Some(2),
            Some("180d") => Some(3),
            _ => None,
        };
        if let Some(limit) = cap
            && res.items.len() > limit
        {
            res.items.truncate(limit);
            res.total = res.items.len() as u64;
            res.has_more = false;
        }
        Ok(res)
    }

    async fn search_filtered(
        &self,
        _query: &str,
        page: u32,
        order: Option<&str>,
        duration: Option<u8>,
    ) -> Result<SearchPage, SourceError> {
        let mut all = videos();
        if let Some(bucket) = duration {
            all.retain(|item| match bucket {
                1 => item.duration_ms < 600_000,
                2 => (600_000..1_800_000).contains(&item.duration_ms),
                3 => (1_800_000..3_600_000).contains(&item.duration_ms),
                4 => item.duration_ms >= 3_600_000,
                _ => true,
            });
        }
        match order {
            Some("click") => all.sort_by(|a, b| b.play_count.cmp(&a.play_count)),
            Some("pubdate") => all.sort_by(|a, b| b.pubdate.cmp(&a.pubdate)),
            Some("dm") => all.sort_by(|a, b| b.danmaku_count.cmp(&a.danmaku_count)),
            _ => {}
        }
        let total = all.len() as u64;
        let page = page.max(1);
        let start = ((page - 1) * 6) as usize;
        let items: Vec<_> = all.into_iter().skip(start).take(6).collect();
        let has_more = u64::from(page) * 6 < total && !items.is_empty();
        Ok(SearchPage {
            items,
            page,
            total,
            has_more,
        })
    }

    async fn search_users_filtered(
        &self,
        query: &str,
        page: u32,
        order: Option<&str>,
        user_type: Option<u8>,
    ) -> Result<SearchUsersPage, SourceError> {
        let mut res = self.search_users(query, page).await?;
        if page == 1 {
            res.items.push(SearchUserItem {
                mid: "10099".into(),
                name: format!("{query} · 普通听众"),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                sign: "日常听歌".into(),
                fans: 12,
                videos: 0,
                level: 4,
                official_desc: None,
                is_live: false,
                is_following: false,
            });
        }
        match user_type.unwrap_or(0) {
            1 => res.items.retain(|u| u.videos > 0),
            2 => res.items.retain(|u| u.videos == 0),
            3 => res.items.retain(|u| u.official_desc.as_deref().is_some_and(|d| !d.is_empty())),
            _ => {}
        }
        match order.map(str::trim) {
            Some("fans") => res.items.sort_by(|a, b| b.fans.cmp(&a.fans)),
            Some("level") => res.items.sort_by(|a, b| b.level.cmp(&a.level).then(b.fans.cmp(&a.fans))),
            _ => {}
        }
        res.total = res.items.len() as u64;
        res.has_more = false;
        Ok(res)
    }

    async fn search_users(&self, query: &str, page: u32) -> Result<SearchUsersPage, SourceError> {
        let page = page.max(1);
        let items = if page == 1 {
            vec![
                SearchUserItem {
                    mid: "10001".into(),
                    name: format!("{query} · 音乐现场"),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    sign: "高质量现场演出精选".into(),
                    fans: 128_000,
                    videos: 42,
                    level: 6,
                    official_desc: Some("知名音乐UP主".into()),
                    is_live: false,
                    is_following: false,
                },
                SearchUserItem {
                    mid: "10002".into(),
                    name: "城市留声机".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    sign: "黑胶与不插电现场".into(),
                    fans: 64_500,
                    videos: 19,
                    level: 5,
                    official_desc: None,
                    is_live: true,
                    is_following: false,
                },
            ]
        } else {
            Vec::new()
        };
        Ok(SearchUsersPage {
            total: 2,
            has_more: false,
            items,
            page,
        })
    }

    async fn cloud_favorite_folders(
        &self,
        up_mid: &str,
        rid: Option<u64>,
    ) -> Result<Vec<CloudFavoriteFolder>, SourceError> {
        let folders = self.cloud_folders.lock().unwrap();
        let is_picker = rid.filter(|&v| v > 0).is_some();
        Ok(folders
            .iter()
            .filter(|folder| !is_picker || folder.ownership == "created")
            .cloned()
            .map(|mut folder| {
                if folder.ownership == "created" {
                    folder.mid = up_mid.to_owned();
                }
                if is_picker {
                    folder.cover_url = None;
                    folder.fav_state = folder.is_default;
                }
                folder
            })
            .collect())
    }

    async fn cloud_favorite_resources(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        self.cloud_favorite_resources_with_order(folder_id, page, page_size, keyword, None)
            .await
    }

    async fn cloud_favorite_resources_with_order(
        &self,
        folder_id: u64,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
        order: Option<&str>,
    ) -> Result<CloudFavoriteResourcesPage, SourceError> {
        let page = page.max(1);
        let page_size = page_size.clamp(1, 20);
        let (folder_title, all_items) = fixture_cloud_folder_items(folder_id);
        let total_folder_count = all_items.len() as u64;
        let mut filtered: Vec<CloudFavoriteVideo> =
            if let Some(kw) = keyword.map(str::trim).filter(|s| !s.is_empty()) {
                let needle = kw.to_lowercase();
                all_items
                    .into_iter()
                    .filter(|item| {
                        item.summary.title.to_lowercase().contains(&needle)
                            || item.summary.creator.to_lowercase().contains(&needle)
                    })
                    .collect()
            } else {
                all_items
            };
        match order.map(str::trim) {
            Some("view") => filtered.sort_by(|a, b| b.summary.play_count.cmp(&a.summary.play_count)),
            Some("pubtime") => filtered.sort_by(|a, b| {
                b.summary
                    .pubdate
                    .unwrap_or(0)
                    .cmp(&a.summary.pubdate.unwrap_or(0))
            }),
            _ => {}
        }
        let matched_count = filtered.len() as u64;
        let start = ((page - 1) * page_size) as usize;
        let page_items: Vec<_> = filtered
            .into_iter()
            .skip(start)
            .take(page_size as usize)
            .collect();
        let has_more =
            u64::from(page) * u64::from(page_size) < matched_count && !page_items.is_empty();
        let is_subscribed = self
            .subscribed_folders
            .lock()
            .expect("subscribed_folders lock poisoned")
            .contains(&folder_id);
        Ok(CloudFavoriteResourcesPage {
            folder_id,
            title: folder_title.into(),
            intro: Some("精选公开歌单与现场演出合集".into()),
            cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
            media_count: total_folder_count,
            is_subscribed,
            items: page_items,
            page,
            page_size,
            has_more,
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
        let mut id_guard = self.next_cloud_folder_id.lock().unwrap();
        let id = *id_guard;
        *id_guard += 1;
        let folder = CloudFavoriteFolder {
            id,
            fid: id / 100,
            mid: "10001".into(),
            title: title.trim().to_owned(),
            intro: intro
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
            media_count: 0,
            attr: if is_private { 3 } else { 2 },
            is_private,
            is_default: false,
            fav_state: false,
            ownership: "created".into(),
            owner_name: None,
        };
        self.cloud_folders.lock().unwrap().push(folder.clone());
        Ok(folder)
    }

    async fn cloud_favorite_edit(
        &self,
        folder_id: u64,
        title: &str,
        intro: Option<&str>,
        is_private: bool,
    ) -> Result<CloudFavoriteFolder, SourceError> {
        let mut folders = self.cloud_folders.lock().unwrap();
        let Some(folder) = folders.iter_mut().find(|f| f.id == folder_id) else {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "收藏夹不存在".into(),
            }));
        };
        folder.title = title.trim().to_owned();
        folder.intro = intro
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        folder.is_private = is_private;
        folder.attr = if folder.is_default {
            if is_private { 1 } else { 0 }
        } else if is_private {
            3
        } else {
            2
        };
        Ok(folder.clone())
    }

    async fn cloud_favorite_delete(&self, folder_id: u64) -> Result<(), SourceError> {
        let mut folders = self.cloud_folders.lock().unwrap();
        let before = folders.len();
        folders.retain(|f| f.id != folder_id);
        if folders.len() == before {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "收藏夹不存在".into(),
            }));
        }
        Ok(())
    }

    async fn cloud_favorite_subscribe(&self, folder_id: u64) -> Result<(), SourceError> {
        if folder_id == 0 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "收藏夹 ID 无效".into(),
            )));
        }
        self.subscribed_folders
            .lock()
            .expect("subscribed_folders lock poisoned")
            .insert(folder_id);
        Ok(())
    }

    async fn cloud_favorite_unsubscribe(&self, folder_id: u64) -> Result<(), SourceError> {
        if folder_id == 0 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "收藏夹 ID 无效".into(),
            )));
        }
        self.subscribed_folders
            .lock()
            .expect("subscribed_folders lock poisoned")
            .remove(&folder_id);
        let mut folders = self.cloud_folders.lock().unwrap();
        folders.retain(|folder| !(folder.id == folder_id && folder.ownership == "collected"));
        Ok(())
    }

    async fn cloud_favorite_clean_invalid(&self, folder_id: u64) -> Result<(), SourceError> {
        if folder_id == 0 {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "收藏夹 ID 无效".into(),
            )));
        }
        let mut folders = self.cloud_folders.lock().unwrap();
        if let Some(folder) = folders.iter_mut().find(|f| f.id == folder_id) {
            folder.media_count = folder.media_count.saturating_sub(1);
        }
        Ok(())
    }

    async fn cloud_favorite_move_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), SourceError> {
        if src_folder_id == 0 || target_folder_id == 0 || src_folder_id == target_folder_id || aids.is_empty() {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "收藏夹移动参数无效".into(),
            )));
        }
        let delta = aids.len() as u64;
        let mut folders = self.cloud_folders.lock().unwrap();
        if let Some(src) = folders.iter_mut().find(|f| f.id == src_folder_id) {
            src.media_count = src.media_count.saturating_sub(delta);
        }
        if let Some(tar) = folders.iter_mut().find(|f| f.id == target_folder_id) {
            tar.media_count = tar.media_count.saturating_add(delta);
        }
        Ok(())
    }

    async fn cloud_favorite_copy_resources(
        &self,
        src_folder_id: u64,
        target_folder_id: u64,
        aids: &[u64],
    ) -> Result<(), SourceError> {
        if src_folder_id == 0 || target_folder_id == 0 || src_folder_id == target_folder_id || aids.is_empty() {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "收藏夹复制参数无效".into(),
            )));
        }
        let delta = aids.len() as u64;
        let mut folders = self.cloud_folders.lock().unwrap();
        if let Some(tar) = folders.iter_mut().find(|f| f.id == target_folder_id) {
            tar.media_count = tar.media_count.saturating_add(delta);
        }
        Ok(())
    }

    async fn space_favorite_folders(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceFavoriteFoldersPage, SourceError> {
        let mid = mid.trim();
        if mid.is_empty() || !mid.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "UP 主 UID 格式无效".into(),
            )));
        }
        let pn = page.max(1);
        let ps = page_size.clamp(1, 20);
        if mid == "999999" {
            return Ok(SpaceFavoriteFoldersPage {
                items: Vec::new(),
                page: pn,
                total: 0,
                has_more: false,
                privacy_hidden: true,
            });
        }
        let sub_set = self
            .subscribed_folders
            .lock()
            .expect("subscribed_folders lock poisoned")
            .clone();
        let all = vec![
            CloudFavoriteFolder {
                id: 4_078_704_583,
                fid: 40_787_045,
                mid: mid.to_owned(),
                title: "精选原声与现场".into(),
                intro: Some("UP 主公开整理的高品质现场演出".into()),
                cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                media_count: 15,
                attr: 22,
                is_private: false,
                is_default: false,
                fav_state: sub_set.contains(&4_078_704_583),
                ownership: "created".into(),
                owner_name: Some("音乐现场".into()),
            },
            CloudFavoriteFolder {
                id: 3_900_000_001,
                fid: 39_000_000,
                mid: mid.to_owned(),
                title: "公开古典音乐收藏".into(),
                intro: Some("古典乐与器乐精选".into()),
                cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                media_count: 6,
                attr: 0,
                is_private: false,
                is_default: true,
                fav_state: sub_set.contains(&3_900_000_001),
                ownership: "created".into(),
                owner_name: Some("音乐现场".into()),
            },
        ];
        let total = all.len() as u64;
        let start = ((pn - 1) * ps) as usize;
        let items: Vec<_> = all.into_iter().skip(start).take(ps as usize).collect();
        let has_more = u64::from(pn) * u64::from(ps) < total && !items.is_empty();
        Ok(SpaceFavoriteFoldersPage {
            items,
            page: pn,
            total,
            has_more,
            privacy_hidden: false,
        })
    }

    async fn space_coined_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        let mid = mid.trim();
        if mid.is_empty() || !mid.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "UP 主 UID 格式无效".into(),
            )));
        }
        if mid == "999999" {
            return Ok(SpaceVideoCollectionPage {
                mid: mid.to_owned(),
                items: Vec::new(),
                privacy_hidden: true,
            });
        }
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items: videos().into_iter().take(2).collect(),
            privacy_hidden: false,
        })
    }

    async fn space_liked_videos(
        &self,
        mid: &str,
    ) -> Result<SpaceVideoCollectionPage, SourceError> {
        let mid = mid.trim();
        if mid.is_empty() || !mid.bytes().all(|b| b.is_ascii_digit()) {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "UP 主 UID 格式无效".into(),
            )));
        }
        if mid == "999999" {
            return Ok(SpaceVideoCollectionPage {
                mid: mid.to_owned(),
                items: Vec::new(),
                privacy_hidden: true,
            });
        }
        Ok(SpaceVideoCollectionPage {
            mid: mid.to_owned(),
            items: videos().into_iter().take(3).collect(),
            privacy_hidden: false,
        })
    }

    async fn send_danmaku(
        &self,
        request: &DanmakuSendRequest,
    ) -> Result<DanmakuSendResult, SourceError> {
        let dmid = format!("fixture-dm-{}-{}", request.cid, request.time_ms);
        let color = format!("#{:06x}", request.color & 0x00FF_FFFF);
        let item = DanmakuItem {
            id: dmid.clone(),
            time_ms: request.time_ms,
            mode: request.mode,
            font_size: if request.font_size == 0 { 25 } else { request.font_size },
            color,
            timestamp: 1_700_000_200,
            text: request.text.trim().to_owned(),
        };
        Ok(DanmakuSendResult {
            cid: request.cid,
            dmid,
            item,
        })
    }

    async fn subtitle_tracks(
        &self,
        bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<SubtitleTracksPage, SourceError> {
        Ok(SubtitleTracksPage {
            bvid: bvid.unwrap_or("BV1FIXTURE001").to_owned(),
            cid,
            need_login: false,
            tracks: vec![
                SubtitleTrack {
                    id: format!("fixture-{cid}-zh"),
                    lan: "zh-CN".into(),
                    lan_doc: "中文（简体）".into(),
                    is_ai: false,
                    subtitle_url: format!(
                        "https://i0.hdslb.com/bfs/subtitle/fixture-{cid}-zh-cn.json"
                    ),
                    ai_type: 0,
                    ai_status: 0,
                },
                SubtitleTrack {
                    id: format!("fixture-{cid}-ai-zh"),
                    lan: "ai-zh".into(),
                    lan_doc: "中文（自动生成）".into(),
                    is_ai: true,
                    subtitle_url: format!(
                        "https://aisubtitle.hdslb.com/bfs/ai_subtitle/fixture-{cid}-ai-zh.json"
                    ),
                    ai_type: 1,
                    ai_status: 2,
                },
            ],
            chapters: if cid == 1000 {
                vec![
                    VideoChapter {
                        title: "前奏".into(),
                        from_ms: 0,
                        to_ms: 45_000,
                        img_url: None,
                    },
                    VideoChapter {
                        title: "主歌 · 夜曲".into(),
                        from_ms: 45_000,
                        to_ms: 100_000,
                        img_url: None,
                    },
                    VideoChapter {
                        title: "副歌".into(),
                        from_ms: 100_000,
                        to_ms: 165_000,
                        img_url: None,
                    },
                    VideoChapter {
                        title: "尾奏".into(),
                        from_ms: 165_000,
                        to_ms: 240_000,
                        img_url: None,
                    },
                ]
            } else {
                Vec::new()
            },
        })
    }

    async fn video_videoshot(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
        cid: u64,
    ) -> Result<VideoShotData, SourceError> {
        if cid == 1000 {
            Ok(VideoShotData {
                available: true,
                img_x_len: 10,
                img_y_len: 10,
                img_x_size: 160,
                img_y_size: 90,
                images: vec!["https://i0.hdslb.com/bfs/videoshot/fixture-1000.jpg".into()],
                index: vec![0, 20, 40, 60, 90, 120, 150, 180, 210, 230],
            })
        } else {
            Ok(VideoShotData::default())
        }
    }

    async fn video_tags(
        &self,
        _bvid: Option<&str>,
        _aid: Option<u64>,
    ) -> Result<Vec<VideoTag>, SourceError> {
        Ok(vec![
            VideoTag {
                tag_id: 1001,
                tag_name: "原创音乐".into(),
            },
            VideoTag {
                tag_id: 1002,
                tag_name: "现场Live".into(),
            },
            VideoTag {
                tag_id: 1003,
                tag_name: "吉他指弹".into(),
            },
            VideoTag {
                tag_id: 1004,
                tag_name: "高清MV".into(),
            },
        ])
    }

    async fn fetch_subtitle_cues(&self, url: &str) -> Result<Vec<SubtitleCue>, SourceError> {
        let normalized = miaobb_native_core::infrastructure::bilibili::normalize_subtitle_fetch_url(url);
        let parsed = reqwest::Url::parse(&normalized)
            .map_err(|_| miaobb_native_core::infrastructure::bilibili::BilibiliError::InvalidSubtitleUrl)?;
        if !miaobb_native_core::infrastructure::bilibili::is_allowed_subtitle_url(&parsed, None) {
            return Err(SourceError::Bilibili(
                miaobb_native_core::infrastructure::bilibili::BilibiliError::InvalidSubtitleUrl,
            ));
        }
        let lines = [
            (0_u64, 5_200_u64, "故事的小黄花 从出生那年就飘着"),
            (5_400, 10_800, "童年的荡秋千 随记忆一直晃到现在"),
            (11_200, 16_500, "吹着前奏望着天空 我想起花瓣试着掉落"),
            (17_000, 22_400, "为你翘课的那一天 花落的那一天"),
            (22_800, 28_200, "教室的那一间 我怎么看不见"),
            (28_600, 34_000, "消失的下雨天 我好想再淋一遍"),
            (34_400, 39_800, "没想到失去的勇气我还留着"),
            (40_200, 45_000, "好想再问一遍 你会等待还是离开"),
        ];
        Ok(lines
            .into_iter()
            .enumerate()
            .map(|(index, (from_ms, to_ms, text))| SubtitleCue {
                index,
                from_ms,
                to_ms,
                text: text.into(),
            })
            .collect())
    }

    async fn delete_comment(&self, _aid: u64, _rpid: u64) -> Result<(), SourceError> {
        Ok(())
    }

    async fn following_feed(
        &self,
        offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<FollowingFeedPage, SourceError> {
        let mut items: Vec<FollowingVideoItem> = videos()
            .into_iter()
            .take(6)
            .enumerate()
            .map(|(index, summary)| FollowingVideoItem {
                dynamic_id: format!("dyn-fixture-{}", index + 1),
                pub_ts: 1_700_100_000 - index as u64 * 3_600,
                pub_time_label: format!("{}小时前", index + 1),
                summary,
            })
            .collect();
        if let Some(mid) = host_mid.map(str::trim).filter(|m| !m.is_empty()) {
            items.retain(|item| item.summary.author_id.as_deref() == Some(mid));
        }
        let has_more = offset.is_none_or(|o| o.is_empty());
        Ok(FollowingFeedPage {
            items,
            offset: if has_more { "fixture-dyn-page-2".into() } else { String::new() },
            has_more,
        })
    }

    async fn space_collections(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionsPage, SourceError> {
        let items = vec![
            SpaceCollectionSummary {
                kind: "season".into(),
                id: 5001,
                mid: mid.to_owned(),
                title: "现场合集 · 不插电精选".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                description: "精选不插电现场合集".into(),
                total: 3,
                updated_at: 1_700_100_000,
            },
            SpaceCollectionSummary {
                kind: "series".into(),
                id: 6001,
                mid: mid.to_owned(),
                title: "系列 · 幕后排练花絮".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                description: "巡演排练与幕后记录".into(),
                total: 2,
                updated_at: 1_700_080_000,
            },
        ];
        Ok(SpaceCollectionsPage {
            total: items.len() as u64,
            items,
            page,
            page_size,
            has_more: false,
        })
    }

    async fn space_collection_archives(
        &self,
        mid: &str,
        kind: &str,
        id: u64,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceCollectionArchivesPage, SourceError> {
        let items: Vec<VideoSummary> = videos()
            .into_iter()
            .take(3)
            .map(|mut v| {
                v.author_id = Some(mid.to_owned());
                v
            })
            .collect();
        let title = if kind == "series" {
            "系列 · 幕后排练花絮"
        } else {
            "现场合集 · 不插电精选"
        };
        Ok(SpaceCollectionArchivesPage {
            kind: kind.to_owned(),
            id,
            title: title.into(),
            total: items.len() as u64,
            items,
            page,
            page_size,
            has_more: false,
        })
    }

    async fn space_dynamics(
        &self,
        mid: &str,
        _offset: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(fixture_rich_dynamics(Some(mid), "all"))
    }

    async fn following_dynamic_feed(
        &self,
        feed_type: &str,
        _offset: Option<&str>,
        host_mid: Option<&str>,
    ) -> Result<DynamicFeedPage, SourceError> {
        Ok(fixture_rich_dynamics(host_mid, feed_type))
    }

    async fn dynamic_like(&self, _dynamic_id: &str, _like: bool) -> Result<(), SourceError> {
        Ok(())
    }

    async fn dynamic_detail(&self, dynamic_id: &str) -> Result<DynamicArticleDetail, SourceError> {
        let id = dynamic_id.trim();
        if id == "404404" {
            return Err(SourceError::Bilibili(BilibiliError::Api {
                code: -404,
                message: "原动态已不存在".into(),
            }));
        }
        Ok(DynamicArticleDetail {
            id: id.to_owned(),
            title: "不插电现场录制全流程记录".into(),
            author_mid: "10001".into(),
            author_name: "音乐现场".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_time_label: "2026年12月13日 20:00".into(),
            blocks: vec![
                DynamicArticleBlock::Heading {
                    text: "一、场地拾音与话筒摆位".into(),
                },
                DynamicArticleBlock::Paragraph {
                    text: "这次专场采用双大振膜心形电容搭配立体声 XY 拾音，详细回放可看 BV1FIXTURE001。".into(),
                },
                DynamicArticleBlock::Quote {
                    text: "好听的现场不是修出来的，而是演奏当下留住的空气感。".into(),
                },
                DynamicArticleBlock::List {
                    ordered: false,
                    items: vec![
                        "主唱人声：U87 直进前置".into(),
                        "箱琴拾音：12 品位 25cm 距离".into(),
                    ],
                },
                DynamicArticleBlock::Image {
                    url: "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-1.jpg".into(),
                    width: 1280,
                    height: 720,
                    caption: Some("排练室拾音机位实拍".into()),
                },
                DynamicArticleBlock::Code {
                    lang: "json".into(),
                    content: "{\"sampleRate\":48000,\"channels\":2}".into(),
                },
                DynamicArticleBlock::Divider,
            ],
            comment_id_str: Some(id.to_owned()),
            comment_type: Some(17),
            comment_count: 19,
            like_count: 92,
            liked: false,
            forward_count: 6,
            following: Some(true),
            emotes: Vec::new(),
            video: None,
            live: None,
            pgc: None,
            orig: None,
        })
    }

    async fn messages_unread(&self) -> Result<MessagesUnread, SourceError> {
        let system = u64::from(!*self.system_read.lock().unwrap());
        Ok(MessagesUnread {
            reply: 2,
            at: 1,
            like: 3,
            system,
            total: 6 + system,
        })
    }

    async fn messages_reply(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 7001,
                kind: "reply".into(),
                actor_mid: Some("10002".into()),
                actor_name: "吉他听众".into(),
                actor_avatar_url: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                extra_actors_count: 0,
                title: None,
                content: "这个现场编曲太顶了！".into(),
                source_excerpt: Some("这段吉他独奏太好听了！".into()),
                time: 1_700_200_000,
                target: Some(MessageTarget {
                    kind: "video".into(),
                    bvid: Some("BV1FIXTURE001".into()),
                    aid: Some(100_001),
                    oid_str: Some("100001".into()),
                    dynamic_id: None,
                    reply_type: Some(1),
                    rpid: Some(900_003),
                    root_rpid: Some(900_002),
                    title: "晴天 · 现场版".into(),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                    uri: Some("https://www.bilibili.com/video/BV1FIXTURE001".into()),
                    liked: false,
                }),
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }

    async fn messages_at(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 7002,
                kind: "at".into(),
                actor_mid: Some("10003".into()),
                actor_name: "城市留声机".into(),
                actor_avatar_url: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                extra_actors_count: 0,
                title: None,
                content: "@喵春 快来看这个新现场！".into(),
                source_excerpt: Some("一路向北 · Live".into()),
                time: 1_700_190_000,
                target: Some(MessageTarget {
                    kind: "video".into(),
                    bvid: Some("BV1FIXTURE002".into()),
                    aid: Some(100_002),
                    oid_str: Some("100002".into()),
                    dynamic_id: None,
                    reply_type: Some(1),
                    rpid: Some(900_010),
                    root_rpid: None,
                    title: "一路向北 · Live".into(),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                    uri: Some("https://www.bilibili.com/video/BV1FIXTURE002".into()),
                    liked: true,
                }),
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }

    async fn messages_like(
        &self,
        _cursor_id: Option<u64>,
        _cursor_time: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(MessagesPage {
            read_cursor: None,
            items: vec![MessageItem {
                id: 7003,
                kind: "like".into(),
                actor_mid: Some("10002".into()),
                actor_name: "吉他听众".into(),
                actor_avatar_url: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                extra_actors_count: 4,
                title: None,
                content: "这段吉他独奏太好听了！".into(),
                source_excerpt: Some("这段吉他独奏太好听了！".into()),
                time: 1_700_180_000,
                target: Some(MessageTarget {
                    kind: "video".into(),
                    bvid: Some("BV1FIXTURE001".into()),
                    aid: Some(100_001),
                    oid_str: Some("100001".into()),
                    dynamic_id: None,
                    reply_type: Some(1),
                    rpid: Some(900_002),
                    root_rpid: None,
                    title: "晴天 · 现场版".into(),
                    cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
                    uri: Some("https://www.bilibili.com/video/BV1FIXTURE001".into()),
                    liked: false,
                }),
            },
            MessageItem {
                id: 7009,
                kind: "like".into(),
                actor_mid: Some("10003".into()),
                actor_name: "城市留声机".into(),
                actor_avatar_url: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                extra_actors_count: 1,
                title: None,
                content: "动态评论精准定位测试".into(),
                source_excerpt: Some("今晚新歌排练完成".into()),
                time: 1_700_179_000,
                target: Some(MessageTarget {
                    kind: "dynamic".into(),
                    bvid: None,
                    aid: None,
                    oid_str: Some("9876543210123456789".into()),
                    dynamic_id: Some("9876543210123456789".into()),
                    reply_type: Some(17),
                    rpid: Some(900_088),
                    root_rpid: None,
                    title: "今晚新歌排练完成".into(),
                    cover_url: None,
                    uri: Some("https://t.bilibili.com/9876543210123456789".into()),
                    liked: false,
                }),
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }

    async fn messages_read_system(&self, cursor: u64) -> Result<(), SourceError> {
        if cursor != 9_007_199_254_740_993 {
            return Err(SourceError::NotAuthenticated);
        }
        *self.system_read.lock().unwrap() = true;
        Ok(())
    }

    async fn messages_system(
        &self,
        _cursor: Option<u64>,
    ) -> Result<MessagesPage, SourceError> {
        Ok(MessagesPage {
            read_cursor: Some(9_007_199_254_740_993),
            items: vec![MessageItem {
                id: 7004,
                kind: "system".into(),
                actor_mid: None,
                actor_name: "系统通知".into(),
                actor_avatar_url: None,
                extra_actors_count: 0,
                title: Some("账号安全提醒".into()),
                content: "欢迎使用 MiaoBili，您的登录状态正常。".into(),
                source_excerpt: None,
                time: 1_700_170_000,
                target: None,
            }],
            cursor_id: None,
            cursor_time: None,
            has_more: false,
        })
    }

    async fn weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, SourceError> {
        Ok(vec![
            WeeklySeriesIssue {
                number: 371,
                subject: "春季现场好歌精选".into(),
                name: "2026第371期 05.01 - 05.07".into(),
                label: "2026第371期 05.01 - 05.07".into(),
            },
            WeeklySeriesIssue {
                number: 370,
                subject: "深夜不插电合辑".into(),
                name: "2026第370期 04.24 - 04.30".into(),
                label: "2026第370期 04.24 - 04.30".into(),
            },
            WeeklySeriesIssue {
                number: 369,
                subject: "乐队排练室特辑".into(),
                name: "2026第369期 04.17 - 04.23".into(),
                label: "2026第369期 04.17 - 04.23".into(),
            },
        ])
    }

    async fn ranking_board_with_issue(
        &self,
        board: &str,
        page: u32,
        weekly_number: Option<u32>,
    ) -> Result<FeedPage, SourceError> {
        if board == "weekly"
            && let Some(num) = weekly_number.filter(|&n| n > 0)
        {
            if num == 99_999 {
                return Err(SourceError::Bilibili(BilibiliError::Api {
                    code: -404,
                    message: "weekly issue not found".into(),
                }));
            }
            let mut feed = self.ranking_board(board, page).await?;
            feed.chart_label = Some(format!("第 {num} 期 往期精选"));
            return Ok(feed);
        }
        self.ranking_board(board, page).await
    }

    async fn ranking_board(&self, board: &str, page: u32) -> Result<FeedPage, SourceError> {
        let mut items = videos();
        if board == "precious" {
            for (idx, item) in items.iter_mut().enumerate() {
                item.editorial_note = Some(format!("入站必刷精选 · 经典现场 #{}", idx + 1));
            }
        }
        let label = match board {
            "precious" => "入站必刷",
            "weekly" => "每周必看 · 第 300 期",
            "rank_all" => "全站排行榜",
            "rank_anime" => "动画排行榜",
            "rank_music" => "音乐区热门榜",
            "rank_game" => "游戏排行榜",
            "rank_knowledge" => "知识排行榜",
            "rank_tech" => "科技排行榜",
            "rank_life" => "生活排行榜",
            "rank_food" => "美食排行榜",
            "rank_kichiku" => "鬼畜排行榜",
            "rank_cinephile" => "影视排行榜",
            "rank_doc" => "纪录片排行榜",
            _ => "热门综合",
        };
        Ok(FeedPage {
            category: board.to_owned(),
            items,
            page: page.max(1),
            fresh_idx: page.max(1),
            has_more: false,
            chart_label: Some(label.into()),
        })
    }

    async fn live_popular(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        Ok(LiveRoomsPage {
            items: vec![
                LiveRoomSummary {
                    room_id: 21_452_505,
                    uid: "10001".into(),
                    title: "不插电吉他弹唱直播间".into(),
                    uname: "音乐现场".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    online: 42_500,
                    area_name: "音乐现场".into(),
                    parent_area_name: "娱乐".into(),
                    live_status: 1,
                },
                LiveRoomSummary {
                    room_id: 22_637_261,
                    uid: "10002".into(),
                    title: "深夜爵士黑胶电台".into(),
                    uname: "城市留声机".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    online: 18_900,
                    area_name: "电台".into(),
                    parent_area_name: "电台".into(),
                    live_status: 1,
                },
            ],
            page: page.max(1),
            has_more: false,
        })
    }

    async fn live_followed(&self, page: u32) -> Result<LiveRoomsPage, SourceError> {
        let mut popular = self.live_popular(page).await?;
        popular.items.truncate(1);
        Ok(popular)
    }

    async fn live_room_detail(&self, room_id: u64) -> Result<LiveRoomDetail, SourceError> {
        Ok(LiveRoomDetail {
            room_id,
            short_id: if room_id == 21_452_505 { 101 } else { 0 },
            uid: "10001".into(),
            title: "不插电吉他弹唱直播间".into(),
            uname: "音乐现场".into(),
            avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
            keyframe_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
            area_name: "音乐现场".into(),
            online: 42_500,
            live_status: 1,
            description: "每晚八点准时不插电现场演出。".into(),
            live_start_ts: Some(1_730_000_000),
            following: Some(true),
        })
    }

    async fn live_play_info(
        &self,
        room_id: u64,
        qn: Option<u32>,
    ) -> Result<LivePlayInfo, SourceError> {
        let current_qn = qn.filter(|&v| v > 0).unwrap_or(10_000);
        Ok(LivePlayInfo {
            room_id,
            current_qn,
            accept_qn: vec![
                LiveQualityOption {
                    qn: 10_000,
                    label: "原画".into(),
                },
                LiveQualityOption {
                    qn: 400,
                    label: "蓝光".into(),
                },
                LiveQualityOption {
                    qn: 250,
                    label: "超清".into(),
                },
            ],
            stream_kind: "hls-fmp4".into(),
            urls: if room_id == 7_734_200 {
                vec![
                    format!("https://d1--cn-gotcha204-4.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                    format!("https://d1--cn-gotcha209.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                    format!("https://d1--cn-gotcha04.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                    format!("https://d1--cn-gotcha208b.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                ]
            } else {
                vec![
                    format!("https://d1--cn-gotcha01.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                    format!("https://d1--cn-gotcha04.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                ]
            },
            candidates: if room_id == 7_734_200 {
                vec![
                    LivePlayCandidate {
                        stream_kind: "hls-fmp4".into(),
                        codec: "avc".into(),
                        urls: vec![
                            format!("https://d1--cn-gotcha204-4.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                            format!("https://d1--cn-gotcha209.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                            format!("https://d1--cn-gotcha04.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                            format!("https://d1--cn-gotcha208b.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                        ],
                    },
                    LivePlayCandidate {
                        stream_kind: "hls-ts".into(),
                        codec: "avc".into(),
                        urls: vec![
                            format!("https://d1--cn-gotcha01.bilivideo.com/live-bvc/{room_id}/ts.m3u8"),
                            format!("https://d1--cn-gotcha02.bilivideo.com/live-bvc/{room_id}/ts.m3u8"),
                        ],
                    },
                    LivePlayCandidate {
                        stream_kind: "hls-fmp4".into(),
                        codec: "hevc".into(),
                        urls: vec![
                            format!("https://d1--cn-gotcha03.bilivideo.com/live-bvc/{room_id}/hevc.m3u8"),
                        ],
                    },
                ]
            } else {
                vec![
                    LivePlayCandidate {
                        stream_kind: "hls-fmp4".into(),
                        codec: "avc".into(),
                        urls: vec![
                            format!("https://d1--cn-gotcha01.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                            format!("https://d1--cn-gotcha04.bilivideo.com/live-bvc/{room_id}/index.m3u8"),
                        ],
                    },
                    LivePlayCandidate {
                        stream_kind: "hls-ts".into(),
                        codec: "avc".into(),
                        urls: vec![
                            format!("https://d1--cn-gotcha208b.bilivideo.com/live-bvc/{room_id}/ts.m3u8"),
                        ],
                    },
                ]
            },
        })
    }

    async fn live_danmu_info(&self, room_id: u64) -> Result<LiveDanmuInfo, SourceError> {
        Ok(LiveDanmuInfo {
            room_id,
            uid: 10001,
            token: "fixture-live-danmu-token".into(),
            buvid: "fixture-buvid3".into(),
            hosts: vec![LiveDanmuHost {
                host: "broadcastlv.chat.bilibili.com".into(),
                port: 2243,
                wss_port: 443,
                ws_port: 2244,
            }],
        })
    }

    async fn live_send_danmaku(
        &self,
        _room_id: u64,
        _msg: &str,
        _color: Option<u32>,
        _mode: Option<u8>,
    ) -> Result<(), SourceError> {
        Ok(())
    }

    async fn report_heartbeat(
        &self,
        _bvid: &str,
        _aid: Option<u64>,
        _cid: u64,
        _played_time_sec: i64,
        _ended: bool,
    ) -> Result<bool, SourceError> {
        Ok(true)
    }

    async fn following_portal(&self) -> Result<Vec<FollowingUp>, SourceError> {
        Ok(self.following_portal_full().await?.ups)
    }

    async fn following_portal_full(&self) -> Result<FollowingPortalResult, SourceError> {
        Ok(FollowingPortalResult {
            ups: vec![
                FollowingUp {
                    mid: "10001".into(),
                    name: "音乐现场".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    has_update: true,
                },
                FollowingUp {
                    mid: "10002".into(),
                    name: "城市留声机".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    has_update: false,
                },
            ],
            live_users: vec![
                FollowingLiveUser {
                    mid: "10001".into(),
                    name: "音乐现场".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    room_id: 21_452_505,
                    title: "深夜不插电木吉他弹唱".into(),
                },
                FollowingLiveUser {
                    mid: "10002".into(),
                    name: "城市留声机".into(),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    room_id: 22_637_261,
                    title: "黑胶唱片机爵士专场".into(),
                },
            ],
        })
    }

    async fn watch_later_list(&self) -> Result<WatchLaterPage, SourceError> {
        if *self.watch_later_cleared.lock().unwrap() {
            return Ok(WatchLaterPage {
                total: 0,
                items: Vec::new(),
            });
        }
        let all = videos();
        let items = vec![
            WatchLaterItem {
                summary: all[0].clone(),
                part_id: Some("1000".into()),
                progress_ms: 90_000,
                progress_percent: 37,
                watched: false,
                add_at: 1_700_050_000,
                invalid: false,
            },
            WatchLaterItem {
                summary: all[1].clone(),
                part_id: Some("1000".into()),
                progress_ms: all[1].duration_ms,
                progress_percent: 100,
                watched: true,
                add_at: 1_700_040_000,
                invalid: false,
            },
        ];
        Ok(WatchLaterPage {
            total: items.len() as u64,
            items,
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

    async fn watch_later_clear_all(&self) -> Result<(), SourceError> {
        *self.watch_later_cleared.lock().unwrap() = true;
        Ok(())
    }

    async fn cloud_history_list(
        &self,
        max: Option<u64>,
        view_at: Option<u64>,
        page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        self.cloud_history_list_filtered("archive", max, view_at, None, page_size)
            .await
    }

    async fn cloud_history_list_filtered(
        &self,
        history_type: &str,
        max: Option<u64>,
        _view_at: Option<u64>,
        _cursor_business: Option<&str>,
        _page_size: u32,
    ) -> Result<CloudHistoryPage, SourceError> {
        if max.is_some_and(|m| m > 0) {
            return Ok(CloudHistoryPage {
                items: Vec::new(),
                max: 0,
                view_at: 0,
                cursor_business: String::new(),
                has_more: false,
            });
        }
        let target = match history_type.trim() {
            "archive" => "archive",
            "pgc" => "pgc",
            "live" => "live",
            _ => "all",
        };
        let items: Vec<CloudHistoryItem> = self
            .cloud_history
            .lock()
            .unwrap()
            .iter()
            .filter(|item| target == "all" || item.business == target)
            .cloned()
            .collect();
        let last_view_at = items.last().map_or(0, |item| item.watched_at);
        let last_biz = items.last().map(|item| item.business.clone()).unwrap_or_default();
        Ok(CloudHistoryPage {
            items,
            max: 100_002,
            view_at: last_view_at,
            cursor_business: last_biz,
            has_more: false,
        })
    }

    async fn cloud_history_search(
        &self,
        keyword: &str,
        business: &str,
        page: u32,
        _page_size: u32,
    ) -> Result<CloudHistorySearchPage, SourceError> {
        let trimmed = keyword.trim();
        if trimmed.is_empty() {
            return Err(SourceError::Bilibili(BilibiliError::InvalidInput(
                "搜索关键词不能为空".into(),
            )));
        }
        let biz = match business.trim() {
            "archive" => "archive",
            "pgc" => "pgc",
            "live" => "live",
            _ => "all",
        };
        let needle = trimmed.to_lowercase();
        let items: Vec<CloudHistoryItem> = self
            .cloud_history
            .lock()
            .unwrap()
            .iter()
            .filter(|item| biz == "all" || item.business == biz)
            .filter(|item| {
                item.title.to_lowercase().contains(&needle)
                    || item.author_name.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
        Ok(CloudHistorySearchPage {
            keyword: trimmed.to_owned(),
            business: biz.to_owned(),
            items: if page <= 1 { items } else { Vec::new() },
            page: page.max(1),
            has_more: false,
        })
    }

    async fn cloud_history_remove(&self, aid: u64) -> Result<(), SourceError> {
        self.cloud_history_remove_kid(&format!("archive_{aid}")).await
    }

    async fn cloud_history_remove_kid(&self, kid: &str) -> Result<(), SourceError> {
        let normalized = normalize_history_kid(kid)?;
        self.cloud_history
            .lock()
            .unwrap()
            .retain(|item| item.kid != normalized);
        Ok(())
    }

    async fn cloud_history_clear(&self) -> Result<(), SourceError> {
        self.cloud_history.lock().unwrap().clear();
        Ok(())
    }

    async fn cloud_history_shadow_get(&self) -> Result<bool, SourceError> {
        Ok(*self.cloud_history_paused.lock().unwrap())
    }

    async fn cloud_history_shadow_set(&self, paused: bool) -> Result<bool, SourceError> {
        *self.cloud_history_paused.lock().unwrap() = paused;
        Ok(paused)
    }

    async fn search_live_rooms(
        &self,
        keyword: &str,
        page: u32,
    ) -> Result<SearchLiveRoomsPage, SourceError> {
        let needle = keyword.trim().to_lowercase();
        let catalog = vec![
            SearchLiveRoomItem {
                room_id: 22_637_261,
                uid: "20088".into(),
                title: "深夜钢琴即兴直播".into(),
                uname: "星夜乐坊".into(),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                online: 48_200,
                cate_name: "虚拟日常".into(),
                live_status: 1,
            },
            SearchLiveRoomItem {
                room_id: 22_637_262,
                uid: "20089".into(),
                title: "吉他指弹教学直播间".into(),
                uname: "木吉他小栈".into(),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                online: 12_400,
                cate_name: "音乐现场".into(),
                live_status: 0,
            },
        ];
        let matched: Vec<_> = if needle.is_empty() {
            catalog.clone()
        } else {
            let m: Vec<_> = catalog
                .iter()
                .filter(|r| {
                    r.title.to_lowercase().contains(&needle)
                        || r.uname.to_lowercase().contains(&needle)
                        || r.cate_name.to_lowercase().contains(&needle)
                })
                .cloned()
                .collect();
            if m.is_empty() { catalog } else { m }
        };
        let total = matched.len() as u64;
        Ok(SearchLiveRoomsPage {
            items: if page <= 1 { matched } else { Vec::new() },
            page: page.max(1),
            total,
            has_more: false,
        })
    }

    async fn live_areas(&self) -> Result<Vec<LiveParentArea>, SourceError> {
        Ok(vec![
            LiveParentArea {
                id: 1,
                name: "娱乐".into(),
                sub_areas: vec![
                    LiveSubArea { id: 145, parent_id: 1, name: "颜值".into(), hot: true },
                    LiveSubArea { id: 190, parent_id: 1, name: "唱见电台".into(), hot: false },
                ],
            },
            LiveParentArea {
                id: 2,
                name: "网游".into(),
                sub_areas: vec![
                    LiveSubArea { id: 86, parent_id: 2, name: "英雄联盟".into(), hot: true },
                    LiveSubArea { id: 329, parent_id: 2, name: "无畏契约".into(), hot: true },
                    LiveSubArea { id: 87, parent_id: 2, name: "守望先锋".into(), hot: false },
                ],
            },
            LiveParentArea { id: 3, name: "手游".into(), sub_areas: Vec::new() },
            LiveParentArea { id: 5, name: "电台".into(), sub_areas: Vec::new() },
            LiveParentArea { id: 6, name: "单机游戏".into(), sub_areas: Vec::new() },
            LiveParentArea {
                id: 9,
                name: "虚拟主播".into(),
                sub_areas: vec![
                    LiveSubArea { id: 371, parent_id: 9, name: "虚拟日常".into(), hot: true },
                    LiveSubArea { id: 745, parent_id: 9, name: "虚拟Singer".into(), hot: true },
                ],
            },
            LiveParentArea { id: 10, name: "生活".into(), sub_areas: Vec::new() },
            LiveParentArea { id: 11, name: "知识".into(), sub_areas: Vec::new() },
            LiveParentArea { id: 13, name: "赛事".into(), sub_areas: Vec::new() },
        ])
    }

    async fn live_popular_by_area_and_sub(
        &self,
        page: u32,
        parent_area_id: u32,
        area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        if parent_area_id == 0 {
            return self.live_popular(page).await;
        }
        if area_id == 0 {
            return self.live_popular_by_area(page, parent_area_id).await;
        }
        let area_name = match area_id {
            86 => "英雄联盟",
            329 => "无畏契约",
            87 => "守望先锋",
            371 => "虚拟日常",
            745 => "虚拟Singer",
            145 => "颜值",
            _ => "热门细分区",
        };
        Ok(LiveRoomsPage {
            items: if page <= 1 {
                vec![LiveRoomSummary {
                    room_id: 400_000 + u64::from(area_id),
                    uid: "20100".into(),
                    title: format!("{area_name}细分区精选直播间"),
                    uname: format!("{area_name}主播"),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    online: 38_000,
                    area_name: area_name.into(),
                    parent_area_name: if parent_area_id == 2 { "网游" } else { "分区" }.into(),
                    live_status: 1,
                }]
            } else {
                Vec::new()
            },
            page: page.max(1),
            has_more: false,
        })
    }

    async fn live_popular_by_area(
        &self,
        page: u32,
        parent_area_id: u32,
    ) -> Result<LiveRoomsPage, SourceError> {
        if parent_area_id == 0 {
            return self.live_popular(page).await;
        }
        let (parent_name, area_name) = match parent_area_id {
            2 => ("网游", "英雄联盟"),
            9 => ("虚拟主播", "虚拟日常"),
            1 => ("娱乐", "颜值"),
            _ => ("生活", "日常"),
        };
        Ok(LiveRoomsPage {
            items: if page <= 1 {
                vec![LiveRoomSummary {
                    room_id: 300_000 + u64::from(parent_area_id),
                    uid: "20099".into(),
                    title: format!("{parent_name}分区热门直播间"),
                    uname: format!("{parent_name}主播"),
                    avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                    cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                    online: 25_000,
                    area_name: area_name.into(),
                    parent_area_name: parent_name.into(),
                    live_status: 1,
                }]
            } else {
                Vec::new()
            },
            page: page.max(1),
            has_more: false,
        })
    }

    async fn space_followings(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
        keyword: Option<&str>,
    ) -> Result<SpaceRelationsPage, SourceError> {
        if mid.trim() == "999999" {
            return Ok(SpaceRelationsPage {
                items: Vec::new(),
                page: page.max(1),
                total: 0,
                has_more: false,
                privacy_hidden: true,
                limited_by_privacy: false,
            });
        }
        if mid.trim() != "10001" && page > 5 {
            return Ok(SpaceRelationsPage {
                items: Vec::new(),
                page,
                total: 0,
                has_more: false,
                privacy_hidden: false,
                limited_by_privacy: true,
            });
        }
        let all = vec![
            SpaceRelationUser {
                mid: "10002".into(),
                name: "城市留声机".into(),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                sign: "记录每一段城市旋律".into(),
                following: true,
                mutual: true,
                mtime: 1_700_040_000,
            },
            SpaceRelationUser {
                mid: "10003".into(),
                name: "深夜放映室".into(),
                avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
                sign: "精选电影与纪录片解析".into(),
                following: true,
                mutual: false,
                mtime: 1_700_030_000,
            },
        ];
        let filtered: Vec<_> = if let Some(kw) = keyword.map(str::trim).filter(|s| !s.is_empty()) {
            let needle = kw.to_lowercase();
            all.into_iter()
                .filter(|u| u.name.to_lowercase().contains(&needle))
                .collect()
        } else {
            all
        };
        let total = filtered.len() as u64;
        let pn = page.max(1);
        let ps = page_size.clamp(1, 50);
        let start = ((pn - 1) * ps) as usize;
        let items: Vec<_> = filtered.into_iter().skip(start).take(ps as usize).collect();
        Ok(SpaceRelationsPage {
            has_more: u64::from(pn) * u64::from(ps) < total && !items.is_empty(),
            items,
            page: pn,
            total,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }

    async fn space_followers(
        &self,
        mid: &str,
        page: u32,
        page_size: u32,
    ) -> Result<SpaceRelationsPage, SourceError> {
        if mid.trim() == "999999" {
            return Ok(SpaceRelationsPage {
                items: Vec::new(),
                page: page.max(1),
                total: 0,
                has_more: false,
                privacy_hidden: true,
                limited_by_privacy: false,
            });
        }
        let all = vec![SpaceRelationUser {
            mid: "20001".into(),
            name: "热心观众A".into(),
            avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            sign: "每日打卡".into(),
            following: false,
            mutual: false,
            mtime: 1_700_050_000,
        }];
        let total = all.len() as u64;
        let pn = page.max(1);
        let ps = page_size.clamp(1, 50);
        let start = ((pn - 1) * ps) as usize;
        let items: Vec<_> = all.into_iter().skip(start).take(ps as usize).collect();
        Ok(SpaceRelationsPage {
            has_more: u64::from(pn) * u64::from(ps) < total && !items.is_empty(),
            items,
            page: pn,
            total,
            privacy_hidden: false,
            limited_by_privacy: false,
        })
    }

    fn session(&self) -> Option<String> {
        Some("SESSDATA=fixture; bili_jct=fixture-csrf".into())
    }

    fn logout(&self) {}
}

fn fixture_wav(seconds: usize) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 44_100;
    const CHANNELS: u16 = 2;
    const BITS_PER_SAMPLE: u16 = 16;
    let samples = vec![0_u8; SAMPLE_RATE as usize * CHANNELS as usize * 2 * seconds];
    let size = 36 + samples.len() as u32;
    let mut wav = Vec::with_capacity(44 + samples.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&size.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&CHANNELS.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * CHANNELS as u32 * 2).to_le_bytes());
    wav.extend_from_slice(&(CHANNELS * 2).to_le_bytes());
    wav.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

fn fixture_user() -> SourceUser {
    SourceUser {
        id: FIXTURE_USER_ID.into(),
        name: "喵春".into(),
        avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
    }
}

pub fn source() -> Arc<dyn SourceAdapter> {
    Arc::new(FixtureSource::new(None))
}

pub fn source_at(directory: &std::path::Path) -> Arc<dyn SourceAdapter> {
    Arc::new(FixtureSource::new(Some(directory.join("fixture-media.mp4"))))
}

fn fixture_season() -> VideoSeason {
    let all = videos();
    VideoSeason {
        season_id: 9_765_160,
        title: "经典现场合集".into(),
        cover_url: Some("https://i0.hdslb.com/bfs/archive/fixture.jpg".into()),
        ep_count: 4,
        sections: vec![
            VideoSeasonSection {
                section_id: 101,
                title: "第一辑 · 抒情现场".into(),
                episodes: vec![
                    VideoSeasonEpisode {
                        ep_id: 1,
                        aid: all[0].aid.unwrap_or(100_001),
                        bvid: all[0].bvid.clone(),
                        cid: 1000,
                        title: all[0].title.clone(),
                        duration_ms: all[0].duration_ms,
                        cover_url: all[0].cover_url.clone(),
                        badge: None,
                        is_pgc: false,
                    },
                    VideoSeasonEpisode {
                        ep_id: 2,
                        aid: all[1].aid.unwrap_or(100_002),
                        bvid: all[1].bvid.clone(),
                        cid: 1000,
                        title: all[1].title.clone(),
                        duration_ms: all[1].duration_ms,
                        cover_url: all[1].cover_url.clone(),
                        badge: None,
                        is_pgc: false,
                    },
                ],
            },
            VideoSeasonSection {
                section_id: 102,
                title: "第二辑 · 乐队安可".into(),
                episodes: vec![
                    VideoSeasonEpisode {
                        ep_id: 3,
                        aid: all[2].aid.unwrap_or(100_003),
                        bvid: all[2].bvid.clone(),
                        cid: 1000,
                        title: all[2].title.clone(),
                        duration_ms: all[2].duration_ms,
                        cover_url: all[2].cover_url.clone(),
                        badge: None,
                        is_pgc: false,
                    },
                    VideoSeasonEpisode {
                        ep_id: 4,
                        aid: all[3].aid.unwrap_or(100_004),
                        bvid: all[3].bvid.clone(),
                        cid: 1000,
                        title: all[3].title.clone(),
                        duration_ms: all[3].duration_ms,
                        cover_url: all[3].cover_url.clone(),
                        badge: None,
                        is_pgc: false,
                    },
                ],
            },
        ],
    }
}

fn fixture_cloud_folder_items(folder_id: u64) -> (&'static str, Vec<CloudFavoriteVideo>) {
    if folder_id == 3_709_891_228 {
        let items: Vec<CloudFavoriteVideo> = videos()
            .into_iter()
            .take(2)
            .enumerate()
            .map(|(index, summary)| CloudFavoriteVideo {
                summary,
                invalid: false,
                fav_time: Some(1_700_050_000 + index as u64 * 60),
            })
            .collect();
        return ("深夜不插电", items);
    }

    let mut items: Vec<CloudFavoriteVideo> = videos()
        .into_iter()
        .enumerate()
        .map(|(index, summary)| CloudFavoriteVideo {
            summary,
            invalid: false,
            fav_time: Some(1_700_000_000 + index as u64 * 60),
        })
        .collect();
    // Append 2 additional acoustic/jazz live entries + 1 invalid item so default folder has 15 items (>= 12 threshold).
    for (extra_idx, (bvid, title, creator, aid)) in [
        (
            "BV1FIXTURE013",
            "Midnight Jazz · Acoustic Session",
            "城市留声机",
            100_013_u64,
        ),
        (
            "BV1FIXTURE014",
            "星晴 · Unplugged Piano Cover",
            "BlueNote Studio",
            100_014_u64,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        items.push(CloudFavoriteVideo {
            summary: VideoSummary {
                bvid: bvid.into(),
                title: title.into(),
                creator: creator.into(),
                duration_ms: 265_000 + extra_idx as u64 * 12_000,
                play_count: 420_000 - extra_idx as u64 * 35_000,
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                aid: Some(aid),
                author_id: Some(format!("{}", 10_010 + extra_idx)),
                author_avatar: Some("https://i0.hdslb.com/fixture-avatar.jpg".into()),
                danmaku_count: Some(180 + extra_idx as u64 * 20),
                pubdate: Some(1_701_000_000 + extra_idx as u64 * 86_400),
                rcmd_reason: None,
                editorial_note: None,
            },
            invalid: false,
            fav_time: Some(1_700_100_000 + extra_idx as u64 * 60),
        });
    }
    items.push(CloudFavoriteVideo {
        summary: VideoSummary {
            bvid: "BV1EXPIRED000".into(),
            title: "已失效视频".into(),
            creator: "已注销".into(),
            duration_ms: 0,
            play_count: 0,
            cover_url: String::new(),
            aid: Some(999_999),
            author_id: None,
            author_avatar: None,
            danmaku_count: None,
            pubdate: None,
            rcmd_reason: None,
            editorial_note: None,
        },
        invalid: true,
        fav_time: Some(1_699_000_000),
    });
    ("默认收藏夹", items)
}

fn fixture_rich_dynamics(host_mid: Option<&str>, feed_type: &str) -> DynamicFeedPage {
    let mid = host_mid.unwrap_or("10001");
    let first_video = videos().into_iter().next().unwrap();
    let mut all = vec![
        DynamicFeedItem {
            id: "dyn-av-1".into(),
            kind: "av".into(),
            author_mid: mid.to_owned(),
            author_name: "音乐现场".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_ts: 1_700_200_000,
            pub_time_label: "1小时前".into(),
            text: "今晚新上传的完整现场版！".into(),
            emotes: Vec::new(),
            title: None,
            video: Some(first_video),
            images: Vec::new(),
            live: None,
            pgc: None,
            has_full_article: false,
            forward_count: 12,
            comment_count: 34,
            like_count: 188,
            liked: false,
            orig: None,
            comment_id_str: Some("100001".into()),
            comment_type: Some(1),
        },
        DynamicFeedItem {
            id: "dyn-draw-2".into(),
            kind: "draw".into(),
            author_mid: mid.to_owned(),
            author_name: "音乐现场".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_ts: 1_700_180_000,
            pub_time_label: "3小时前".into(),
            text: "彩排现场图集来啦[doge]".into(),
            emotes: vec![CommentEmote {
                text: "[doge]".into(),
                url: "https://i0.hdslb.com/bfs/emote/doge.png".into(),
                size: 1,
            }],
            title: Some("彩排花絮".into()),
            video: None,
            images: vec![
                DynamicImage {
                    url: "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-1.jpg".into(),
                    width: 1280,
                    height: 720,
                },
                DynamicImage {
                    url: "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-2.jpg".into(),
                    width: 1280,
                    height: 720,
                },
            ],
            live: None,
            pgc: None,
            has_full_article: true,
            forward_count: 5,
            comment_count: 19,
            like_count: 92,
            liked: true,
            orig: None,
            comment_id_str: Some("300011".into()),
            comment_type: Some(11),
        },
        DynamicFeedItem {
            id: "dyn-fwd-3".into(),
            kind: "forward".into(),
            author_mid: mid.to_owned(),
            author_name: "音乐现场".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_ts: 1_700_160_000,
            pub_time_label: "昨天".into(),
            text: "这条动态原内容已删除".into(),
            emotes: Vec::new(),
            title: None,
            video: None,
            images: Vec::new(),
            live: None,
            pgc: None,
            has_full_article: false,
            forward_count: 1,
            comment_count: 3,
            like_count: 15,
            liked: false,
            orig: Some(Box::new(DynamicOriginItem {
                deleted: true,
                deleted_reason: Some("原动态已失效".into()),
                id: "dyn-gone-0".into(),
                kind: "word".into(),
                author_mid: String::new(),
                author_name: String::new(),
                text: String::new(),
                emotes: Vec::new(),
                video: None,
                images: Vec::new(),
                live: None,
                pgc: None,
                has_full_article: false,
            })),
            comment_id_str: Some("1029384756192837465".into()),
            comment_type: Some(17),
        },
        DynamicFeedItem {
            id: "dyn-word-4".into(),
            kind: "word".into(),
            author_mid: mid.to_owned(),
            author_name: "音乐现场".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_ts: 1_700_140_000,
            pub_time_label: "2天前".into(),
            text: "周末巡演歌单征集，欢迎在评论区留言！".into(),
            emotes: Vec::new(),
            title: None,
            video: None,
            images: Vec::new(),
            live: None,
            pgc: None,
            has_full_article: false,
            forward_count: 2,
            comment_count: 45,
            like_count: 77,
            liked: false,
            orig: None,
            comment_id_str: Some("1029384756192837466".into()),
            comment_type: Some(17),
        },
    ];
    if mid == "19001" {
        all.push(DynamicFeedItem {
            id: "190010001".into(),
            kind: "live".into(),
            author_mid: mid.to_owned(),
            author_name: "音乐现场".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_ts: 1_700_210_000,
            pub_time_label: "刚刚".into(),
            text: "正在直播中，欢迎进房间点歌！".into(),
            emotes: Vec::new(),
            title: None,
            video: None,
            images: Vec::new(),
            live: Some(DynamicLiveCard {
                room_id: 21_452_505,
                title: "不插电吉他弹唱直播间".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                area_name: "音乐现场".into(),
                live_status: 1,
                online: 42_500,
                watched_text: "4.2万人看过".into(),
            }),
            pgc: None,
            has_full_article: false,
            forward_count: 0,
            comment_count: 8,
            like_count: 35,
            liked: false,
            orig: None,
            comment_id_str: Some("190010001".into()),
            comment_type: Some(17),
        });
        all.push(DynamicFeedItem {
            id: "190010002".into(),
            kind: "pgc".into(),
            author_mid: mid.to_owned(),
            author_name: "哔哩哔哩纪录片".into(),
            author_avatar_url: "https://i0.hdslb.com/fixture-avatar.jpg".into(),
            pub_ts: 1_700_205_000,
            pub_time_label: "30分钟前".into(),
            text: "第 1 集正式上线！".into(),
            emotes: Vec::new(),
            title: None,
            video: None,
            images: Vec::new(),
            live: None,
            pgc: Some(DynamicPgcCard {
                ep_id: Some(216_794),
                season_id: Some(24_439),
                title: "人生一串 第 1 集 无肉不欢".into(),
                cover_url: "https://i0.hdslb.com/bfs/archive/fixture.jpg".into(),
                badge: "纪录片".into(),
                play_text: "120.4万播放".into(),
                duration_text: "31:09".into(),
            }),
            has_full_article: false,
            forward_count: 10,
            comment_count: 66,
            like_count: 520,
            liked: false,
            orig: None,
            comment_id_str: Some("190010002".into()),
            comment_type: Some(17),
        });
    }
    let items = all
        .into_iter()
        .filter(|item| match feed_type {
            "video" => item.kind == "av",
            "draw" => item.kind == "draw" || item.kind == "word",
            _ => true,
        })
        .collect();
    DynamicFeedPage {
        items,
        offset: "fixture-dyn-next".into(),
        has_more: false,
    }
}

