#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSummary {
    pub bvid: String,
    pub title: String,
    pub creator: String,
    pub duration_ms: u64,
    pub play_count: u64,
    pub cover_url: String,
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
