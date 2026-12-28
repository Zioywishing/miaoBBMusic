use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use miaobb_native_core::infrastructure::http::{ResettableClient, webpki_client_builder};
use miaobb_native_core::infrastructure::media_gateway::{
    UPSTREAM_BOUNDED_CHUNK_BYTES, host_prefers_bounded_range, parse_content_range_header,
    permits_bilibili_cookie, permits_secure_media_url, should_retry_bounded_range,
};
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, ORIGIN, RANGE, REFERER};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, Semaphore};

use crate::source::{PlayableStream, SourceAdapter, SourceError, prioritize_cdn_urls};

pub const OFFLINE_DOWNLOADS_STATE_KEY: &str = "offline_downloads_v1";
pub const DEFAULT_OFFLINE_QUOTA_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB (UXO #5)
pub const MIN_OFFLINE_QUOTA_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB
pub const MAX_OFFLINE_QUOTA_BYTES: u64 = 20 * 1024 * 1024 * 1024; // 20 GiB
pub const MAX_OFFLINE_DOWNLOAD_RECORDS: usize = 500;
const MAX_CONCURRENT_DOWNLOADS: usize = 2;
const CHROME_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineDownloadRecord {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub video_id: String,
    #[serde(default)]
    pub part_id: String,
    #[serde(default)]
    pub aid: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub part_title: String,
    #[serde(default)]
    pub creator: String,
    #[serde(default)]
    pub author_id: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub cover_file: Option<String>,
    /// "video" | "audio"
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub quality: u32,
    #[serde(default)]
    pub audio_quality: Option<u32>,
    #[serde(default)]
    pub video_mime: String,
    #[serde(default)]
    pub audio_mime: String,
    /// "queued" | "downloading" | "paused" | "completed" | "failed"
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub speed_bytes_per_sec: u64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineDownloadsState {
    #[serde(default = "default_quota_bytes")]
    pub quota_bytes: u64,
    #[serde(default)]
    pub items: Vec<OfflineDownloadRecord>,
}

impl Default for OfflineDownloadsState {
    fn default() -> Self {
        Self {
            quota_bytes: DEFAULT_OFFLINE_QUOTA_BYTES,
            items: Vec::new(),
        }
    }
}

fn default_quota_bytes() -> u64 {
    DEFAULT_OFFLINE_QUOTA_BYTES
}

pub fn clamp_quota_bytes(bytes: u64) -> u64 {
    bytes.clamp(MIN_OFFLINE_QUOTA_BYTES, MAX_OFFLINE_QUOTA_BYTES)
}

pub fn offline_entry_id(video_id: &str, part_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(video_id.trim().as_bytes());
    hasher.update(b"::");
    hasher.update(part_id.trim().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Clone)]
struct ActiveDownloadHandle {
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    done: Arc<Notify>,
}

impl ActiveDownloadHandle {
    fn new() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
            finished: Arc::new(AtomicBool::new(false)),
            done: Arc::new(Notify::new()),
        }
    }

    fn mark_finished(&self) {
        self.finished.store(true, Ordering::Release);
        self.done.notify_waiters();
    }

    async fn wait_finished(&self) {
        while !self.finished.load(Ordering::Acquire) {
            self.done.notified().await;
        }
    }
}

struct FinishGuard {
    id: String,
    handle: ActiveDownloadHandle,
    active: Arc<Mutex<HashMap<String, ActiveDownloadHandle>>>,
}

impl Drop for FinishGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.active.lock()
            && map
                .get(&self.id)
                .is_some_and(|current| Arc::ptr_eq(&current.finished, &self.handle.finished))
        {
            map.remove(&self.id);
        }
        self.handle.mark_finished();
    }
}

#[derive(Clone, Debug)]
pub struct CompletedOfflineFiles {
    pub record: OfflineDownloadRecord,
    pub video_path: Option<PathBuf>,
    pub audio_path: PathBuf,
    pub cover_path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct OfflineDownloadManager {
    media_dir: PathBuf,
    semaphore: Arc<Semaphore>,
    active: Arc<Mutex<HashMap<String, ActiveDownloadHandle>>>,
    http_client: ResettableClient,
    #[cfg(test)]
    allow_insecure_for_test: bool,
}

impl OfflineDownloadManager {
    pub(crate) fn new(data_dir: &Path) -> Result<Self, std::io::Error> {
        let media_dir = data_dir.join("offline_media");
        std::fs::create_dir_all(&media_dir)?;
        let http_client = ResettableClient::new(|| {
            webpki_client_builder()
                .user_agent(CHROME_USER_AGENT)
                .referer(true)
                .connect_timeout(Duration::from_secs(10))
                .read_timeout(Duration::from_secs(20))
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() < 10 && permits_secure_media_url(attempt.url()) {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
        })
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(Self {
            media_dir,
            semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS)),
            active: Arc::new(Mutex::new(HashMap::new())),
            http_client,
            #[cfg(test)]
            allow_insecure_for_test: false,
        })
    }

    pub fn reset_network_connections(&self) {
        let _ = self.http_client.reset();
    }

    pub fn entry_dir(&self, safe_id: &str) -> PathBuf {
        // Guard against any corrupted/non-hex safe_id ever touching outside media_dir.
        let valid = safe_id.len() == 64 && safe_id.bytes().all(|b| b.is_ascii_hexdigit());
        if valid {
            self.media_dir.join(safe_id)
        } else {
            self.media_dir.join(offline_entry_id(safe_id, "sanitized"))
        }
    }

    pub fn load_state(&self, store: &SqliteUserDataStore) -> Result<OfflineDownloadsState, String> {
        let raw = store
            .read_state(OFFLINE_DOWNLOADS_STATE_KEY)
            .map_err(|e| e.to_string())?;
        let Some(value) = raw else {
            return Ok(OfflineDownloadsState::default());
        };
        let mut parsed =
            serde_json::from_value::<OfflineDownloadsState>(value).unwrap_or_default();
        parsed.quota_bytes = clamp_quota_bytes(parsed.quota_bytes);
        Ok(parsed)
    }

    pub fn save_state(
        &self,
        store: &SqliteUserDataStore,
        state: &OfflineDownloadsState,
    ) -> Result<(), String> {
        let val = serde_json::to_value(state).map_err(|e| e.to_string())?;
        store
            .write_state(OFFLINE_DOWNLOADS_STATE_KEY, &val)
            .map_err(|e| e.to_string())
    }

    /// Startup recovery: reset stale `downloading`/`queued` records to `paused` and sweep orphan dirs.
    pub fn recover_on_startup(&self, store: &SqliteUserDataStore) -> Result<(), String> {
        let mut state = self.load_state(store)?;
        let mut dirty = false;
        let mut live_ids = HashSet::new();
        for item in &mut state.items {
            live_ids.insert(item.id.clone());
            if matches!(item.status.as_str(), "downloading" | "queued") {
                item.status = "paused".into();
                item.speed_bytes_per_sec = 0;
                item.updated_at = now_unix_secs();
                dirty = true;
            }
        }
        if dirty {
            self.save_state(store, &state)?;
        }
        if let Ok(entries) = std::fs::read_dir(&self.media_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if !live_ids.contains(name_str.as_ref()) {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = std::fs::remove_dir_all(&path);
                    } else {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn total_used_bytes(&self, state: &OfflineDownloadsState) -> u64 {
        state
            .items
            .iter()
            .map(|item| item.downloaded_bytes)
            .sum()
    }

    pub fn lookup_completed(
        &self,
        store: &SqliteUserDataStore,
        video_id: &str,
        part_id: &str,
    ) -> Option<CompletedOfflineFiles> {
        let id = offline_entry_id(video_id, part_id);
        let state = self.load_state(store).ok()?;
        let record = state
            .items
            .into_iter()
            .find(|item| item.id == id && item.status == "completed")?;
        self.verify_completed_files(record)
    }

    pub fn lookup_completed_by_video(
        &self,
        store: &SqliteUserDataStore,
        video_id: &str,
    ) -> Vec<CompletedOfflineFiles> {
        let Ok(state) = self.load_state(store) else {
            return Vec::new();
        };
        state
            .items
            .into_iter()
            .filter(|item| item.video_id == video_id && item.status == "completed")
            .filter_map(|record| self.verify_completed_files(record))
            .collect()
    }

    pub fn cover_path_for(&self, record: &OfflineDownloadRecord) -> Option<PathBuf> {
        let file_name = record.cover_file.as_deref()?;
        if file_name != "cover.bin" {
            return None;
        }
        let path = self.entry_dir(&record.id).join("cover.bin");
        path.is_file().then_some(path)
    }

    fn verify_completed_files(
        &self,
        record: OfflineDownloadRecord,
    ) -> Option<CompletedOfflineFiles> {
        let dir = self.entry_dir(&record.id);
        let audio_path = dir.join("audio.m4s");
        if !audio_path.is_file() {
            return None;
        }
        let video_path = if record.mode == "video" {
            let vp = dir.join("video.m4s");
            if !vp.is_file() {
                return None;
            }
            Some(vp)
        } else {
            None
        };
        let cover_path = self.cover_path_for(&record);
        Some(CompletedOfflineFiles {
            record,
            video_path,
            audio_path,
            cover_path,
        })
    }

    pub fn set_quota(
        &self,
        store: &SqliteUserDataStore,
        quota_bytes: u64,
    ) -> Result<OfflineDownloadsState, String> {
        let mut state = self.load_state(store)?;
        state.quota_bytes = clamp_quota_bytes(quota_bytes);
        self.save_state(store, &state)?;
        Ok(state)
    }

    pub fn enqueue_or_update(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
        source: Arc<dyn SourceAdapter>,
        record: OfflineDownloadRecord,
    ) -> Result<OfflineDownloadRecord, String> {
        let id = record.id.clone();
        let saved_record = {
            let store = store_arc.lock().expect("storage lock poisoned");
            let mut state = self.load_state(&store)?;
            let used = self.total_used_bytes(&state);
            let existing_pos = state.items.iter().position(|item| item.id == id);
            if existing_pos.is_none() {
                if state.items.len() >= MAX_OFFLINE_DOWNLOAD_RECORDS {
                    return Err(format!(
                        "offline downloads limit reached (max {MAX_OFFLINE_DOWNLOAD_RECORDS})"
                    ));
                }
                if used >= state.quota_bytes {
                    return Err("offline storage quota exceeded".into());
                }
            } else if let Some(pos) = existing_pos {
                let existing = &state.items[pos];
                if existing.status == "completed"
                    && existing.mode == record.mode
                    && self.verify_completed_files(existing.clone()).is_some()
                {
                    return Ok(existing.clone());
                }
                if matches!(existing.status.as_str(), "downloading" | "queued") {
                    return Ok(existing.clone());
                }
            }
            let mut rec = record;
            rec.status = "queued".into();
            rec.error = None;
            rec.speed_bytes_per_sec = 0;
            rec.updated_at = now_unix_secs();
            if let Some(pos) = existing_pos {
                // Keep existing downloaded_bytes if resuming same mode
                if state.items[pos].mode == rec.mode {
                    rec.downloaded_bytes = state.items[pos].downloaded_bytes;
                    rec.total_bytes = state.items[pos].total_bytes;
                    rec.created_at = state.items[pos].created_at;
                }
                state.items[pos] = rec.clone();
            } else {
                rec.created_at = rec.updated_at;
                state.items.insert(0, rec.clone());
            }
            self.save_state(&store, &state)?;
            rec
        };
        self.spawn_worker(store_arc, source, saved_record.id.clone());
        Ok(saved_record)
    }

    pub async fn pause(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
        id: &str,
    ) -> Result<Option<OfflineDownloadRecord>, String> {
        let handle = self.active.lock().expect("active lock").get(id).cloned();
        if let Some(h) = handle {
            h.pause.store(true, Ordering::Release);
            h.wait_finished().await;
        }
        let updated = {
            let store = store_arc.lock().expect("storage lock poisoned");
            let mut state = self.load_state(&store)?;
            let found = if let Some(item) = state.items.iter_mut().find(|item| item.id == id) {
                if item.status != "completed" {
                    item.status = "paused".into();
                    item.speed_bytes_per_sec = 0;
                    item.updated_at = now_unix_secs();
                }
                Some(item.clone())
            } else {
                None
            };
            if found.is_some() {
                self.save_state(&store, &state)?;
            }
            found
        };
        Ok(updated)
    }

    pub fn resume(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
        source: Arc<dyn SourceAdapter>,
        id: &str,
    ) -> Result<Option<OfflineDownloadRecord>, String> {
        let record = {
            let store = store_arc.lock().expect("storage lock poisoned");
            let mut state = self.load_state(&store)?;
            let used = self.total_used_bytes(&state);
            let Some(item) = state.items.iter_mut().find(|item| item.id == id) else {
                return Ok(None);
            };
            if item.status == "completed" {
                return Ok(Some(item.clone()));
            }
            if used >= state.quota_bytes {
                return Err("offline storage quota exceeded".into());
            }
            if matches!(item.status.as_str(), "downloading" | "queued") {
                return Ok(Some(item.clone()));
            }
            item.status = "queued".into();
            item.error = None;
            item.speed_bytes_per_sec = 0;
            item.updated_at = now_unix_secs();
            let cloned = item.clone();
            self.save_state(&store, &state)?;
            cloned
        };
        self.spawn_worker(store_arc, source, record.id.clone());
        Ok(Some(record))
    }

    pub async fn cancel_or_remove(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
        id: &str,
    ) -> Result<bool, String> {
        let handle = self.active.lock().expect("active lock").get(id).cloned();
        if let Some(h) = handle {
            h.cancel.store(true, Ordering::Release);
            h.wait_finished().await;
        }
        let dir = self.entry_dir(id);
        let _ = tokio::fs::remove_dir_all(&dir).await;
        let removed = {
            let store = store_arc.lock().expect("storage lock poisoned");
            let mut state = self.load_state(&store)?;
            let before = state.items.len();
            state.items.retain(|item| item.id != id);
            let changed = state.items.len() != before;
            if changed {
                self.save_state(&store, &state)?;
            }
            changed
        };
        Ok(removed)
    }

    pub async fn clear_all(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
    ) -> Result<u64, String> {
        let handles: Vec<ActiveDownloadHandle> = {
            let map = self.active.lock().expect("active lock");
            map.values().cloned().collect()
        };
        for h in &handles {
            h.cancel.store(true, Ordering::Release);
        }
        for h in &handles {
            h.wait_finished().await;
        }
        let cleared_bytes = {
            let store = store_arc.lock().expect("storage lock poisoned");
            let mut state = self.load_state(&store)?;
            let total = self.total_used_bytes(&state);
            state.items.clear();
            self.save_state(&store, &state)?;
            total
        };
        if let Ok(mut entries) = tokio::fs::read_dir(&self.media_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let path = entry.path();
                if path.is_dir() {
                    let _ = tokio::fs::remove_dir_all(&path).await;
                } else {
                    let _ = tokio::fs::remove_file(&path).await;
                }
            }
        }
        Ok(cleared_bytes)
    }

    fn spawn_worker(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
        source: Arc<dyn SourceAdapter>,
        id: String,
    ) {
        let handle = ActiveDownloadHandle::new();
        {
            let mut active = self.active.lock().expect("active lock");
            if active.contains_key(&id) {
                return;
            }
            active.insert(id.clone(), handle.clone());
        }
        let mgr = self.clone();
        tokio::spawn(async move {
            let _guard = FinishGuard {
                id: id.clone(),
                handle: handle.clone(),
                active: mgr.active.clone(),
            };
            mgr.run_download_job(store_arc, source, &id, handle).await;
        });
    }

    async fn run_download_job(
        &self,
        store_arc: Arc<Mutex<SqliteUserDataStore>>,
        source: Arc<dyn SourceAdapter>,
        id: &str,
        handle: ActiveDownloadHandle,
    ) {
        let Ok(_permit) = self.semaphore.clone().acquire_owned().await else {
            return;
        };
        if handle.cancel.load(Ordering::Acquire) {
            return;
        }
        if handle.pause.load(Ordering::Acquire) {
            self.update_record_status(&store_arc, id, "paused", None, 0);
            return;
        }

        let Some(record) = self.read_record(&store_arc, id) else {
            return;
        };
        self.update_record_status(&store_arc, id, "downloading", None, 0);

        let dir = self.entry_dir(id);
        if let Err(err) = tokio::fs::create_dir_all(&dir).await {
            self.update_record_status(&store_arc, id, "failed", Some(err.to_string()), 0);
            return;
        }

        // Best-effort cover download (never fails the job)
        if !record.cover_url.trim().is_empty() && !dir.join("cover.bin").is_file() {
            if let Ok(parsed) = reqwest::Url::parse(&record.cover_url)
                && permits_secure_media_url(&parsed)
                && let Ok(resp) = self
                    .http_client
                    .get(parsed)
                    .header(REFERER, "https://www.bilibili.com/")
                    .header(ORIGIN, "https://www.bilibili.com")
                    .send()
                    .await
                && resp.status().is_success()
                && let Ok(bytes) = resp.bytes().await
                && !bytes.is_empty()
                && bytes.len() <= 5 * 1024 * 1024
            {
                let cover_part = dir.join("cover.bin.part");
                let cover_final = dir.join("cover.bin");
                if tokio::fs::write(&cover_part, &bytes).await.is_ok()
                    && tokio::fs::rename(&cover_part, &cover_final).await.is_ok()
                {
                    self.mutate_record(&store_arc, id, |rec| {
                        rec.cover_file = Some("cover.bin".into());
                    });
                }
            }
        }

        let playback = match source
            .playback_sources_with_codecs(
                &record.video_id,
                &record.part_id,
                record.quality,
                record.audio_quality,
                true,
                false,
            )
            .await
        {
            Ok(p) => p,
            Err(err) => {
                self.update_record_status(
                    &store_arc,
                    id,
                    "failed",
                    Some(humanize_download_error(&err)),
                    0,
                );
                return;
            }
        };

        let is_video_mode = record.mode == "video";
        let audio_stream = playback.audio.unwrap_or_else(|| playback.video.clone());
        let video_stream = is_video_mode.then_some(playback.video);

        self.mutate_record(&store_arc, id, |rec| {
            rec.audio_mime = if audio_stream.content_type.trim().is_empty() {
                "audio/mp4".into()
            } else {
                audio_stream.content_type.clone()
            };
            if let Some(ref v) = video_stream {
                rec.video_mime = if v.content_type.trim().is_empty() {
                    "video/mp4".into()
                } else {
                    v.content_type.clone()
                };
            }
        });

        let audio_part = dir.join("audio.m4s.part");
        let audio_final = dir.join("audio.m4s");
        let video_part = dir.join("video.m4s.part");
        let video_final = dir.join("video.m4s");

        let mut base_done: u64 = 0;
        let mut known_total: u64 = 0;

        // 1. Download audio stream
        if audio_final.is_file() {
            let sz = tokio::fs::metadata(&audio_final).await.map_or(0, |m| m.len());
            base_done += sz;
            known_total += sz;
        } else {
            let mut last_tick = Instant::now();
            let mut last_bytes: u64 = 0;
            let mut ema_speed: f64 = 0.0;
            let res = self
                .download_stream_resumable(
                    &audio_stream,
                    &audio_part,
                    &audio_final,
                    &handle,
                    |cur_done, cur_total| {
                        let dt = last_tick.elapsed().as_secs_f64();
                        if dt >= 0.2 {
                            let delta = cur_done.saturating_sub(last_bytes) as f64;
                            let inst = delta / dt;
                            ema_speed = if ema_speed <= 0.0 {
                                inst
                            } else {
                                ema_speed * 0.65 + inst * 0.35
                            };
                            last_bytes = cur_done;
                            last_tick = Instant::now();
                        }
                        self.mutate_record(&store_arc, id, |rec| {
                            rec.downloaded_bytes = base_done + cur_done;
                            if let Some(t) = cur_total {
                                rec.total_bytes = rec.total_bytes.max(base_done + t);
                            }
                            rec.speed_bytes_per_sec = ema_speed.round() as u64;
                            rec.updated_at = now_unix_secs();
                        });
                    },
                )
                .await;
            match res {
                Ok(written) => {
                    base_done += written;
                    known_total += written;
                }
                Err(DownloadStop::Paused) => {
                    self.update_record_status(&store_arc, id, "paused", None, 0);
                    return;
                }
                Err(DownloadStop::Cancelled) => return,
                Err(DownloadStop::Failed(msg)) => {
                    self.update_record_status(&store_arc, id, "failed", Some(msg), 0);
                    return;
                }
            }
        }

        // 2. Download video stream if video mode
        if let Some(ref v_stream) = video_stream {
            if video_final.is_file() {
                let sz = tokio::fs::metadata(&video_final).await.map_or(0, |m| m.len());
                base_done += sz;
                known_total += sz;
            } else {
                let mut last_tick = Instant::now();
                let mut last_bytes: u64 = 0;
                let mut ema_speed: f64 = 0.0;
                let res = self
                    .download_stream_resumable(
                        v_stream,
                        &video_part,
                        &video_final,
                        &handle,
                        |cur_done, cur_total| {
                            let dt = last_tick.elapsed().as_secs_f64();
                            if dt >= 0.2 {
                                let delta = cur_done.saturating_sub(last_bytes) as f64;
                                let inst = delta / dt;
                                ema_speed = if ema_speed <= 0.0 {
                                    inst
                                } else {
                                    ema_speed * 0.65 + inst * 0.35
                                };
                                last_bytes = cur_done;
                                last_tick = Instant::now();
                            }
                            self.mutate_record(&store_arc, id, |rec| {
                                rec.downloaded_bytes = base_done + cur_done;
                                if let Some(t) = cur_total {
                                    rec.total_bytes = base_done + t;
                                }
                                rec.speed_bytes_per_sec = ema_speed.round() as u64;
                                rec.updated_at = now_unix_secs();
                            });
                        },
                    )
                    .await;
                match res {
                    Ok(written) => {
                        base_done += written;
                        known_total += written;
                    }
                    Err(DownloadStop::Paused) => {
                        self.update_record_status(&store_arc, id, "paused", None, 0);
                        return;
                    }
                    Err(DownloadStop::Cancelled) => return,
                    Err(DownloadStop::Failed(msg)) => {
                        self.update_record_status(&store_arc, id, "failed", Some(msg), 0);
                        return;
                    }
                }
            }
        }

        self.mutate_record(&store_arc, id, |rec| {
            rec.status = "completed".into();
            rec.downloaded_bytes = base_done;
            rec.total_bytes = known_total.max(base_done);
            rec.speed_bytes_per_sec = 0;
            rec.error = None;
            rec.updated_at = now_unix_secs();
        });
    }

    async fn download_stream_resumable<F>(
        &self,
        stream: &PlayableStream,
        part_path: &Path,
        final_path: &Path,
        handle: &ActiveDownloadHandle,
        mut on_progress: F,
    ) -> Result<u64, DownloadStop>
    where
        F: FnMut(u64, Option<u64>),
    {
        if let Some(ref bytes) = stream.bytes {
            if handle.cancel.load(Ordering::Acquire) {
                return Err(DownloadStop::Cancelled);
            }
            let mut file = tokio::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(part_path)
                .await
                .map_err(|e| DownloadStop::Failed(e.to_string()))?;
            let total = bytes.len() as u64;
            let mut written: u64 = 0;
            for chunk in bytes.chunks(64 * 1024) {
                if handle.cancel.load(Ordering::Acquire) {
                    return Err(DownloadStop::Cancelled);
                }
                if handle.pause.load(Ordering::Acquire) {
                    let _ = file.flush().await;
                    return Err(DownloadStop::Paused);
                }
                file.write_all(chunk)
                    .await
                    .map_err(|e| DownloadStop::Failed(e.to_string()))?;
                written += chunk.len() as u64;
                on_progress(written, Some(total));
            }
            file.sync_all()
                .await
                .map_err(|e| DownloadStop::Failed(e.to_string()))?;
            drop(file);
            tokio::fs::rename(part_path, final_path)
                .await
                .map_err(|e| DownloadStop::Failed(e.to_string()))?;
            return Ok(written);
        }

        let ordered = prioritize_cdn_urls(&stream.url, &stream.backup_urls);
        if ordered.is_empty() {
            return Err(DownloadStop::Failed("no download URLs available".into()));
        }

        let mut last_error = "all mirrors failed".to_owned();
        for url in &ordered {
            let Ok(parsed) = reqwest::Url::parse(url) else {
                continue;
            };
            #[cfg(test)]
            let url_ok = permits_secure_media_url(&parsed)
                || (self.allow_insecure_for_test && matches!(parsed.scheme(), "http" | "https"));
            #[cfg(not(test))]
            let url_ok = permits_secure_media_url(&parsed);
            if !url_ok {
                last_error = "insecure media URL rejected".into();
                continue;
            }

            let mut existing_len = tokio::fs::metadata(part_path).await.map_or(0, |m| m.len());
            let referer = stream
                .referer
                .as_deref()
                .map(str::trim)
                .filter(|r| !r.is_empty())
                .unwrap_or("https://www.bilibili.com/");
            let build_request = |range_header: String| {
                let mut req = self
                    .http_client
                    .get(parsed.clone())
                    .header(REFERER, referer)
                    .header(ORIGIN, "https://www.bilibili.com")
                    .header(RANGE, range_header);
                if let Some(ref cookie) = stream.cookie_header
                    && permits_bilibili_cookie(&parsed)
                {
                    req = req.header(reqwest::header::COOKIE, cookie.as_str());
                }
                req
            };

            let chunk_size = UPSTREAM_BOUNDED_CHUNK_BYTES;
            let mut use_bounded = host_prefers_bounded_range(url);
            let initial_range = if use_bounded {
                format!("bytes={existing_len}-{}", existing_len + chunk_size - 1)
            } else {
                format!("bytes={existing_len}-")
            };

            let mut resp = match build_request(initial_range).send().await {
                Ok(r) => r,
                Err(err) => {
                    last_error = err.to_string();
                    continue;
                }
            };
            if !use_bounded && should_retry_bounded_range(resp.status()) {
                use_bounded = true;
                let bounded_range =
                    format!("bytes={existing_len}-{}", existing_len + chunk_size - 1);
                resp = match build_request(bounded_range).send().await {
                    Ok(r) => r,
                    Err(err) => {
                        last_error = err.to_string();
                        continue;
                    }
                };
            }
            let status = resp.status();

            // 416 Range Not Satisfiable: check if file is already fully downloaded!
            if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing_len > 0 {
                let total_from_header = resp
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range_total);
                if total_from_header.is_some_and(|total| existing_len >= total) {
                    tokio::fs::rename(part_path, final_path)
                        .await
                        .map_err(|e| DownloadStop::Failed(e.to_string()))?;
                    return Ok(existing_len);
                }
                let _ = tokio::fs::remove_file(part_path).await;
                last_error = "range mismatch; retrying from start".into();
                continue;
            }

            if status.is_redirection()
                || matches!(status.as_u16(), 403 | 404 | 410 | 412)
                || status.is_server_error()
            {
                last_error = format!("HTTP {}", status.as_u16());
                continue;
            }
            if !status.is_success() {
                last_error = format!("HTTP {}", status.as_u16());
                continue;
            }

            let parsed_cr = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_header);

            let (mut file, mut downloaded, total_expected) =
                if status == reqwest::StatusCode::PARTIAL_CONTENT {
                    let total = parsed_cr
                        .and_then(|cr| cr.total)
                        .or_else(|| {
                            resp.headers()
                                .get(CONTENT_RANGE)
                                .and_then(|v| v.to_str().ok())
                                .and_then(parse_content_range_total)
                        })
                        .or_else(|| resp.content_length().map(|len| existing_len + len));
                    if existing_len > 0 {
                        let f = tokio::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(part_path)
                            .await
                            .map_err(|e| DownloadStop::Failed(e.to_string()))?;
                        (f, existing_len, total)
                    } else {
                        let f = tokio::fs::OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(true)
                            .open(part_path)
                            .await
                            .map_err(|e| DownloadStop::Failed(e.to_string()))?;
                        (f, 0, total)
                    }
                } else {
                    // Server returned 200 OK (ignored Range) -> restart cleanly from byte 0
                    existing_len = 0;
                    use_bounded = false;
                    let total = resp
                        .headers()
                        .get(CONTENT_LENGTH)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse::<u64>().ok())
                        .or_else(|| resp.content_length());
                    let f = tokio::fs::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
                        .open(part_path)
                        .await
                        .map_err(|e| DownloadStop::Failed(e.to_string()))?;
                    (f, existing_len, total)
                };

            on_progress(downloaded, total_expected);
            let mut stream_ok = true;
            loop {
                loop {
                    if handle.cancel.load(Ordering::Acquire) {
                        drop(file);
                        return Err(DownloadStop::Cancelled);
                    }
                    if handle.pause.load(Ordering::Acquire) {
                        let _ = file.flush().await;
                        drop(file);
                        return Err(DownloadStop::Paused);
                    }
                    match resp.chunk().await {
                        Ok(Some(chunk)) => {
                            file.write_all(&chunk)
                                .await
                                .map_err(|e| DownloadStop::Failed(e.to_string()))?;
                            downloaded += chunk.len() as u64;
                            on_progress(downloaded, total_expected);
                        }
                        Ok(None) => break,
                        Err(err) => {
                            last_error = err.to_string();
                            let _ = file.flush().await;
                            stream_ok = false;
                            break;
                        }
                    }
                }
                if !stream_ok {
                    break;
                }
                let Some(total) = total_expected else {
                    break;
                };
                if !use_bounded || downloaded >= total {
                    break;
                }
                let next_end = downloaded.saturating_add(chunk_size - 1).min(total - 1);
                let next_range = format!("bytes={downloaded}-{next_end}");
                let next_resp = match build_request(next_range).send().await {
                    Ok(r) => r,
                    Err(err) => {
                        last_error = err.to_string();
                        let _ = file.flush().await;
                        stream_ok = false;
                        break;
                    }
                };
                if next_resp.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                    last_error = format!("HTTP {}", next_resp.status().as_u16());
                    let _ = file.flush().await;
                    stream_ok = false;
                    break;
                }
                let next_cr = next_resp
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range_header);
                if next_cr.is_none_or(|cr| cr.start != downloaded) {
                    last_error = "unexpected continuation content-range".into();
                    let _ = file.flush().await;
                    stream_ok = false;
                    break;
                }
                resp = next_resp;
            }
            if !stream_ok {
                continue;
            }
            if let Some(expected) = total_expected
                && downloaded < expected
            {
                last_error = format!("truncated stream ({downloaded}/{expected})");
                let _ = file.flush().await;
                continue;
            }
            if downloaded == 0 {
                last_error = "empty media stream".into();
                continue;
            }
            file.sync_all()
                .await
                .map_err(|e| DownloadStop::Failed(e.to_string()))?;
            drop(file);
            tokio::fs::rename(part_path, final_path)
                .await
                .map_err(|e| DownloadStop::Failed(e.to_string()))?;
            return Ok(downloaded);
        }
        Err(DownloadStop::Failed(last_error))
    }

    fn read_record(
        &self,
        store_arc: &Arc<Mutex<SqliteUserDataStore>>,
        id: &str,
    ) -> Option<OfflineDownloadRecord> {
        let store = store_arc.lock().expect("storage lock poisoned");
        self.load_state(&store)
            .ok()?
            .items
            .into_iter()
            .find(|item| item.id == id)
    }

    fn mutate_record<F>(
        &self,
        store_arc: &Arc<Mutex<SqliteUserDataStore>>,
        id: &str,
        mutate: F,
    ) where
        F: FnOnce(&mut OfflineDownloadRecord),
    {
        let store = store_arc.lock().expect("storage lock poisoned");
        if let Ok(mut state) = self.load_state(&store)
            && let Some(item) = state.items.iter_mut().find(|item| item.id == id)
        {
            mutate(item);
            let _ = self.save_state(&store, &state);
        }
    }

    fn update_record_status(
        &self,
        store_arc: &Arc<Mutex<SqliteUserDataStore>>,
        id: &str,
        status: &str,
        error: Option<String>,
        speed: u64,
    ) {
        self.mutate_record(store_arc, id, |rec| {
            rec.status = status.to_owned();
            rec.error = error;
            rec.speed_bytes_per_sec = speed;
            rec.updated_at = now_unix_secs();
        });
    }
}

#[derive(Debug)]
enum DownloadStop {
    Paused,
    Cancelled,
    Failed(String),
}

fn parse_content_range_total(header: &str) -> Option<u64> {
    let (_, total_str) = header.trim().rsplit_once('/')?;
    if total_str == "*" {
        return None;
    }
    total_str.trim().parse::<u64>().ok()
}

pub(crate) fn humanize_download_error(err: &SourceError) -> String {
    let raw = err.to_string();
    if raw.contains("PLAYBACK_VIP_OR_CHARGING_REQUIRED") {
        return "需大会员或充电观看，暂无法缓存".into();
    }
    if raw.contains("PLAYBACK_REGION_RESTRICTED") {
        return "因版权或地区限制，暂无法缓存".into();
    }
    if raw.contains("PLAYBACK_CHEESE_UNSUPPORTED") {
        return "B 站课堂内容暂不支持缓存".into();
    }
    if raw.contains("PLAYBACK_VIDEO_UNAVAILABLE") || raw.contains("code -404") || raw.contains("-404") {
        return "视频或剧集已失效，无法缓存".into();
    }
    if matches!(err, SourceError::NotAuthenticated) || raw.contains("code -101") {
        return "请先登录 B 站账号后再尝试缓存".into();
    }
    raw
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn range_206_resumes_from_partial_file_and_200_restarts_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let mut mgr = OfflineDownloadManager::new(dir.path()).unwrap();
        mgr.allow_insecure_for_test = true;

        let full_payload = b"0123456789ABCDEF".to_vec();
        let seen_range = Arc::new(Mutex::new(Option::<String>::None));

        // 1. Server honoring HTTP 206 Partial Content
        let listener_206 = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr_206 = listener_206.local_addr().unwrap();
        let payload_206 = full_payload.clone();
        let seen_range_task = seen_range.clone();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener_206.accept().await {
                let mut buf = [0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let range_line = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    .map(|l| l.split_once(':').unwrap().1.trim().to_owned());
                *seen_range_task.lock().unwrap() = range_line;
                let tail = &payload_206[5..];
                let resp = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-15/16\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    tail.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.write_all(tail).await;
            }
        });

        let work = dir.path().join("r206");
        std::fs::create_dir_all(&work).unwrap();
        let part_path = work.join("audio.m4s.part");
        let final_path = work.join("audio.m4s");
        std::fs::write(&part_path, &full_payload[..5]).unwrap();

        let stream_206 = PlayableStream {
            url: format!("http://{addr_206}/audio.m4s"),
            backup_urls: Vec::new(),
            content_type: "audio/mp4".into(),
            cookie_header: None,
            bytes: None,
            quality: 30280,
            referer: None,
        };
        let handle = ActiveDownloadHandle::new();
        let bytes_206 = mgr
            .download_stream_resumable(&stream_206, &part_path, &final_path, &handle, |_, _| {})
            .await
            .ok()
            .expect("206 resume should succeed");
        assert_eq!(bytes_206, 16);
        assert_eq!(seen_range.lock().unwrap().as_deref(), Some("bytes=5-"));
        assert!(!part_path.exists());
        assert_eq!(std::fs::read(&final_path).unwrap(), full_payload);

        // 2. Server ignoring Range and returning 200 OK -> restarts cleanly without duplicating prefix!
        let listener_200 = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr_200 = listener_200.local_addr().unwrap();
        let payload_200 = full_payload.clone();
        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener_200.accept().await {
                let mut buf = [0u8; 2048];
                let _ = socket.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload_200.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.write_all(&payload_200).await;
            }
        });

        let work2 = dir.path().join("r200");
        std::fs::create_dir_all(&work2).unwrap();
        let part_path2 = work2.join("audio.m4s.part");
        let final_path2 = work2.join("audio.m4s");
        std::fs::write(&part_path2, b"STALE").unwrap();

        let stream_200 = PlayableStream {
            url: format!("http://{addr_200}/audio.m4s"),
            backup_urls: Vec::new(),
            content_type: "audio/mp4".into(),
            cookie_header: None,
            bytes: None,
            quality: 30280,
            referer: None,
        };
        let bytes_200 = mgr
            .download_stream_resumable(&stream_200, &part_path2, &final_path2, &handle, |_, _| {})
            .await
            .ok()
            .expect("200 restart should succeed");
        assert_eq!(bytes_200, 16);
        assert_eq!(std::fs::read(&final_path2).unwrap(), full_payload);
    }

    #[tokio::test]
    async fn concurrency_semaphore_caps_at_2_and_startup_sweeps_orphan_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let store = SqliteUserDataStore::open(&dir.path().join("od.sqlite3")).unwrap();
        let mgr = OfflineDownloadManager::new(dir.path()).unwrap();

        // Create an orphan directory + a stale "downloading" record
        let orphan_dir = dir.path().join("offline_media").join("deadbeef");
        std::fs::create_dir_all(&orphan_dir).unwrap();
        std::fs::write(orphan_dir.join("stale.part"), b"junk").unwrap();
        let stale_id = offline_entry_id("BV1STALE", "100");
        std::fs::create_dir_all(mgr.entry_dir(&stale_id)).unwrap();
        mgr.save_state(
            &store,
            &OfflineDownloadsState {
                quota_bytes: DEFAULT_OFFLINE_QUOTA_BYTES,
                items: vec![OfflineDownloadRecord {
                    id: stale_id.clone(),
                    video_id: "BV1STALE".into(),
                    part_id: "100".into(),
                    mode: "audio".into(),
                    status: "downloading".into(),
                    ..Default::default()
                }],
            },
        )
        .unwrap();

        mgr.recover_on_startup(&store).unwrap();
        assert!(!orphan_dir.exists(), "orphan directory must be swept on startup");
        assert!(mgr.entry_dir(&stale_id).exists(), "referenced dir stays");
        let recovered = mgr.load_state(&store).unwrap();
        assert_eq!(recovered.items[0].status, "paused");

        // Verify semaphore enforces <= 2 concurrent permits across 4 simultaneous tasks
        let current = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let mut tasks = Vec::new();
        for _ in 0..4 {
            let sem = mgr.semaphore.clone();
            let cur = current.clone();
            let peak = max_seen.clone();
            tasks.push(tokio::spawn(async move {
                let _permit = sem.acquire_owned().await.unwrap();
                let now = cur.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                cur.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        for t in tasks {
            t.await.unwrap();
        }
        assert!(
            max_seen.load(Ordering::SeqCst) <= 2,
            "concurrency must be <= 2"
        );
    }

    #[test]
    fn humanize_download_error_maps_pgc_vip_region_cheese_and_404_cleanly() {
        use miaobb_native_core::infrastructure::bilibili::BilibiliError;

        let vip = SourceError::Bilibili(BilibiliError::Api {
            code: -10400,
            message: "PLAYBACK_VIP_OR_CHARGING_REQUIRED: vip only".into(),
        });
        assert_eq!(humanize_download_error(&vip), "需大会员或充电观看，暂无法缓存");

        let region = SourceError::Bilibili(BilibiliError::Api {
            code: -10403,
            message: "PLAYBACK_REGION_RESTRICTED: area limit".into(),
        });
        assert_eq!(humanize_download_error(&region), "因版权或地区限制，暂无法缓存");

        let cheese = SourceError::Bilibili(BilibiliError::Api {
            code: -404,
            message: "PLAYBACK_CHEESE_UNSUPPORTED".into(),
        });
        assert_eq!(humanize_download_error(&cheese), "B 站课堂内容暂不支持缓存");

        let missing = SourceError::Bilibili(BilibiliError::Api {
            code: -404,
            message: "nothing".into(),
        });
        assert_eq!(humanize_download_error(&missing), "视频或剧集已失效，无法缓存");
    }

    #[tokio::test]
    async fn download_stream_forwards_custom_pgc_referer_header() {
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen_referer = Arc::new(Mutex::new(String::new()));
        let seen_clone = seen_referer.clone();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            for line in req.lines() {
                if line.to_ascii_lowercase().starts_with("referer:") {
                    *seen_clone.lock().unwrap() = line.split_once(':').unwrap().1.trim().to_owned();
                }
            }
            let body = b"pgc-free-ep-stream-bytes";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.write_all(body).await.unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        let mut mgr = OfflineDownloadManager::new(dir.path()).unwrap();
        mgr.allow_insecure_for_test = true;
        let part_path = dir.path().join("ep216794.part");
        let final_path = dir.path().join("ep216794.m4s");
        let stream = crate::source::PlayableStream {
            url: format!("http://{addr}/ep216794.m4s"),
            backup_urls: Vec::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            referer: Some("https://www.bilibili.com/bangumi/play/ep216794".into()),
            bytes: None,
            quality: 80,
        };
        let handle = ActiveDownloadHandle::new();
        let total = mgr
            .download_stream_resumable(&stream, &part_path, &final_path, &handle, |_, _| {})
            .await
            .unwrap();
        server.await.unwrap();
        assert_eq!(total, 24);
        assert_eq!(
            seen_referer.lock().unwrap().as_str(),
            "https://www.bilibili.com/bangumi/play/ep216794"
        );
    }

    #[tokio::test]
    async fn download_stream_recovers_from_overseas_cdn_403_via_bounded_range() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let payload: Vec<u8> = b"OVERSEAS_AKAMAI_STREAM_PAYLOAD_OK".to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = payload.clone();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let data = data.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 2048];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let range = req.lines().find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("range").then(|| v.trim().to_owned())
                    });
                    // Reject missing or open-ended Range (`bytes=0-`), accept bounded `bytes=0-<end>`.
                    let bounded = range.as_deref().and_then(|r| {
                        let (s, e) = r.strip_prefix("bytes=")?.split_once('-')?;
                        if s.is_empty() || e.is_empty() {
                            return None;
                        }
                        let start: usize = s.parse().ok()?;
                        let end: usize = e.parse().ok()?;
                        Some((start, end.min(data.len() - 1)))
                    });
                    if let Some((start, end)) = bounded {
                        let slice = &data[start..=end];
                        let resp = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len(),
                            slice.len()
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let _ = sock.write_all(slice).await;
                    } else {
                        let _ = sock
                            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndeny")
                            .await;
                    }
                });
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let mut mgr = OfflineDownloadManager::new(dir.path()).unwrap();
        mgr.allow_insecure_for_test = true;
        let part_path = dir.path().join("overseas.part");
        let final_path = dir.path().join("overseas.m4s");
        let stream = crate::source::PlayableStream {
            url: format!("http://{addr}/overseas.m4s"),
            backup_urls: Vec::new(),
            content_type: "video/mp4".into(),
            cookie_header: None,
            referer: None,
            bytes: None,
            quality: 80,
        };
        let handle = ActiveDownloadHandle::new();
        let written = mgr
            .download_stream_resumable(&stream, &part_path, &final_path, &handle, |_, _| {})
            .await
            .unwrap();
        assert_eq!(written, payload.len() as u64);
        assert_eq!(std::fs::read(&final_path).unwrap(), payload);
    }
}
