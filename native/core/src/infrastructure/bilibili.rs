use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use reqwest::Client;
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{HeaderMap, HeaderValue, ORIGIN, REFERER};
use serde::Deserialize;
use std::sync::Arc;
use thiserror::Error;

use crate::domain::catalog::{
    MediaStream, PlayStreams, SearchPage, VideoDetail, VideoPart, VideoSummary,
};
use crate::infrastructure::http::webpki_client_builder;

const DEFAULT_API_ORIGIN: &str = "https://api.bilibili.com";
const MIXIN_KEY_ORDER: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrLogin {
    pub url: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentUser {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginPollState {
    Waiting,
    Scanned,
    Expired,
    Authenticated { redirect_url: String },
}

#[derive(Debug, Error)]
pub enum BilibiliError {
    #[error("Bilibili transport failed: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("Bilibili returned API code {code}: {message}")]
    Api { code: i64, message: String },
    #[error("Bilibili returned an unsupported QR state: {0}")]
    UnknownQrState(i64),
    #[error("system time is before the Unix epoch")]
    InvalidSystemTime,
    #[error("Bilibili WBI image keys are invalid")]
    InvalidWbiKey,
}

pub struct BilibiliClient {
    client: Client,
    cookies: Arc<Jar>,
    api_origin: String,
    passport_origin: String,
}

impl BilibiliClient {
    pub fn new() -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(
            DEFAULT_API_ORIGIN.into(),
            "https://passport.bilibili.com".into(),
            None,
        )
    }

    pub fn with_session(session: Option<&str>) -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(
            DEFAULT_API_ORIGIN.into(),
            "https://passport.bilibili.com".into(),
            session,
        )
    }

    pub fn for_test(origin: String) -> Result<Self, BilibiliError> {
        Self::with_origins_and_session(origin.clone(), origin, None)
    }

    fn with_origins_and_session(
        api_origin: String,
        passport_origin: String,
        session: Option<&str>,
    ) -> Result<Self, BilibiliError> {
        let cookies = Arc::new(Jar::default());
        if let Some(session) = session
            && let Ok(url) = reqwest::Url::parse(&api_origin)
        {
            for cookie in session
                .split(';')
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                cookies.add_cookie_str(cookie, &url);
            }
        }
        let mut headers = HeaderMap::new();
        headers.insert(
            REFERER,
            HeaderValue::from_static("https://www.bilibili.com/"),
        );
        headers.insert(ORIGIN, HeaderValue::from_static("https://www.bilibili.com"));
        let client = webpki_client_builder()
            .cookie_provider(cookies.clone())
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .default_headers(headers)
            .referer(true)
            .build()?;
        Ok(Self {
            client,
            cookies,
            api_origin,
            passport_origin,
        })
    }

    pub fn session(&self) -> Option<String> {
        let url = reqwest::Url::parse(&self.api_origin).ok()?;
        self.cookies.cookies(&url)?.to_str().ok().map(str::to_owned)
    }

    pub fn clear_session(&self) {
        for origin in [
            self.api_origin.as_str(),
            self.passport_origin.as_str(),
            "https://www.bilibili.com/",
        ] {
            let Ok(url) = reqwest::Url::parse(origin) else {
                continue;
            };
            for name in [
                "SESSDATA",
                "DedeUserID",
                "DedeUserID__ckMd5",
                "bili_jct",
                "sid",
            ] {
                self.cookies
                    .add_cookie_str(&format!("{name}=; Max-Age=0; Path=/"), &url);
                self.cookies.add_cookie_str(
                    &format!("{name}=; Max-Age=0; Path=/; Domain=.bilibili.com"),
                    &url,
                );
            }
        }
    }

    pub async fn current_user(&self) -> Result<Option<CurrentUser>, BilibiliError> {
        let response: ApiResponse<NavData> = self
            .client
            .get(self.api_url("/x/web-interface/nav"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data_allow(&[-101])?;
        if !data.is_login {
            return Ok(None);
        }
        Ok(Some(CurrentUser {
            id: data.mid.to_string(),
            name: data.uname,
            avatar_url: normalize_image_url(data.face),
        }))
    }

    pub async fn start_qr_login(&self) -> Result<QrLogin, BilibiliError> {
        let response: ApiResponse<QrGenerateData> = self
            .client
            .get(self.passport_url("/x/passport-login/web/qrcode/generate"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(QrLogin {
            url: data.url,
            key: data.qrcode_key,
        })
    }

    pub async fn poll_qr_login(&self, key: &str) -> Result<LoginPollState, BilibiliError> {
        let response: ApiResponse<QrPollData> = self
            .client
            .get(self.passport_url("/x/passport-login/web/qrcode/poll"))
            .query(&[("qrcode_key", key)])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        match data.code {
            0 => Ok(LoginPollState::Authenticated {
                redirect_url: data.url.unwrap_or_default(),
            }),
            86038 => Ok(LoginPollState::Expired),
            86090 => Ok(LoginPollState::Scanned),
            86101 => Ok(LoginPollState::Waiting),
            code => Err(BilibiliError::UnknownQrState(code)),
        }
    }

    pub async fn search_videos(
        &self,
        keyword: &str,
        page: u32,
        signer: &WbiSigner,
    ) -> Result<SearchPage, BilibiliError> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| BilibiliError::InvalidSystemTime)?
            .as_secs();
        let page_value = page.to_string();
        let signed = signer.sign_at(
            &[
                ("keyword", keyword),
                ("page", &page_value),
                ("search_type", "video"),
                ("order", "totalrank"),
                ("duration", "0"),
                ("tids", "0"),
            ],
            timestamp,
        );
        let response: ApiResponse<SearchData> = self
            .client
            .get(self.api_url("/x/web-interface/wbi/search/type"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(SearchPage {
            items: data
                .result
                .into_iter()
                .filter(|video| !video.bvid.is_empty())
                .map(VideoSummary::from)
                .collect(),
            page,
            total: data.num_results,
            has_more: u64::from(page) * 20 < data.num_results,
        })
    }

    pub async fn get_wbi_signer(&self) -> Result<WbiSigner, BilibiliError> {
        let response: ApiResponse<NavData> = self
            .client
            .get(self.api_url("/x/web-interface/nav"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data_allow(&[-101])?;
        let wbi = data.wbi_img.ok_or(BilibiliError::InvalidWbiKey)?;
        let image_key = key_from_url(&wbi.img_url).ok_or(BilibiliError::InvalidWbiKey)?;
        let sub_key = key_from_url(&wbi.sub_url).ok_or(BilibiliError::InvalidWbiKey)?;
        Ok(WbiSigner::new(&image_key, &sub_key))
    }

    pub async fn get_video_detail(
        &self,
        bvid: &str,
        signer: &WbiSigner,
    ) -> Result<VideoDetail, BilibiliError> {
        let signed = signer.sign_at(&[("bvid", bvid)], unix_timestamp()?);
        let response: ApiResponse<ViewData> = self
            .client
            .get(self.api_url("/x/web-interface/wbi/view"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        Ok(VideoDetail {
            summary: VideoSummary {
                bvid: data.bvid,
                title: data.title,
                creator: data.owner.name,
                duration_ms: data.duration * 1_000,
                play_count: data.stat.view,
                cover_url: normalize_image_url(data.pic),
            },
            description: data.desc,
            parts: data
                .pages
                .into_iter()
                .map(|part| VideoPart {
                    cid: part.cid,
                    page: part.page,
                    title: part.part,
                    duration_ms: part.duration * 1_000,
                })
                .collect(),
        })
    }

    pub async fn get_play_streams(
        &self,
        bvid: &str,
        cid: u64,
        quality: u32,
        signer: &WbiSigner,
    ) -> Result<PlayStreams, BilibiliError> {
        let cid_value = cid.to_string();
        let quality_value = quality.to_string();
        let signed = signer.sign_at(
            &[
                ("bvid", bvid),
                ("cid", &cid_value),
                ("fnval", "16"),
                ("qn", &quality_value),
            ],
            unix_timestamp()?,
        );
        let response: ApiResponse<PlayUrlData> = self
            .client
            .get(self.api_url("/x/player/wbi/playurl"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let dash = response.data()?.dash.ok_or(BilibiliError::Api {
            code: -1,
            message: "DASH streams are missing".into(),
        })?;
        Ok(PlayStreams {
            video: dash.video.into_iter().map(MediaStream::from).collect(),
            audio: dash.audio.into_iter().map(MediaStream::from).collect(),
        })
    }

    pub async fn get_progressive_stream(
        &self,
        bvid: &str,
        cid: u64,
        quality: u32,
        signer: &WbiSigner,
    ) -> Result<MediaStream, BilibiliError> {
        let cid_value = cid.to_string();
        let quality_value = quality.to_string();
        let signed = signer.sign_at(
            &[
                ("bvid", bvid),
                ("cid", &cid_value),
                ("fnval", "0"),
                ("qn", &quality_value),
            ],
            unix_timestamp()?,
        );
        let response: ApiResponse<PlayUrlData> = self
            .client
            .get(self.api_url("/x/player/wbi/playurl"))
            .query(&parse_signed_query(&signed))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let data = response.data()?;
        let actual_quality = if data.quality == 0 {
            quality
        } else {
            data.quality
        };
        let stream = data.durl.into_iter().next().ok_or(BilibiliError::Api {
            code: -1,
            message: "progressive stream is missing".into(),
        })?;
        Ok(MediaStream {
            quality: actual_quality,
            url: stream.url,
            backup_urls: stream.backup_url,
            codecs: String::new(),
        })
    }

    fn api_url(&self, path: &str) -> String {
        format!("{}{path}", self.api_origin.trim_end_matches('/'))
    }

    fn passport_url(&self, path: &str) -> String {
        format!("{}{path}", self.passport_origin.trim_end_matches('/'))
    }
}

pub struct WbiSigner {
    mixin_key: String,
}

impl WbiSigner {
    pub fn new(image_key: &str, sub_key: &str) -> Self {
        let source = format!("{image_key}{sub_key}");
        let mixin_key = MIXIN_KEY_ORDER
            .iter()
            .filter_map(|index| source.as_bytes().get(*index).copied())
            .take(32)
            .map(char::from)
            .collect();
        Self { mixin_key }
    }

    pub fn sign_at(&self, params: &[(&str, &str)], timestamp: u64) -> String {
        let mut sorted = BTreeMap::new();
        for (key, value) in params {
            let sanitized = value.replace(['!', '\'', '(', ')', '*'], "");
            sorted.insert((*key).to_owned(), sanitized);
        }
        sorted.insert("wts".into(), timestamp.to_string());
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(sorted.iter())
            .finish();
        let mut digest = Md5::new();
        digest.update(format!("{query}{}", self.mixin_key));
        let signature: String = digest
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!("{query}&w_rid={signature}")
    }
}

fn parse_signed_query(query: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

fn unix_timestamp() -> Result<u64, BilibiliError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|_| BilibiliError::InvalidSystemTime)
}

fn key_from_url(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    let filename = url.path_segments()?.next_back()?;
    filename
        .split('.')
        .next()
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
}

#[derive(Deserialize)]
struct ApiResponse<T> {
    code: i64,
    #[serde(default)]
    message: String,
    data: Option<T>,
}

impl<T> ApiResponse<T> {
    fn data(self) -> Result<T, BilibiliError> {
        if self.code != 0 {
            return Err(BilibiliError::Api {
                code: self.code,
                message: self.message,
            });
        }
        self.data.ok_or(BilibiliError::Api {
            code: -1,
            message: "response data is missing".into(),
        })
    }

    fn data_allow(self, allowed_codes: &[i64]) -> Result<T, BilibiliError> {
        if self.code != 0 && !allowed_codes.contains(&self.code) {
            return Err(BilibiliError::Api {
                code: self.code,
                message: self.message,
            });
        }
        self.data.ok_or(BilibiliError::Api {
            code: -1,
            message: "response data is missing".into(),
        })
    }
}

#[derive(Deserialize)]
struct QrGenerateData {
    url: String,
    qrcode_key: String,
}

#[derive(Deserialize)]
struct QrPollData {
    code: i64,
    url: Option<String>,
}

#[derive(Deserialize)]
struct SearchData {
    #[serde(rename = "numResults")]
    num_results: u64,
    #[serde(default)]
    result: Vec<SearchVideo>,
}

#[derive(Deserialize)]
struct SearchVideo {
    bvid: String,
    title: String,
    author: String,
    duration: String,
    play: u64,
    pic: String,
}

#[derive(Deserialize)]
struct NavData {
    #[serde(default, rename = "isLogin")]
    is_login: bool,
    #[serde(default)]
    mid: u64,
    #[serde(default)]
    uname: String,
    #[serde(default)]
    face: String,
    wbi_img: Option<WbiImage>,
}

#[derive(Deserialize)]
struct WbiImage {
    img_url: String,
    sub_url: String,
}

#[derive(Deserialize)]
struct ViewData {
    bvid: String,
    title: String,
    desc: String,
    pic: String,
    duration: u64,
    stat: ViewStat,
    owner: ViewOwner,
    #[serde(default)]
    pages: Vec<ViewPage>,
}

#[derive(Deserialize)]
struct ViewStat {
    view: u64,
}

#[derive(Deserialize)]
struct ViewOwner {
    name: String,
}

#[derive(Deserialize)]
struct ViewPage {
    cid: u64,
    page: u32,
    part: String,
    duration: u64,
}

#[derive(Deserialize)]
struct PlayUrlData {
    #[serde(default)]
    quality: u32,
    dash: Option<DashData>,
    #[serde(default)]
    durl: Vec<ProgressiveStream>,
}

#[derive(Deserialize)]
struct ProgressiveStream {
    url: String,
    #[serde(rename = "backup_url", default)]
    backup_url: Vec<String>,
}

#[derive(Deserialize)]
struct DashData {
    #[serde(default)]
    video: Vec<DashStream>,
    #[serde(default)]
    audio: Vec<DashStream>,
}

#[derive(Deserialize)]
struct DashStream {
    id: u32,
    #[serde(rename = "baseUrl")]
    base_url: String,
    #[serde(rename = "backupUrl", default)]
    backup_url: Vec<String>,
    #[serde(default)]
    codecs: String,
}

impl From<DashStream> for MediaStream {
    fn from(value: DashStream) -> Self {
        Self {
            quality: value.id,
            url: value.base_url,
            backup_urls: value.backup_url,
            codecs: value.codecs,
        }
    }
}

impl From<SearchVideo> for VideoSummary {
    fn from(value: SearchVideo) -> Self {
        Self {
            bvid: value.bvid,
            title: strip_html(&value.title),
            creator: value.author,
            duration_ms: parse_duration_ms(&value.duration),
            play_count: value.play,
            cover_url: normalize_image_url(value.pic),
        }
    }
}

fn normalize_image_url(value: String) -> String {
    if value.starts_with("//") {
        format!("https:{value}")
    } else if let Some(path) = value.strip_prefix("http://") {
        format!("https://{path}")
    } else {
        value
    }
}

fn strip_html(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut inside_tag = false;
    for character in value.chars() {
        match character {
            '<' => inside_tag = true,
            '>' => inside_tag = false,
            _ if !inside_tag => result.push(character),
            _ => {}
        }
    }
    result
}

fn parse_duration_ms(value: &str) -> u64 {
    let parts: Vec<u64> = value
        .split(':')
        .filter_map(|part| part.parse().ok())
        .collect();
    let seconds = match parts.as_slice() {
        [minutes, seconds] => minutes * 60 + seconds,
        [hours, minutes, seconds] => hours * 3600 + minutes * 60 + seconds,
        _ => 0,
    };
    seconds * 1_000
}
