use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSummary {
    pub bvid: String,
    pub title: String,
    pub creator: String,
    pub duration_ms: u64,
    pub play_count: u64,
    pub cover_url: String,
    pub aid: Option<u64>,
    pub author_id: Option<String>,
    pub author_avatar: Option<String>,
    pub danmaku_count: Option<u64>,
    pub pubdate: Option<u64>,
    pub rcmd_reason: Option<String>,
    pub editorial_note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoStats {
    pub view: u64,
    pub like: u64,
    pub coin: u64,
    pub favorite: u64,
    pub reply: u64,
    pub danmaku: u64,
    pub share: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoRelation {
    pub liked: bool,
    pub coined: u32,
    pub favorited: bool,
    pub following: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchPage {
    pub items: Vec<VideoSummary>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoPart {
    pub cid: u64,
    pub page: u32,
    pub title: String,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcMeta {
    pub season_id: u64,
    pub ep_id: u64,
    #[serde(default)]
    pub media_id: u64,
    /// 1=番剧, 2=电影, 3=纪录片, 4=国创, 5=电视剧, 7=综艺
    #[serde(default)]
    pub season_type: u32,
    #[serde(default)]
    pub season_title: String,
    #[serde(default)]
    pub ep_title: String,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub publish_status: String,
    #[serde(default)]
    pub rating_score: Option<String>,
    #[serde(default)]
    pub following: bool,
    #[serde(default)]
    pub is_preview: bool,
    #[serde(default)]
    pub can_interact: bool,
    #[serde(default)]
    pub last_ep_id: Option<u64>,
    #[serde(default)]
    pub last_time_ms: Option<u64>,
    #[serde(default)]
    pub last_finished: bool,
    /// 1=想看, 2=在看, 3=看过
    #[serde(default)]
    pub follow_status: Option<u8>,
    #[serde(default)]
    pub seasons: Vec<PgcSeasonRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcSeasonRef {
    pub season_id: u64,
    pub season_title: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub cover_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoStaffMember {
    pub mid: String,
    pub title: String,
    pub name: String,
    pub avatar_url: String,
    #[serde(default)]
    pub follower: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoCloudProgress {
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub cid: Option<u64>,
    #[serde(default)]
    pub finished: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoDetail {
    pub summary: VideoSummary,
    pub description: String,
    pub parts: Vec<VideoPart>,
    pub aid: Option<u64>,
    pub author_id: Option<String>,
    pub author_avatar: Option<String>,
    pub pubdate: Option<u64>,
    pub stats: Option<VideoStats>,
    pub relation: Option<VideoRelation>,
    pub season: Option<VideoSeason>,
    pub pgc: Option<PgcMeta>,
    pub staff: Vec<VideoStaffMember>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaStream {
    pub quality: u32,
    pub url: String,
    pub backup_urls: Vec<String>,
    pub codecs: String,
    pub width: u32,
    pub height: u32,
    pub bandwidth: u64,
    pub frame_rate: String,
    pub mime_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayStreams {
    pub video: Vec<MediaStream>,
    pub audio: Vec<MediaStream>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedPage {
    pub category: String,
    pub items: Vec<VideoSummary>,
    pub page: u32,
    pub fresh_idx: u32,
    pub has_more: bool,
    pub chart_label: Option<String>,
}

fn default_emote_size() -> u8 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentEmote {
    pub text: String,
    pub url: String,
    #[serde(default = "default_emote_size")]
    pub size: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommentItem {
    pub rpid: u64,
    pub root: u64,
    pub parent: u64,
    pub member_mid: String,
    pub member_name: String,
    pub member_avatar: String,
    pub member_level: u32,
    pub is_up: bool,
    pub is_pinned: bool,
    pub message: String,
    pub emotes: Vec<CommentEmote>,
    #[serde(default, deserialize_with = "comment_pictures")]
    pub pictures: Vec<DynamicImage>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub mentions: BTreeMap<String, String>,
    pub like_count: u64,
    pub liked: bool,
    #[serde(default)]
    pub up_liked: bool,
    pub reply_count: u64,
    pub ctime: u64,
    pub location: Option<String>,
    pub replies_preview: Vec<CommentItem>,
}

// Cached comments used to contain only the source URL.
fn comment_pictures<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<DynamicImage>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Picture {
        Url(String),
        Image(DynamicImage),
    }
    Ok(Vec::<Picture>::deserialize(d)?
        .into_iter()
        .map(|p| match p {
            Picture::Url(url) => DynamicImage {
                url,
                ..Default::default()
            },
            Picture::Image(image) => image,
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentsPage {
    pub aid: u64,
    pub oid_str: String,
    pub reply_type: u32,
    pub total: u64,
    pub next: u64,
    pub next_offset: Option<String>,
    pub is_end: bool,
    pub pinned: Option<CommentItem>,
    pub items: Vec<CommentItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentRepliesPage {
    pub aid: u64,
    pub root: Option<CommentItem>,
    pub items: Vec<CommentItem>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InteractResult {
    pub action: String,
    pub liked: Option<bool>,
    pub coined: Option<u32>,
    pub favorited: Option<bool>,
    pub following: Option<bool>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceProfile {
    pub mid: String,
    pub name: String,
    pub avatar_url: String,
    pub sign: String,
    pub level: u32,
    pub fans: u64,
    pub following_count: u64,
    pub archive_count: u64,
    pub like_num: u64,
    pub top_photo: Option<String>,
    pub following: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceVideosPage {
    pub mid: String,
    pub items: Vec<VideoSummary>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanmakuItem {
    pub id: String,
    pub time_ms: u64,
    pub mode: u8,
    pub font_size: u16,
    pub color: String,
    pub timestamp: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotSearchItem {
    pub keyword: String,
    pub show_name: String,
    pub icon: Option<String>,
    pub position: u32,
}

fn default_cloud_folder_ownership() -> String {
    "created".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudFavoriteFolder {
    pub id: u64,
    pub fid: u64,
    pub mid: String,
    pub title: String,
    #[serde(default)]
    pub intro: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub media_count: u64,
    #[serde(default)]
    pub attr: u32,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub fav_state: bool,
    #[serde(default = "default_cloud_folder_ownership")]
    pub ownership: String,
    #[serde(default)]
    pub owner_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFavoriteVideo {
    pub summary: VideoSummary,
    pub invalid: bool,
    pub fav_time: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloudFavoriteResourcesPage {
    pub folder_id: u64,
    pub title: String,
    pub intro: Option<String>,
    pub cover_url: Option<String>,
    pub media_count: u64,
    pub is_subscribed: bool,
    pub items: Vec<CloudFavoriteVideo>,
    pub page: u32,
    pub page_size: u32,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceFavoriteFoldersPage {
    #[serde(default)]
    pub items: Vec<CloudFavoriteFolder>,
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub privacy_hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklySeriesIssue {
    #[serde(default)]
    pub number: u32,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFavoriteDealResult {
    pub aid: u64,
    pub added_folder_ids: Vec<u64>,
    pub removed_folder_ids: Vec<u64>,
    pub favorited: bool,
    pub prompt: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanmakuSendRequest {
    pub cid: u64,
    pub bvid: Option<String>,
    pub text: String,
    pub time_ms: u64,
    pub color: u32,
    pub mode: u8,
    pub font_size: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DanmakuSendResult {
    pub cid: u64,
    pub dmid: String,
    pub item: DanmakuItem,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchUserItem {
    pub mid: String,
    pub name: String,
    pub avatar_url: String,
    pub sign: String,
    pub fans: u64,
    pub videos: u64,
    pub level: u32,
    pub official_desc: Option<String>,
    pub is_live: bool,
    pub is_following: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchUsersPage {
    pub items: Vec<SearchUserItem>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleTrack {
    pub id: String,
    pub lan: String,
    pub lan_doc: String,
    pub is_ai: bool,
    pub subtitle_url: String,
    pub ai_type: i32,
    pub ai_status: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoChapter {
    pub title: String,
    pub from_ms: u64,
    pub to_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub img_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoChaptersPage {
    pub cid: u64,
    pub chapters: Vec<VideoChapter>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleTracksPage {
    pub bvid: String,
    pub cid: u64,
    pub need_login: bool,
    pub tracks: Vec<SubtitleTrack>,
    pub chapters: Vec<VideoChapter>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCue {
    #[serde(default)]
    pub index: usize,
    pub from_ms: u64,
    pub to_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSeasonEpisode {
    pub ep_id: u64,
    pub aid: u64,
    pub bvid: String,
    pub cid: u64,
    pub title: String,
    pub duration_ms: u64,
    pub cover_url: String,
    pub badge: Option<String>,
    pub is_pgc: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSeasonSection {
    pub section_id: u64,
    pub title: String,
    pub episodes: Vec<VideoSeasonEpisode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSeason {
    pub season_id: u64,
    pub title: String,
    pub cover_url: Option<String>,
    pub ep_count: u64,
    pub sections: Vec<VideoSeasonSection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowingUp {
    pub mid: String,
    pub name: String,
    pub avatar_url: String,
    pub has_update: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowingVideoItem {
    pub summary: VideoSummary,
    pub dynamic_id: String,
    pub pub_ts: u64,
    pub pub_time_label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowingFeedPage {
    pub items: Vec<FollowingVideoItem>,
    pub offset: String,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchLaterItem {
    pub summary: VideoSummary,
    pub part_id: Option<String>,
    pub progress_ms: u64,
    pub progress_percent: u8,
    pub watched: bool,
    pub add_at: u64,
    pub invalid: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchLaterPage {
    pub total: u64,
    pub items: Vec<WatchLaterItem>,
}

fn default_cloud_history_business() -> String {
    "archive".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudHistoryItem {
    pub video_id: String,
    pub aid: u64,
    #[serde(default = "default_cloud_history_business")]
    pub business: String,
    #[serde(default)]
    pub kid: String,
    pub part_id: Option<String>,
    pub title: String,
    pub author_name: String,
    pub author_id: Option<String>,
    pub cover_url: String,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub progress_percent: u8,
    pub finished: bool,
    pub watched_at: u64,
    #[serde(default)]
    pub ep_id: Option<u64>,
    #[serde(default)]
    pub season_id: Option<u64>,
    #[serde(default)]
    pub room_id: Option<u64>,
    #[serde(default)]
    pub live_status: Option<i32>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub show_title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudHistoryPage {
    pub items: Vec<CloudHistoryItem>,
    pub max: u64,
    pub view_at: u64,
    #[serde(default)]
    pub cursor_business: String,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudHistorySearchPage {
    pub keyword: String,
    pub business: String,
    pub items: Vec<CloudHistoryItem>,
    pub page: u32,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoShotData {
    pub available: bool,
    pub img_x_len: u32,
    pub img_y_len: u32,
    pub img_x_size: u32,
    pub img_y_size: u32,
    pub images: Vec<String>,
    pub index: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoTag {
    pub tag_id: u64,
    pub tag_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceCollectionSummary {
    #[serde(default)]
    pub kind: String, // "season" | "series"
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub mid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpaceCollectionsPage {
    pub items: Vec<SpaceCollectionSummary>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpaceCollectionArchivesPage {
    pub kind: String,
    pub id: u64,
    pub title: String,
    pub items: Vec<VideoSummary>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicImage {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicLiveCard {
    #[serde(default)]
    pub room_id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub live_status: i32,
    #[serde(default)]
    pub online: u64,
    #[serde(default)]
    pub watched_text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicPgcCard {
    #[serde(default)]
    pub ep_id: Option<u64>,
    #[serde(default)]
    pub season_id: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub play_text: String,
    #[serde(default)]
    pub duration_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DynamicArticleBlock {
    Heading {
        text: String,
    },
    Paragraph {
        text: String,
    },
    Quote {
        text: String,
    },
    List {
        ordered: bool,
        items: Vec<String>,
    },
    Image {
        url: String,
        width: u32,
        height: u32,
        caption: Option<String>,
    },
    Code {
        lang: String,
        content: String,
    },
    Divider,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicArticleDetail {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author_mid: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_avatar_url: String,
    #[serde(default)]
    pub pub_time_label: String,
    #[serde(default)]
    pub blocks: Vec<DynamicArticleBlock>,
    #[serde(default)]
    pub comment_id_str: Option<String>,
    #[serde(default)]
    pub comment_type: Option<u32>,
    #[serde(default)]
    pub comment_count: u64,
    #[serde(default)]
    pub like_count: u64,
    #[serde(default)]
    pub liked: bool,
    #[serde(default)]
    pub forward_count: u64,
    #[serde(default)]
    pub following: Option<bool>,
    #[serde(default)]
    pub emotes: Vec<CommentEmote>,
    #[serde(default)]
    pub video: Option<VideoSummary>,
    #[serde(default)]
    pub live: Option<DynamicLiveCard>,
    #[serde(default)]
    pub pgc: Option<DynamicPgcCard>,
    #[serde(default)]
    pub orig: Option<Box<DynamicOriginItem>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DynamicFeedItem {
    pub id: String,
    /// "av" | "draw" | "forward" | "word" | "live" | "pgc"
    pub kind: String,
    pub author_mid: String,
    pub author_name: String,
    pub author_avatar_url: String,
    pub pub_ts: u64,
    pub pub_time_label: String,
    pub text: String,
    pub emotes: Vec<CommentEmote>,
    pub title: Option<String>,
    pub video: Option<VideoSummary>,
    pub images: Vec<DynamicImage>,
    pub live: Option<DynamicLiveCard>,
    pub pgc: Option<DynamicPgcCard>,
    pub has_full_article: bool,
    pub forward_count: u64,
    pub comment_count: u64,
    pub like_count: u64,
    pub liked: bool,
    pub orig: Option<Box<DynamicOriginItem>>,
    pub comment_id_str: Option<String>,
    pub comment_type: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicOriginItem {
    pub deleted: bool,
    pub deleted_reason: Option<String>,
    pub id: String,
    pub kind: String,
    pub author_mid: String,
    pub author_name: String,
    pub text: String,
    pub emotes: Vec<CommentEmote>,
    pub video: Option<VideoSummary>,
    pub images: Vec<DynamicImage>,
    pub live: Option<DynamicLiveCard>,
    pub pgc: Option<DynamicPgcCard>,
    pub has_full_article: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DynamicFeedPage {
    pub items: Vec<DynamicFeedItem>,
    pub offset: String,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesUnread {
    #[serde(default)]
    pub reply: u64,
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub like: u64,
    #[serde(default)]
    pub system: u64,
    #[serde(default)]
    pub total: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageTarget {
    pub kind: String, // "video" | "dynamic" | "other"
    pub bvid: Option<String>,
    pub aid: Option<u64>,
    pub oid_str: Option<String>,
    #[serde(default)]
    pub dynamic_id: Option<String>,
    pub reply_type: Option<u32>,
    pub rpid: Option<u64>,
    pub root_rpid: Option<u64>,
    pub title: String,
    pub cover_url: Option<String>,
    pub uri: Option<String>,
    #[serde(default)]
    pub liked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageItem {
    pub id: u64,
    /// "reply" | "at" | "like" | "system"
    pub kind: String,
    pub actor_mid: Option<String>,
    pub actor_name: String,
    pub actor_avatar_url: Option<String>,
    pub extra_actors_count: u64,
    pub title: Option<String>,
    pub content: String,
    pub source_excerpt: Option<String>,
    pub time: u64,
    pub target: Option<MessageTarget>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessagesPage {
    /// Newest item on a complete system-notifications first page. Never a pagination cursor.
    pub read_cursor: Option<u64>,
    pub items: Vec<MessageItem>,
    pub cursor_id: Option<u64>,
    pub cursor_time: Option<u64>,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRoomSummary {
    #[serde(default)]
    pub room_id: u64,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub uname: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub online: u64,
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub parent_area_name: String,
    #[serde(default)]
    pub live_status: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveRoomsPage {
    pub items: Vec<LiveRoomSummary>,
    pub page: u32,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRoomDetail {
    #[serde(default)]
    pub room_id: u64,
    #[serde(default)]
    pub short_id: u64,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub uname: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub keyframe_url: Option<String>,
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub online: u64,
    #[serde(default)]
    pub live_status: u8,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub live_start_ts: Option<u64>,
    #[serde(default)]
    pub following: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveQualityOption {
    #[serde(default)]
    pub qn: u32,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayCandidate {
    /// "hls-fmp4" | "hls-ts" | "flv"
    pub stream_kind: String,
    /// "avc" | "hevc" | ...
    pub codec: String,
    pub urls: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayInfo {
    pub room_id: u64,
    pub current_qn: u32,
    pub accept_qn: Vec<LiveQualityOption>,
    /// "hls-fmp4" | "hls-ts" | "flv"
    pub stream_kind: String,
    pub urls: Vec<String>,
    #[serde(default)]
    pub candidates: Vec<LivePlayCandidate>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDanmuHost {
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub wss_port: u16,
    #[serde(default)]
    pub ws_port: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDanmuInfo {
    #[serde(default)]
    pub room_id: u64,
    #[serde(default)]
    pub uid: u64,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub buvid: String,
    #[serde(default)]
    pub hosts: Vec<LiveDanmuHost>,
}


#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPgcItem {
    pub season_id: u64,
    #[serde(default)]
    pub media_id: u64,
    pub title: String,
    #[serde(default)]
    pub org_title: String,
    pub cover_url: String,
    #[serde(default)]
    pub season_type: u32,
    #[serde(default)]
    pub season_type_name: String,
    #[serde(default)]
    pub areas: String,
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub pubtime: u64,
    #[serde(default)]
    pub index_show: String,
    #[serde(default)]
    pub ep_count: u32,
    #[serde(default)]
    pub score: Option<String>,
    #[serde(default)]
    pub score_users: u64,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub badge: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPgcPage {
    pub search_type: String,
    pub items: Vec<SearchPgcItem>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedShortLink {
    pub resolved_url: String,
    /// "video" | "pgc" | "live" | "space" | "unsupported"
    pub target_kind: String,
    #[serde(default)]
    pub video_id: Option<String>,
    #[serde(default)]
    pub ep_id: Option<u64>,
    #[serde(default)]
    pub season_id: Option<u64>,
    #[serde(default)]
    pub room_id: Option<u64>,
    #[serde(default)]
    pub mid: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,
    #[serde(default)]
    pub start_seconds: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcFollowItem {
    pub season_id: u64,
    #[serde(default)]
    pub media_id: u64,
    pub title: String,
    pub cover_url: String,
    #[serde(default)]
    pub season_type: u32,
    #[serde(default)]
    pub season_type_name: String,
    #[serde(default)]
    pub areas: Vec<String>,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub is_finish: bool,
    #[serde(default)]
    pub total_count: i64,
    #[serde(default)]
    pub index_show: String,
    #[serde(default)]
    pub progress: String,
    #[serde(default)]
    pub first_ep_id: Option<u64>,
    /// 0=未知, 1=想看, 2=在看, 3=看过
    #[serde(default)]
    pub follow_status: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PgcFollowPage {
    pub follow_type: u8,
    /// 0=全部, 1=想看, 2=在看, 3=看过
    pub follow_status: u8,
    pub items: Vec<PgcFollowItem>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationTag {
    /// -10=特别关注, 0=默认分组, >0=自定义分组
    #[serde(default)]
    pub tag_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub count: u64,
    #[serde(default)]
    pub tip: String,
    #[serde(default)]
    pub is_special: bool,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchLiveRoomItem {
    pub room_id: u64,
    pub uid: String,
    pub title: String,
    pub uname: String,
    pub avatar_url: String,
    pub cover_url: String,
    pub online: u64,
    pub cate_name: String,
    pub live_status: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchLiveRoomsPage {
    pub items: Vec<SearchLiveRoomItem>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSubArea {
    pub id: u32,
    pub parent_id: u32,
    pub name: String,
    #[serde(default)]
    pub hot: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveParentArea {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub sub_areas: Vec<LiveSubArea>,
}

pub type LiveAreaItem = LiveParentArea;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceRelationUser {
    pub mid: String,
    pub name: String,
    pub avatar_url: String,
    pub sign: String,
    pub following: bool,
    pub mutual: bool,
    pub mtime: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceRelationsPage {
    pub items: Vec<SpaceRelationUser>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
    #[serde(default)]
    pub privacy_hidden: bool,
    #[serde(default)]
    pub limited_by_privacy: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcTimelineEpisode {
    pub season_id: u64,
    pub ep_id: u64,
    pub title: String,
    pub cover_url: String,
    pub pub_time: String,
    pub pub_ts: u64,
    pub pub_index: String,
    pub published: bool,
    pub delayed: bool,
    pub delay_index: String,
    pub delay_reason: String,
    pub follows: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcTimelineDay {
    pub date: String,
    pub date_ts: u64,
    pub day_of_week: u8,
    pub is_today: bool,
    pub episodes: Vec<PgcTimelineEpisode>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcTimelineResult {
    pub timeline_type: u8,
    pub days: Vec<PgcTimelineDay>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSummaryPartOutline {
    pub timestamp: u64,
    pub content: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSummaryOutline {
    pub title: String,
    pub timestamp: u64,
    #[serde(default)]
    pub part_outline: Vec<AiSummaryPartOutline>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoAiSummary {
    /// "available" | "empty" | "unsupported"
    pub status: String,
    pub summary: String,
    #[serde(default)]
    pub outline: Vec<AiSummaryOutline>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmoteItem {
    pub id: u64,
    pub text: String,
    pub url: Option<String>,
    pub size: u8,
    pub is_text: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmotePackage {
    pub id: u64,
    pub name: String,
    pub icon_url: Option<String>,
    pub package_type: u8,
    pub emotes: Vec<EmoteItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmotePanelResult {
    pub business: String,
    pub packages: Vec<EmotePackage>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingLiveUser {
    pub mid: String,
    pub name: String,
    pub avatar_url: String,
    pub room_id: u64,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FollowingPortalResult {
    pub ups: Vec<FollowingUp>,
    pub live_users: Vec<FollowingLiveUser>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpaceVideoCollectionPage {
    pub mid: String,
    pub items: Vec<VideoSummary>,
    pub privacy_hidden: bool,
}
