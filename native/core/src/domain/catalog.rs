#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaStream {
    pub quality: u32,
    pub url: String,
    pub backup_urls: Vec<String>,
    pub codecs: String,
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentEmote {
    pub text: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub pictures: Vec<String>,
    pub like_count: u64,
    pub liked: bool,
    pub reply_count: u64,
    pub ctime: u64,
    pub location: Option<String>,
    pub replies_preview: Vec<CommentItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentsPage {
    pub aid: u64,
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
