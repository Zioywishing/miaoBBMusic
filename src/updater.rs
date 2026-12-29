//! Manual update check and verified in-app APK downloader.
//!
//! Strictly user-initiated (zero background polling on launch), uses an isolated
//! cookie-free `reqwest` client with explicit HTTPS host/redirect allowlists, and
//! verifies downloaded APKs via SHA-256 before handing off to Android's
//! `PackageInstaller`.

#![forbid(unsafe_code)]

use futures_util::StreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const RELEASES_PREFIX: &str = "/Zioywishing/miaoBBMusic/releases";
pub const RELEASE_MANIFEST_URL: &str =
    "https://github.com/Zioywishing/miaoBBMusic/releases/latest/download/update.json";
pub const BETA_MANIFEST_URL: &str =
    "https://github.com/Zioywishing/miaoBBMusic/releases/download/beta-latest/update.json";
pub const RELEASE_API_URL: &str =
    "https://api.github.com/repos/Zioywishing/miaoBBMusic/releases/latest";
pub const BETA_API_URL: &str =
    "https://api.github.com/repos/Zioywishing/miaoBBMusic/releases/tags/beta-latest";
const MANIFEST_MARKER_START: &str = "<!-- miaobili-update:";
const MANIFEST_MARKER_END: &str = "-->";
const MAX_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_APK_BYTES: u64 = 256 * 1024 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(80);
const PROGRESS_BYTES_STEP: u64 = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Release,
    Beta,
    Debug,
}

impl Channel {
    #[must_use]
    pub fn from_android(package_name: &str, debuggable: bool) -> Self {
        if debuggable {
            return Self::Debug;
        }
        match package_name {
            "com.miaobili.lim" => Self::Release,
            "com.miaobili.lim.beta" => Self::Beta,
            _ => Self::Debug,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Beta => "beta",
            Self::Debug => "debug",
        }
    }
}

/// Identity of the currently running build, shared across diagnostics and update checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildInfo {
    pub channel: Channel,
    pub version: String,
    pub version_code: u64,
    pub commit: String,
    pub built_at: u64,
    pub is_android: bool,
}

impl BuildInfo {
    #[must_use]
    pub fn desktop() -> Self {
        let channel = match std::env::var("LIM_UPDATE_CHANNEL").ok().as_deref() {
            Some("beta") => Channel::Beta,
            _ => Channel::Release,
        };
        Self {
            channel,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            version_code: 0,
            commit: option_env!("LIM_GIT_SHA").unwrap_or("").to_owned(),
            built_at: option_env!("LIM_COMMIT_TIME")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            is_android: false,
        }
    }

    #[must_use]
    pub fn android(
        package_name: &str,
        version_name: &str,
        version_code: u64,
        debuggable: bool,
    ) -> Self {
        let version = if version_name.trim().is_empty() {
            env!("CARGO_PKG_VERSION").to_owned()
        } else {
            version_name.trim().to_owned()
        };
        Self {
            channel: Channel::from_android(package_name, debuggable),
            version,
            version_code,
            commit: option_env!("LIM_GIT_SHA").unwrap_or("").to_owned(),
            built_at: option_env!("LIM_COMMIT_TIME")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0),
            is_android: true,
        }
    }

    #[must_use]
    pub const fn can_install_in_app(&self) -> bool {
        self.is_android && matches!(self.channel, Channel::Release | Channel::Beta)
    }

    #[must_use]
    pub const fn manifest_url(&self) -> &'static str {
        match self.channel {
            Channel::Beta => BETA_MANIFEST_URL,
            Channel::Release | Channel::Debug => RELEASE_MANIFEST_URL,
        }
    }

    #[must_use]
    pub const fn github_api_url(&self) -> &'static str {
        match self.channel {
            Channel::Beta => BETA_API_URL,
            Channel::Release | Channel::Debug => RELEASE_API_URL,
        }
    }

    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "channel": self.channel.as_str(),
            "version": self.version,
            "versionCode": self.version_code,
            "commit": self.commit,
            "builtAt": self.built_at,
            "isAndroid": self.is_android,
        })
    }
}

impl Default for BuildInfo {
    fn default() -> Self {
        Self::desktop()
    }
}

/// Flat update metadata emitted by CI alongside signed APK release assets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateManifest {
    pub version: String,
    pub version_code: u64,
    pub commit: String,
    pub built_at: u64,
    pub apk_name: String,
    pub apk_url: String,
    pub apk_size: u64,
    pub sha256: String,
    pub release_url: String,
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate,
    Available(UpdateManifest),
}

/// Validates an APK asset download URL before any network request is made.
pub fn validate_download_url(url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "更新包链接格式无效".to_owned())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https"
        || host != "github.com"
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !parsed
            .path()
            .starts_with("/Zioywishing/miaoBBMusic/releases/download/")
        || !parsed.path().ends_with(".apk")
    {
        return Err("更新包链接不在官方发布白名单内".into());
    }
    Ok(parsed.into())
}

/// Validates a GitHub Release HTML page URL.
pub fn validate_release_url(url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "发布页链接格式无效".to_owned())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "https"
        || host != "github.com"
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !(parsed.path() == RELEASES_PREFIX
            || parsed.path().starts_with(&format!("{RELEASES_PREFIX}/")))
    {
        return Err("发布页链接不在官方发布白名单内".into());
    }
    Ok(parsed.into())
}

/// Restricts every HTTP redirect hop during update checks and APK downloads to HTTPS
/// GitHub release endpoints and official GitHub asset CDNs.
pub fn is_allowed_redirect_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    match url.host_str().unwrap_or_default() {
        "github.com" => {
            url.path() == RELEASES_PREFIX || url.path().starts_with(&format!("{RELEASES_PREFIX}/"))
        }
        "api.github.com" => url
            .path()
            .starts_with("/repos/Zioywishing/miaoBBMusic/releases/"),
        "objects.githubusercontent.com"
        | "release-assets.githubusercontent.com"
        | "github-releases.githubusercontent.com" => true,
        _ => false,
    }
}

fn valid_apk_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && name.ends_with(".apk")
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn valid_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_manifest(text: &str) -> Result<UpdateManifest, String> {
    parse_manifest_inner(text, true)
}

fn parse_manifest_inner(text: &str, strict_urls: bool) -> Result<UpdateManifest, String> {
    let raw: Value = serde_json::from_str(text).map_err(|_| "更新信息格式无效".to_owned())?;
    let version = raw["version"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let version_code = raw["versionCode"].as_u64().unwrap_or(0);
    let commit = raw["commit"].as_str().unwrap_or_default().trim().to_owned();
    let built_at = raw["builtAt"].as_u64().unwrap_or(0);
    let apk_name = raw["apkName"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let apk_url_raw = raw["apkUrl"].as_str().unwrap_or_default().trim();
    let apk_size = raw["apkSize"].as_u64().unwrap_or(0);
    let sha256 = raw["sha256"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let release_url_raw = raw["releaseUrl"].as_str().unwrap_or_default().trim();
    let notes = raw["notes"].as_str().unwrap_or_default().trim().to_owned();

    if version.is_empty() || version_code == 0 {
        return Err("更新信息缺少版本号".into());
    }
    if !valid_apk_name(&apk_name) {
        return Err("安装包文件名无效".into());
    }
    if apk_size == 0 || apk_size > MAX_APK_BYTES {
        return Err("安装包体积异常".into());
    }
    if !valid_sha256_hex(&sha256) {
        return Err("安装包校验值无效".into());
    }
    let (apk_url, release_url) = if strict_urls {
        (
            validate_download_url(apk_url_raw)?,
            validate_release_url(release_url_raw)?,
        )
    } else {
        (apk_url_raw.to_owned(), release_url_raw.to_owned())
    };
    Ok(UpdateManifest {
        version,
        version_code,
        commit,
        built_at,
        apk_name,
        apk_url,
        apk_size,
        sha256,
        release_url,
        notes,
    })
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<&str>)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p)),
        _ => (trimmed, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre))
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut ia = pa.split('.');
            let mut ib = pb.split('.');
            loop {
                match (ia.next(), ib.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(sa), Some(sb)) => {
                        let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                            (Ok(na), Ok(nb)) => na.cmp(&nb),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => sa.cmp(sb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

pub fn compare_semver(a: &str, b: &str) -> Option<Ordering> {
    let (a_maj, a_min, a_pat, a_pre) = parse_semver(a)?;
    let (b_maj, b_min, b_pat, b_pre) = parse_semver(b)?;
    Some(
        (a_maj, a_min, a_pat)
            .cmp(&(b_maj, b_min, b_pat))
            .then_with(|| compare_prerelease(a_pre, b_pre)),
    )
}

/// Determines whether `remote` is strictly newer than the running `local` build.
#[must_use]
pub fn is_newer(local: &BuildInfo, remote: &UpdateManifest) -> bool {
    let commit_newer = !remote.commit.is_empty()
        && !local.commit.is_empty()
        && !remote.commit.eq_ignore_ascii_case(&local.commit)
        && remote.built_at > local.built_at;

    match local.channel {
        Channel::Beta => {
            if local.is_android && remote.version_code > 0 {
                if remote.version_code < local.version_code {
                    return false;
                }
                if remote.version_code > local.version_code {
                    return true;
                }
                commit_newer
            } else {
                match compare_semver(&remote.version, &local.version) {
                    Some(Ordering::Greater) => true,
                    Some(Ordering::Less) => false,
                    _ => commit_newer,
                }
            }
        }
        Channel::Release | Channel::Debug => {
            if local.is_android && remote.version_code > 0 {
                if remote.version_code < local.version_code {
                    return false;
                }
                if remote.version_code > local.version_code {
                    return true;
                }
                compare_semver(&remote.version, &local.version) == Some(Ordering::Greater)
            } else {
                compare_semver(&remote.version, &local.version) == Some(Ordering::Greater)
            }
        }
    }
}

fn build_http_client(
    timeout: Option<Duration>,
    strict_redirects: bool,
) -> Result<reqwest::Client, String> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("重定向次数过多")
        } else if strict_redirects && !is_allowed_redirect_url(attempt.url()) {
            attempt.error("重定向目标不在官方发布白名单内")
        } else {
            attempt.follow()
        }
    });
    let mut builder = miaobb_native_core::infrastructure::http::webpki_client_builder()
        .connect_timeout(Duration::from_secs(12))
        .redirect(policy)
        .user_agent(format!("MiaoBili-LIM/{}", env!("CARGO_PKG_VERSION")));
    if let Some(t) = timeout {
        builder = builder.timeout(t);
    }
    builder
        .build()
        .map_err(|_| "无法初始化网络客户端".to_owned())
}

pub async fn check_for_update(local: &BuildInfo) -> Result<CheckOutcome, String> {
    match check_from_url(local, local.manifest_url(), true).await {
        Ok(outcome) => Ok(outcome),
        Err(primary_err) => {
            // Fallback to api.github.com when release-assets.githubusercontent.com
            // is unreachable or DNS-poisoned while api.github.com remains accessible.
            check_from_github_api(local, local.github_api_url(), true)
                .await
                .map_err(|_| primary_err)
        }
    }
}

async fn fetch_text(
    client: &reqwest::Client,
    url: &str,
    accept: &str,
) -> Result<Option<String>, String> {
    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .send()
        .await
        .map_err(|_| "无法连接更新服务器，请检查网络后重试".to_owned())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("检查更新失败（HTTP {}）", resp.status().as_u16()));
    }
    let mut buf = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "读取更新信息中断，请重试".to_owned())?;
        if buf.len().saturating_add(chunk.len()) > MAX_MANIFEST_BYTES {
            return Err("更新信息体积超出限制".into());
        }
        buf.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(buf).map_err(|_| "更新信息编码无效".to_owned())?;
    Ok(Some(text))
}

async fn check_from_url(
    local: &BuildInfo,
    url: &str,
    strict_urls: bool,
) -> Result<CheckOutcome, String> {
    let client = build_http_client(Some(Duration::from_secs(12)), strict_urls)?;
    let Some(text) = fetch_text(&client, url, "application/json").await? else {
        return Ok(CheckOutcome::UpToDate);
    };
    let manifest = parse_manifest_inner(&text, strict_urls)?;
    if is_newer(local, &manifest) {
        Ok(CheckOutcome::Available(manifest))
    } else {
        Ok(CheckOutcome::UpToDate)
    }
}

async fn check_from_github_api(
    local: &BuildInfo,
    url: &str,
    strict_urls: bool,
) -> Result<CheckOutcome, String> {
    let client = build_http_client(Some(Duration::from_secs(12)), strict_urls)?;
    let Some(text) = fetch_text(&client, url, "application/vnd.github+json").await? else {
        return Ok(CheckOutcome::UpToDate);
    };
    let manifest = parse_github_release_api(&text, strict_urls)?;
    if is_newer(local, &manifest) {
        Ok(CheckOutcome::Available(manifest))
    } else {
        Ok(CheckOutcome::UpToDate)
    }
}

fn extract_embedded_manifest(body: &str) -> Option<&str> {
    let start = body.find(MANIFEST_MARKER_START)? + MANIFEST_MARKER_START.len();
    let rest = &body[start..];
    let end = rest.find(MANIFEST_MARKER_END)?;
    Some(rest[..end].trim())
}

fn extract_short_commit_from_body(body: &str) -> Option<String> {
    for part in body.split('`').skip(1).step_by(2) {
        let trimmed = part.trim();
        if trimmed.len() == 7 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(trimmed.to_ascii_lowercase());
        }
    }
    None
}

fn version_from_apk_name(apk_name: &str) -> Option<String> {
    let rest = apk_name.strip_prefix("MiaoBili-LIM-")?;
    let (ver, _) = rest.split_once("-arm64-v8a")?;
    (!ver.is_empty()).then(|| ver.to_owned())
}

pub fn parse_github_release_api(text: &str, strict_urls: bool) -> Result<UpdateManifest, String> {
    let raw: Value = serde_json::from_str(text).map_err(|_| "更新信息格式无效".to_owned())?;
    let body = raw["body"].as_str().unwrap_or_default();
    if let Some(embedded) = extract_embedded_manifest(body)
        && let Ok(manifest) = parse_manifest_inner(embedded, strict_urls)
    {
        return Ok(manifest);
    }

    let assets = raw["assets"]
        .as_array()
        .ok_or_else(|| "发布中未找到安装包".to_owned())?;
    let apk = assets
        .iter()
        .find(|a| a["name"].as_str().is_some_and(|n| valid_apk_name(n.trim())))
        .ok_or_else(|| "发布中未找到 APK 安装包".to_owned())?;
    let apk_name = apk["name"].as_str().unwrap_or_default().trim().to_owned();
    let apk_size = apk["size"].as_u64().unwrap_or(0);
    if apk_size == 0 || apk_size > MAX_APK_BYTES {
        return Err("安装包体积异常".into());
    }
    let apk_url_raw = apk["browser_download_url"]
        .as_str()
        .unwrap_or_default()
        .trim();
    let release_url_raw = raw["html_url"].as_str().unwrap_or_default().trim();
    let (apk_url, release_url) = if strict_urls {
        (
            validate_download_url(apk_url_raw)?,
            validate_release_url(release_url_raw)?,
        )
    } else {
        (apk_url_raw.to_owned(), release_url_raw.to_owned())
    };
    let sha256 = apk["digest"]
        .as_str()
        .and_then(|d| d.trim().strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .filter(|h| valid_sha256_hex(h))
        .ok_or_else(|| "安装包缺少 SHA-256 校验值".to_owned())?;
    let version = version_from_apk_name(&apk_name)
        .or_else(|| {
            raw["tag_name"]
                .as_str()
                .map(|t| t.trim().trim_start_matches(['v', 'V']).to_owned())
                .filter(|v| !v.is_empty() && v != "beta-latest")
        })
        .ok_or_else(|| "更新信息缺少版本号".to_owned())?;
    let commit = extract_short_commit_from_body(body).unwrap_or_else(|| {
        raw["target_commitish"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(7)
            .collect::<String>()
            .to_ascii_lowercase()
    });
    let built_at = raw["updated_at"]
        .as_str()
        .or_else(|| raw["published_at"].as_str())
        .and_then(|ts| chrono::DateTime::parse_from_rfc3339(ts).ok())
        .map(|dt| dt.timestamp().max(0) as u64)
        .unwrap_or(0);
    let notes = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```") && !l.starts_with("<!--"))
        .take(4)
        .collect::<Vec<_>>()
        .join("\n");

    Ok(UpdateManifest {
        version,
        version_code: 0,
        commit,
        built_at,
        apk_name,
        apk_url,
        apk_size,
        sha256,
        release_url,
        notes,
    })
}

struct PartFileGuard {
    path: Option<PathBuf>,
}

impl PartFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        self.path = None;
    }
}

impl Drop for PartFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

/// Downloads the APK from `manifest.apk_url`, verifies its byte size and SHA-256
/// digest, and moves it atomically into `<data_dir>/updates/<apk_name>`.
pub async fn download_and_verify_apk<F>(
    data_dir: &Path,
    manifest: &UpdateManifest,
    on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64) + Send,
{
    download_and_verify_inner(data_dir, manifest, true, on_progress).await
}

async fn download_and_verify_inner<F>(
    data_dir: &Path,
    manifest: &UpdateManifest,
    strict_urls: bool,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64) + Send,
{
    if !valid_apk_name(&manifest.apk_name) || !valid_sha256_hex(&manifest.sha256) {
        return Err("更新包校验参数无效".into());
    }
    if strict_urls {
        validate_download_url(&manifest.apk_url)?;
    }

    let updates_dir = data_dir.join("updates");
    fs::create_dir_all(&updates_dir).map_err(|_| "无法创建更新缓存目录".to_owned())?;
    let final_path = updates_dir.join(&manifest.apk_name);

    // Reuse an already downloaded and verified APK if the user is retrying after
    // granting unknown-sources installation permission.
    if final_path.is_file() && verify_existing_apk(&final_path, manifest).unwrap_or(false) {
        on_progress(manifest.apk_size, manifest.apk_size);
        return Ok(final_path);
    }

    let part_path = updates_dir.join(format!("{}.part", manifest.apk_name));
    let _ = fs::remove_file(&part_path);
    let mut guard = PartFileGuard::new(part_path.clone());

    let client = build_http_client(None, strict_redirects_flag(strict_urls))?;
    let resp = client
        .get(&manifest.apk_url)
        .send()
        .await
        .map_err(|_| "无法下载更新包，请检查网络或改用浏览器下载".to_owned())?;
    if !resp.status().is_success() {
        return Err(format!("下载失败（HTTP {}）", resp.status().as_u16()));
    }
    let total = resp
        .content_length()
        .filter(|&len| len > 0)
        .unwrap_or(manifest.apk_size);
    if total > MAX_APK_BYTES {
        return Err("安装包体积超出限制".into());
    }

    let mut file = File::create(&part_path).map_err(|_| "无法写入更新缓存文件".to_owned())?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_reported_bytes: u64 = 0;
    let mut last_report = Instant::now();
    let mut stream = resp.bytes_stream();

    on_progress(0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "下载中断，请重试或改用浏览器下载".to_owned())?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_APK_BYTES {
            return Err("安装包体积超出限制".into());
        }
        file.write_all(&chunk)
            .map_err(|_| "写入失败，请检查设备剩余空间".to_owned())?;
        hasher.update(&chunk);
        if downloaded.saturating_sub(last_reported_bytes) >= PROGRESS_BYTES_STEP
            || last_report.elapsed() >= PROGRESS_INTERVAL
        {
            last_reported_bytes = downloaded;
            last_report = Instant::now();
            on_progress(downloaded, total.max(downloaded));
        }
    }
    file.sync_all()
        .map_err(|_| "写入失败，请检查设备剩余空间".to_owned())?;
    drop(file);

    if manifest.apk_size > 0 && downloaded != manifest.apk_size {
        return Err("安装包下载不完整，请重试".into());
    }
    let digest = encode_hex(&hasher.finalize());
    if digest != manifest.sha256 {
        return Err("安装包 SHA-256 校验失败，已中止安装".into());
    }
    on_progress(downloaded, downloaded);
    fs::rename(&part_path, &final_path).map_err(|_| "无法保存更新包文件".to_owned())?;
    guard.disarm();
    Ok(final_path)
}

const fn strict_redirects_flag(strict_urls: bool) -> bool {
    strict_urls
}

fn verify_existing_apk(path: &Path, manifest: &UpdateManifest) -> Result<bool, std::io::Error> {
    let meta = fs::metadata(path)?;
    if manifest.apk_size > 0 && meta.len() != manifest.apk_size {
        return Ok(false);
    }
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(encode_hex(&hasher.finalize()) == manifest.sha256)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Removes leftover update APK and partial files from previous sessions.
pub fn cleanup_stale_updates(data_dir: &Path) {
    let dir = data_dir.join("updates");
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
}

#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0))
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn sample_manifest(
        version: &str,
        version_code: u64,
        commit: &str,
        built_at: u64,
    ) -> UpdateManifest {
        UpdateManifest {
            version: version.into(),
            version_code,
            commit: commit.into(),
            built_at,
            apk_name: format!("MiaoBili-LIM-{version}-arm64-v8a-release.apk"),
            apk_url: format!(
                "https://github.com/Zioywishing/miaoBBMusic/releases/download/v{version}/MiaoBili-LIM-{version}-arm64-v8a-release.apk"
            ),
            apk_size: 1024,
            sha256: "a".repeat(64),
            release_url: format!(
                "https://github.com/Zioywishing/miaoBBMusic/releases/tag/v{version}"
            ),
            notes: "test notes".into(),
        }
    }

    #[test]
    fn channel_detection_maps_release_beta_and_debug() {
        assert_eq!(
            Channel::from_android("com.miaobili.lim", false),
            Channel::Release
        );
        assert_eq!(
            Channel::from_android("com.miaobili.lim.beta", false),
            Channel::Beta
        );
        assert_eq!(
            Channel::from_android("com.miaobili.lim", true),
            Channel::Debug
        );
        assert_eq!(
            Channel::from_android("com.miaobili.lim.fixtures", false),
            Channel::Debug
        );
    }

    #[test]
    fn version_comparison_handles_release_beta_rolling_and_downgrade() {
        let android_release = BuildInfo {
            channel: Channel::Release,
            version: "0.3.2".into(),
            version_code: 10,
            commit: "aaaaaaa".into(),
            built_at: 1000,
            is_android: true,
        };
        assert!(is_newer(
            &android_release,
            &sample_manifest("0.3.3", 11, "bbbbbbb", 2000)
        ));
        assert!(!is_newer(
            &android_release,
            &sample_manifest("0.3.2", 10, "bbbbbbb", 2000)
        ));
        // Never downgrade even if semver string looks higher.
        assert!(!is_newer(
            &android_release,
            &sample_manifest("0.3.9", 9, "bbbbbbb", 2000)
        ));

        let android_beta = BuildInfo {
            channel: Channel::Beta,
            version: "0.3.2-beta".into(),
            version_code: 10,
            commit: "aaaaaaa".into(),
            built_at: 2000,
            is_android: true,
        };
        // Rolling beta update on same versionCode with newer commit timestamp.
        assert!(is_newer(
            &android_beta,
            &sample_manifest("0.3.2-beta", 10, "bbbbbbb", 3000)
        ));
        // Same commit is not newer.
        assert!(!is_newer(
            &android_beta,
            &sample_manifest("0.3.2-beta", 10, "aaaaaaa", 3000)
        ));
        // Newer local build must not be prompted to install an older CI beta-latest.
        assert!(!is_newer(
            &android_beta,
            &sample_manifest("0.3.2-beta", 10, "ccccccc", 1500)
        ));
        // Higher versionCode is always newer.
        assert!(is_newer(
            &android_beta,
            &sample_manifest("0.3.3-beta", 11, "ccccccc", 1500)
        ));

        let desktop_release = BuildInfo {
            channel: Channel::Release,
            version: "0.3.2".into(),
            version_code: 0,
            commit: "aaaaaaa".into(),
            built_at: 1000,
            is_android: false,
        };
        assert!(is_newer(
            &desktop_release,
            &sample_manifest("0.3.3", 11, "bbbbbbb", 2000)
        ));
        assert!(!is_newer(
            &desktop_release,
            &sample_manifest("0.3.2", 10, "bbbbbbb", 2000)
        ));
        assert!(!is_newer(
            &desktop_release,
            &sample_manifest("0.3.2-beta", 10, "bbbbbbb", 2000)
        ));
    }

    #[test]
    fn manifest_and_url_validation_reject_untrusted_targets() {
        let valid = json!({
            "version": "0.3.3",
            "versionCode": 11,
            "commit": "1234567",
            "builtAt": 1798550000u64,
            "apkName": "MiaoBili-LIM-0.3.3-arm64-v8a-release.apk",
            "apkUrl": "https://github.com/Zioywishing/miaoBBMusic/releases/download/v0.3.3/MiaoBili-LIM-0.3.3-arm64-v8a-release.apk",
            "apkSize": 2048,
            "sha256": "0123456789abcdef".repeat(4),
            "releaseUrl": "https://github.com/Zioywishing/miaoBBMusic/releases/tag/v0.3.3",
            "notes": "修复若干问题"
        });
        assert!(parse_manifest(&valid.to_string()).is_ok());

        for mut bad in [
            {
                let mut v = valid.clone();
                v["apkUrl"] = json!("https://evil.example.com/app.apk");
                v
            },
            {
                let mut v = valid.clone();
                v["apkName"] = json!("../escape.apk");
                v
            },
            {
                let mut v = valid.clone();
                v["sha256"] = json!("not-hex");
                v
            },
            {
                let mut v = valid.clone();
                v["releaseUrl"] = json!("https://github.com/other/repo/releases/tag/v1");
                v
            },
        ] {
            let _ = &mut bad;
            assert!(parse_manifest(&bad.to_string()).is_err(), "{bad}");
        }

        assert!(is_allowed_redirect_url(
            &reqwest::Url::parse(
                "https://objects.githubusercontent.com/github-production-release-asset/123"
            )
            .unwrap()
        ));
        assert!(is_allowed_redirect_url(
            &reqwest::Url::parse("https://release-assets.githubusercontent.com/abc").unwrap()
        ));
        assert!(!is_allowed_redirect_url(
            &reqwest::Url::parse("http://objects.githubusercontent.com/abc").unwrap()
        ));
        assert!(!is_allowed_redirect_url(
            &reqwest::Url::parse("https://evil.example.com/app.apk").unwrap()
        ));
    }

    async fn serve_once(body: Vec<u8>, status: &str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_owned();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut req = [0u8; 1024];
                let _ = sock.read(&mut req).await;
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(header.as_bytes()).await;
                let _ = sock.write_all(&body).await;
                let _ = sock.shutdown().await;
            }
        });
        format!("http://{addr}/asset")
    }

    #[tokio::test]
    async fn download_verifies_sha256_and_cleans_up_on_mismatch() {
        let payload = b"fake-apk-binary-payload-0.3.3".to_vec();
        let good_sha = encode_hex(&Sha256::digest(&payload));
        let dir = tempfile::tempdir().unwrap();

        let ok_url = serve_once(payload.clone(), "200 OK").await;
        let ok_manifest = UpdateManifest {
            apk_url: ok_url,
            apk_size: payload.len() as u64,
            sha256: good_sha,
            ..sample_manifest("0.3.3", 11, "1234567", 2000)
        };
        let mut last = (0, 0);
        let path = download_and_verify_inner(dir.path(), &ok_manifest, false, |d, t| {
            last = (d, t);
        })
        .await
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), payload);
        assert_eq!(last, (payload.len() as u64, payload.len() as u64));

        // Cleanup removes verified APK cleanly.
        cleanup_stale_updates(dir.path());
        assert!(!path.exists());

        // Mismatched SHA-256 fails and deletes the temporary .part file.
        let bad_url = serve_once(payload.clone(), "200 OK").await;
        let bad_manifest = UpdateManifest {
            apk_url: bad_url,
            apk_size: payload.len() as u64,
            sha256: "f".repeat(64),
            ..sample_manifest("0.3.3", 11, "1234567", 2000)
        };
        let err = download_and_verify_inner(dir.path(), &bad_manifest, false, |_, _| {})
            .await
            .unwrap_err();
        assert!(err.contains("SHA-256"), "{err}");
        assert!(
            !dir.path()
                .join("updates")
                .join(&bad_manifest.apk_name)
                .exists()
        );
        assert!(
            !dir.path()
                .join("updates")
                .join(format!("{}.part", bad_manifest.apk_name))
                .exists()
        );
    }

    #[test]
    fn github_api_fallback_parses_embedded_manifest_and_legacy_assets() {
        let sha = "3bc544eccc9e189c4aaf1ea54186c8476544a784c85f075518a131ac88f5b4be";
        let legacy = json!({
            "tag_name": "beta-latest",
            "html_url": "https://github.com/Zioywishing/miaoBBMusic/releases/tag/beta-latest",
            "updated_at": "2026-12-29T13:49:09Z",
            "body": "Automated Beta build from `beta` (`382699e`) at 2026-12-29 13:48 UTC.",
            "assets": [{
                "name": "MiaoBili-LIM-0.3.2-beta-arm64-v8a.apk",
                "size": 19974646u64,
                "digest": format!("sha256:{sha}"),
                "browser_download_url": "https://github.com/Zioywishing/miaoBBMusic/releases/download/beta-latest/MiaoBili-LIM-0.3.2-beta-arm64-v8a.apk"
            }]
        });
        let parsed = parse_github_release_api(&legacy.to_string(), true).unwrap();
        assert_eq!(parsed.version, "0.3.2-beta");
        assert_eq!(parsed.commit, "382699e");
        assert_eq!(parsed.sha256, sha);
        assert!(parsed.built_at > 0);

        let embedded_json = json!({
            "version": "0.3.3",
            "versionCode": 11,
            "commit": "abcdef0",
            "builtAt": 1798552000u64,
            "apkName": "MiaoBili-LIM-0.3.3-arm64-v8a-release.apk",
            "apkUrl": "https://github.com/Zioywishing/miaoBBMusic/releases/download/v0.3.3/MiaoBili-LIM-0.3.3-arm64-v8a-release.apk",
            "apkSize": 20000000u64,
            "sha256": sha,
            "releaseUrl": "https://github.com/Zioywishing/miaoBBMusic/releases/tag/v0.3.3",
            "notes": "修复更新链路"
        });
        let with_marker = json!({
            "tag_name": "v0.3.3",
            "html_url": "https://github.com/Zioywishing/miaoBBMusic/releases/tag/v0.3.3",
            "body": format!("Release notes\n\n<!-- miaobili-update:{embedded_json} -->"),
            "assets": []
        });
        let parsed_embedded = parse_github_release_api(&with_marker.to_string(), true).unwrap();
        assert_eq!(parsed_embedded.version, "0.3.3");
        assert_eq!(parsed_embedded.version_code, 11);
        assert_eq!(parsed_embedded.notes, "修复更新链路");
    }
}
