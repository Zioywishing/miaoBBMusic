use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::application::ports::{ApplicationError, FavoriteRepository};
use crate::domain::catalog::SubtitleCue;
use crate::domain::favorites::{FavoriteNode, FavoriteTree};

const MAX_WATCH_HISTORY_ITEMS: usize = 200;
const MAX_SEARCH_HISTORY_ITEMS: usize = 30;
const MAX_BOOKMARKS_PER_SCOPE: usize = 50;
const MAX_BOOKMARK_LABEL_CHARS: usize = 40;
const MAX_THUMBHASH_ENTRIES: usize = 4096;

pub const MAX_BACKUP_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_BACKUP_TREE_DEPTH: usize = 10;
pub const MAX_BACKUP_FOLDERS: usize = 200;
pub const MAX_BACKUP_VIDEOS: usize = 5000;
pub const MAX_BACKUP_BOOKMARKS: usize = 2000;
pub const MIN_BACKUP_BOOKMARK_SPAN_MS: u64 = 100;
const MAX_BACKUP_FOLDER_VIDEO_REFS: usize = 50_000;

pub const MAX_SAVED_QUEUE_ITEMS: usize = 100;
const SAVED_QUEUE_STATE_KEY: &str = "saved_queue_v1";

fn default_saved_queue_index() -> i32 {
    -1
}

fn default_saved_queue_play_mode() -> String {
    "order".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQueueItem {
    pub video_id: String,
    #[serde(default)]
    pub part_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_id: Option<String>,
    #[serde(default)]
    pub cover_id: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedQueueState {
    #[serde(default)]
    pub items: Vec<SavedQueueItem>,
    #[serde(default = "default_saved_queue_index")]
    pub current_index: i32,
    #[serde(default = "default_saved_queue_play_mode")]
    pub play_mode: String,
}

impl Default for SavedQueueState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            current_index: -1,
            play_mode: "order".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoBackupFolderNode {
    pub name: String,
    #[serde(default)]
    pub video_ids: Vec<String>,
    #[serde(default)]
    pub children: Vec<MiaoBackupFolderNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoBackupFavorites {
    pub root_name: String,
    #[serde(default)]
    pub video_ids: Vec<String>,
    #[serde(default)]
    pub children: Vec<MiaoBackupFolderNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoBackupVideo {
    pub video_id: String,
    #[serde(default)]
    pub bvid: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub creator: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub cover_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoBackupBookmark {
    pub video_id: String,
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub start_ms: u64,
    #[serde(default)]
    pub end_ms: u64,
    #[serde(default)]
    pub created_at: u64,
}

pub const AUDIO_SCENES_STATE_KEY: &str = "audio_scenes_v1";
pub const MAX_AUDIO_SCENES: usize = 20;
pub const MAX_AUDIO_SCENE_NAME_CHARS: usize = 32;
pub const MAX_AUDIO_SCENE_NODES: usize = 16;
pub const MAX_AUDIO_SCENE_PARAMS_PER_NODE: usize = 64;
pub const MAX_AUDIO_SCENE_CONFIG_BYTES: usize = 8 * 1024;
const MAX_BACKUP_AUDIO_SCENES: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAudioSceneNode {
    pub plugin_id: String,
    pub node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<BTreeMap<String, f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAudioScene {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub nodes: Vec<StoredAudioSceneNode>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSceneSaveInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<StoredAudioSceneNode>,
}

pub const LOCAL_LYRICS_STATE_KEY: &str = "local_lyrics_v1";
pub const MAX_LOCAL_LYRICS_SCOPES: usize = 50;
pub const MAX_LOCAL_LYRICS_CUES: usize = 5_000;
pub const MAX_LOCAL_LYRICS_LABEL_CHARS: usize = 80;
pub const MAX_LOCAL_LYRICS_CUE_CHARS: usize = 500;
pub const MAX_LOCAL_LYRICS_PAYLOAD_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredLocalLyrics {
    pub scope_key: String,
    pub video_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    pub label: String,
    pub format: String,
    #[serde(default)]
    pub cues: Vec<SubtitleCue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary_cues: Vec<SubtitleCue>,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalLyricsSaveInput {
    pub video_id: String,
    pub part_id: Option<String>,
    pub label: String,
    pub format: String,
    pub cues: Vec<SubtitleCue>,
    pub secondary_cues: Vec<SubtitleCue>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiagnosticsCounts {
    pub folders: usize,
    pub favorite_videos: usize,
    pub watch_history: usize,
    pub bookmarks: usize,
    pub audio_scenes: usize,
    pub local_lyrics: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiaoBackupV1 {
    pub schema_version: u32,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub exported_at: String,
    pub favorites: MiaoBackupFavorites,
    #[serde(default)]
    pub videos: Vec<MiaoBackupVideo>,
    #[serde(default)]
    pub bookmarks: Vec<MiaoBackupBookmark>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_scenes: Vec<StoredAudioScene>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryExportStats {
    pub folders: usize,
    pub videos: usize,
    pub bookmarks: usize,
    pub audio_scenes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryExportJson {
    pub filename: String,
    pub mime_type: String,
    pub content: String,
    pub stats: LibraryExportStats,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryExportM3u8 {
    pub filename: String,
    pub mime_type: String,
    pub content: String,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryImportMode {
    Merge,
    Subfolder,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryImportSummary {
    pub imported_folders: usize,
    pub imported_videos: usize,
    pub imported_bookmarks: usize,
    pub imported_audio_scenes: usize,
    pub skipped_duplicates: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFavoriteVideo {
    pub id: String,
    pub bvid: String,
    pub title: String,
    pub creator: String,
    pub duration_ms: u64,
    pub cover_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredLoopBookmark {
    pub id: String,
    pub video_id: String,
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub start_ms: u64,
    #[serde(default)]
    pub end_ms: u64,
    #[serde(default)]
    pub created_at: u64,
}

pub fn format_bookmark_default_label(start_ms: u64, end_ms: u64) -> String {
    fn fmt_mm_ss(ms: u64) -> String {
        let total_secs = ms / 1_000;
        let minutes = total_secs / 60;
        let seconds = total_secs % 60;
        format!("{minutes:02}:{seconds:02}")
    }
    format!("片段 {}–{}", fmt_mm_ss(start_ms), fmt_mm_ss(end_ms))
}

pub fn normalize_bookmark_label(raw: Option<&str>, start_ms: u64, end_ms: u64) -> String {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        return format_bookmark_default_label(start_ms, end_ms);
    }
    trimmed.chars().take(MAX_BOOKMARK_LABEL_CHARS).collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredWatchHistoryItem {
    pub video_id: String,
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_id: Option<String>,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub watched_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub resume_playback: bool,
    pub follow_system: bool,
    #[serde(default, flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

impl FavoriteRepository for SqliteUserDataStore {
    fn load_favorites(&self) -> Result<FavoriteTree, ApplicationError> {
        SqliteUserDataStore::load_favorites(self)
            .map_err(|error| ApplicationError::Repository(error.to_string()))
    }

    fn save_favorites(&self, tree: &FavoriteTree) -> Result<(), ApplicationError> {
        SqliteUserDataStore::save_favorites(self, tree)
            .map_err(|error| ApplicationError::Repository(error.to_string()))
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            resume_playback: true,
            follow_system: false,
            extra: Default::default(),
        }
    }
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite storage failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("stored JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid backup format: {0}")]
    InvalidBackupFormat(String),
    #[error("storage item not found: {0}")]
    NotFound(String),
    #[error("invalid storage input: {0}")]
    InvalidInput(String),
    #[error("{0}")]
    LimitExceeded(String),
}

pub struct SqliteUserDataStore {
    connection: Connection,
}

impl SqliteUserDataStore {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        }
        Self::from_connection(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, StorageError> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> Result<Self, StorageError> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS app_state (
               state_key TEXT PRIMARY KEY NOT NULL,
               state_json TEXT NOT NULL,
               updated_at INTEGER NOT NULL DEFAULT (unixepoch())
             );
             CREATE TABLE IF NOT EXISTS image_thumbhashes (
               url_hash TEXT PRIMARY KEY NOT NULL,
               thumbhash BLOB NOT NULL,
               updated_at INTEGER NOT NULL DEFAULT (unixepoch())
             );
             CREATE INDEX IF NOT EXISTS idx_image_thumbhashes_updated
               ON image_thumbhashes(updated_at);",
        )?;
        Ok(Self { connection })
    }

    pub fn read_all_state(
        &self,
    ) -> Result<std::collections::BTreeMap<String, serde_json::Value>, StorageError> {
        let mut statement = self
            .connection
            .prepare("SELECT state_key,state_json FROM app_state")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut values = std::collections::BTreeMap::new();
        for row in rows {
            let (key, value) = row?;
            values.insert(key, serde_json::from_str(&value)?);
        }
        Ok(values)
    }

    pub fn read_state(&self, key: &str) -> Result<Option<serde_json::Value>, StorageError> {
        self.load_json(key)
    }

    pub fn write_state(&self, key: &str, value: &serde_json::Value) -> Result<(), StorageError> {
        self.save_json(key, value)
    }

    pub fn load_favorites(&self) -> Result<FavoriteTree, StorageError> {
        self.load_json("favorites")
            .map(|value| value.unwrap_or_else(|| FavoriteTree::new("本地收藏")))
    }

    pub fn save_favorites(&self, tree: &FavoriteTree) -> Result<(), StorageError> {
        self.save_json("favorites", tree)
    }

    pub fn load_favorite_videos(&self) -> Result<Vec<StoredFavoriteVideo>, StorageError> {
        self.load_json("favorite_videos")
            .map(|value| value.unwrap_or_default())
    }

    pub fn save_favorite_videos(&self, videos: &[StoredFavoriteVideo]) -> Result<(), StorageError> {
        self.save_json("favorite_videos", &videos)
    }

    pub fn save_favorite_state(
        &mut self,
        tree: &FavoriteTree,
        videos: &[StoredFavoriteVideo],
    ) -> Result<(), StorageError> {
        let tree_json = serde_json::to_string(tree)?;
        let videos_json = serde_json::to_string(videos)?;
        let transaction = self.connection.transaction()?;
        for (key, json) in [("favorites", tree_json), ("favorite_videos", videos_json)] {
            transaction.execute(
                "INSERT INTO app_state(state_key, state_json, updated_at)
                 VALUES (?1, ?2, unixepoch())
                 ON CONFLICT(state_key) DO UPDATE SET
                   state_json = excluded.state_json,
                   updated_at = excluded.updated_at",
                params![key, json],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn load_settings(&self) -> Result<AppSettings, StorageError> {
        self.load_json("settings")
            .map(|value| value.unwrap_or_default())
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), StorageError> {
        self.save_json("settings", settings)
    }

    pub fn load_session(&self) -> Result<Option<String>, StorageError> {
        self.load_json("bilibili_session")
    }

    pub fn save_session(&self, session: &str) -> Result<(), StorageError> {
        self.save_json("bilibili_session", &session)
    }

    pub fn clear_session(&self) -> Result<(), StorageError> {
        self.connection.execute(
            "DELETE FROM app_state WHERE state_key = ?1",
            params!["bilibili_session"],
        )?;
        Ok(())
    }

    pub fn load_watch_history(&self) -> Result<Vec<StoredWatchHistoryItem>, StorageError> {
        self.load_json("watch_history")
            .map(|value| value.unwrap_or_default())
    }

    pub fn upsert_watch_history(
        &self,
        item: StoredWatchHistoryItem,
    ) -> Result<Vec<StoredWatchHistoryItem>, StorageError> {
        let mut items = self.load_watch_history()?;
        items.retain(|existing| existing.video_id != item.video_id);
        items.insert(0, item);
        items.truncate(MAX_WATCH_HISTORY_ITEMS);
        self.save_json("watch_history", &items)?;
        Ok(items)
    }

    pub fn remove_watch_history(
        &self,
        video_id: &str,
    ) -> Result<Vec<StoredWatchHistoryItem>, StorageError> {
        let mut items = self.load_watch_history()?;
        items.retain(|existing| existing.video_id != video_id);
        self.save_json("watch_history", &items)?;
        Ok(items)
    }

    pub fn clear_watch_history(&self) -> Result<(), StorageError> {
        self.save_json::<Vec<StoredWatchHistoryItem>>("watch_history", &Vec::new())
    }

    pub fn load_search_history(&self) -> Result<Vec<String>, StorageError> {
        self.load_json("search_history")
            .map(|value| value.unwrap_or_default())
    }

    pub fn add_search_history(&self, keyword: &str) -> Result<Vec<String>, StorageError> {
        let trimmed = keyword.trim();
        let mut items = self.load_search_history()?;
        if trimmed.is_empty() {
            return Ok(items);
        }
        items.retain(|existing| existing != trimmed);
        items.insert(0, trimmed.to_owned());
        items.truncate(MAX_SEARCH_HISTORY_ITEMS);
        self.save_json("search_history", &items)?;
        Ok(items)
    }

    pub fn remove_search_history(&self, keyword: &str) -> Result<Vec<String>, StorageError> {
        let mut items = self.load_search_history()?;
        items.retain(|existing| existing != keyword);
        self.save_json("search_history", &items)?;
        Ok(items)
    }

    pub fn clear_search_history(&self) -> Result<(), StorageError> {
        self.save_json::<Vec<String>>("search_history", &Vec::new())
    }

    pub fn load_loop_bookmarks(
        &self,
        video_id: &str,
        part_id: Option<&str>,
    ) -> Result<Vec<StoredLoopBookmark>, StorageError> {
        let map: std::collections::BTreeMap<String, Vec<StoredLoopBookmark>> =
            self.load_json("loop_bookmarks")?.unwrap_or_default();
        let part_filter = part_id.map(str::trim).filter(|pid| !pid.is_empty());
        let mut items: Vec<StoredLoopBookmark> = map
            .get(video_id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|item| match part_filter {
                Some(pid) => item.part_id.as_deref() == Some(pid),
                None => true,
            })
            .collect();
        sort_loop_bookmarks(&mut items);
        Ok(items)
    }

    pub fn save_loop_bookmark(
        &self,
        mut item: StoredLoopBookmark,
    ) -> Result<(StoredLoopBookmark, Vec<StoredLoopBookmark>), StorageError> {
        item.video_id = item.video_id.trim().to_owned();
        item.part_id = item
            .part_id
            .as_deref()
            .map(str::trim)
            .filter(|pid| !pid.is_empty())
            .map(str::to_owned);
        item.label = normalize_bookmark_label(Some(&item.label), item.start_ms, item.end_ms);
        if item.id.trim().is_empty() {
            item.id = uuid::Uuid::new_v4().simple().to_string();
        }
        let mut map: std::collections::BTreeMap<String, Vec<StoredLoopBookmark>> =
            self.load_json("loop_bookmarks")?.unwrap_or_default();
        let entries = map.entry(item.video_id.clone()).or_default();
        entries.retain(|existing| existing.id != item.id);
        entries.push(item.clone());

        // Enforce cap of 50 bookmarks per (video_id, part_id), evicting oldest created_at first.
        loop {
            let scope_indices: Vec<usize> = entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.part_id == item.part_id)
                .map(|(index, _)| index)
                .collect();
            if scope_indices.len() <= MAX_BOOKMARKS_PER_SCOPE {
                break;
            }
            if let Some(&oldest_idx) = scope_indices
                .iter()
                .min_by_key(|&&idx| (entries[idx].created_at, idx))
            {
                entries.remove(oldest_idx);
            } else {
                break;
            }
        }

        sort_loop_bookmarks(entries);
        let mut scoped: Vec<StoredLoopBookmark> = entries
            .iter()
            .filter(|entry| match item.part_id.as_deref() {
                Some(pid) => entry.part_id.as_deref() == Some(pid),
                None => true,
            })
            .cloned()
            .collect();
        sort_loop_bookmarks(&mut scoped);
        self.save_json("loop_bookmarks", &map)?;
        Ok((item, scoped))
    }

    pub fn remove_loop_bookmark(
        &self,
        video_id: Option<&str>,
        part_id: Option<&str>,
        id: &str,
    ) -> Result<Vec<StoredLoopBookmark>, StorageError> {
        let mut map: std::collections::BTreeMap<String, Vec<StoredLoopBookmark>> =
            self.load_json("loop_bookmarks")?.unwrap_or_default();
        let resolved_video_id = video_id
            .map(str::trim)
            .filter(|vid| !vid.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                map.iter()
                    .find(|(_, items)| items.iter().any(|item| item.id == id))
                    .map(|(vid, _)| vid.clone())
            });
        let Some(target_video_id) = resolved_video_id else {
            return Ok(Vec::new());
        };
        if let Some(entries) = map.get_mut(&target_video_id) {
            entries.retain(|item| item.id != id);
            sort_loop_bookmarks(entries);
            if entries.is_empty() {
                map.remove(&target_video_id);
            }
        }
        self.save_json("loop_bookmarks", &map)?;
        let part_filter = part_id.map(str::trim).filter(|pid| !pid.is_empty());
        let mut remaining: Vec<StoredLoopBookmark> = map
            .get(&target_video_id)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|item| match part_filter {
                Some(pid) => item.part_id.as_deref() == Some(pid),
                None => true,
            })
            .collect();
        sort_loop_bookmarks(&mut remaining);
        Ok(remaining)
    }

    pub fn load_all_loop_bookmarks(
        &self,
    ) -> Result<BTreeMap<String, Vec<StoredLoopBookmark>>, StorageError> {
        self.load_json("loop_bookmarks")
            .map(|value| value.unwrap_or_default())
    }

    pub fn export_library_json(&self) -> Result<LibraryExportJson, StorageError> {
        let tree = self.load_favorites()?;
        let videos = self.load_favorite_videos()?;
        let bookmarks_map = self.load_all_loop_bookmarks()?;

        let root = tree.root();
        let favorites = MiaoBackupFavorites {
            root_name: root.name.clone(),
            video_ids: root.video_ids.clone(),
            children: root.children.iter().map(node_to_backup).collect(),
        };
        let folders = count_backup_folders(&favorites.children);

        let backup_videos: Vec<MiaoBackupVideo> = videos
            .into_iter()
            .map(|video| MiaoBackupVideo {
                video_id: video.id,
                bvid: video.bvid,
                title: video.title,
                creator: video.creator,
                duration_ms: video.duration_ms,
                cover_url: video.cover_url,
            })
            .collect();

        let mut backup_bookmarks: Vec<MiaoBackupBookmark> = Vec::new();
        for (_video_id, mut list) in bookmarks_map {
            sort_loop_bookmarks(&mut list);
            for item in list {
                backup_bookmarks.push(MiaoBackupBookmark {
                    video_id: item.video_id,
                    part_id: item.part_id,
                    label: item.label,
                    start_ms: item.start_ms,
                    end_ms: item.end_ms,
                    created_at: item.created_at,
                });
            }
        }

        let audio_scenes = self.load_audio_scenes()?;
        let (exported_at, date_str) = current_utc_iso_and_date();
        let stats = LibraryExportStats {
            folders,
            videos: backup_videos.len(),
            bookmarks: backup_bookmarks.len(),
            audio_scenes: audio_scenes.len(),
        };
        let backup = MiaoBackupV1 {
            schema_version: 1,
            app: "MiaoMusic".into(),
            exported_at,
            favorites,
            videos: backup_videos,
            bookmarks: backup_bookmarks,
            audio_scenes,
        };
        let content = serde_json::to_string_pretty(&backup)?;
        Ok(LibraryExportJson {
            filename: format!("miaomusic-backup-{date_str}.miaomusic.json"),
            mime_type: "application/json".into(),
            content,
            stats,
        })
    }

    pub fn export_folder_m3u8(&self, node_id: &str) -> Result<LibraryExportM3u8, StorageError> {
        let tree = self.load_favorites()?;
        let node = tree
            .find(node_id)
            .ok_or_else(|| StorageError::NotFound(format!("favorite node '{node_id}' not found")))?;
        let stored_videos = self.load_favorite_videos()?;
        let mut by_id: HashMap<&str, &StoredFavoriteVideo> = HashMap::new();
        for video in &stored_videos {
            by_id.insert(video.id.as_str(), video);
            if !video.bvid.is_empty() {
                by_id.entry(video.bvid.as_str()).or_insert(video);
            }
        }

        let playlist_name = sanitize_m3u8_text(&node.name);
        let mut lines = Vec::with_capacity(2 + node.video_ids.len() * 2);
        lines.push("#EXTM3U".to_owned());
        lines.push(format!(
            "#PLAYLIST:{}",
            if playlist_name.is_empty() {
                "本地收藏"
            } else {
                &playlist_name
            }
        ));

        let mut count = 0usize;
        for video_id in &node.video_ids {
            let meta = by_id.get(video_id.as_str()).copied();
            let raw_bvid = meta
                .map(|v| v.bvid.as_str())
                .filter(|b| !b.trim().is_empty())
                .unwrap_or(video_id.as_str());
            let safe_bvid = sanitize_m3u8_identifier(raw_bvid);
            if safe_bvid.is_empty() {
                continue;
            }
            let duration_secs = meta.map(|v| v.duration_ms / 1_000).unwrap_or(0);
            let title = meta.map(|v| sanitize_m3u8_text(&v.title)).unwrap_or_default();
            let creator = meta
                .map(|v| sanitize_m3u8_text(&v.creator))
                .unwrap_or_default();
            let display = match (creator.is_empty(), title.is_empty()) {
                (false, false) => format!("{creator} - {title}"),
                (true, false) => title,
                (false, true) => format!("{creator} - {safe_bvid}"),
                (true, true) => safe_bvid.clone(),
            };
            lines.push(format!("#EXTINF:{duration_secs},{display}"));
            lines.push(format!("https://www.bilibili.com/video/{safe_bvid}"));
            count += 1;
        }

        let mut content = lines.join("\n");
        content.push('\n');
        let safe_file = sanitize_filename_stem(&node.name);
        Ok(LibraryExportM3u8 {
            filename: format!("{safe_file}.m3u8"),
            mime_type: "audio/x-mpegurl".into(),
            content,
            count,
        })
    }

    pub fn import_library_json(
        &mut self,
        content: &str,
        mode: LibraryImportMode,
    ) -> Result<LibraryImportSummary, StorageError> {
        let backup = validate_backup_json(content)?;

        let existing_tree = self.load_favorites()?;
        let mut videos = self.load_favorite_videos()?;
        let mut bookmarks_map = self.load_all_loop_bookmarks()?;

        let mut summary = LibraryImportSummary::default();
        let mut root_node = existing_tree.root().clone();
        let mut folder_dup_video_ids: HashSet<String> = HashSet::new();

        match mode {
            LibraryImportMode::Merge => {
                merge_folder_contents(
                    &mut root_node,
                    &backup.favorites.video_ids,
                    &backup.favorites.children,
                    &mut summary,
                    &mut folder_dup_video_ids,
                );
            }
            LibraryImportMode::Subfolder => {
                let (_, date_str) = current_utc_iso_and_date();
                let mut container = FavoriteNode {
                    id: format!("folder-{}", uuid::Uuid::new_v4()),
                    name: format!("导入的收藏 · {date_str}"),
                    children: Vec::new(),
                    video_ids: Vec::new(),
                };
                summary.imported_folders += 1;
                merge_folder_contents(
                    &mut container,
                    &backup.favorites.video_ids,
                    &backup.favorites.children,
                    &mut summary,
                    &mut folder_dup_video_ids,
                );
                root_node.children.push(container);
            }
        }

        let merged_tree = FavoriteTree::restore(root_node)
            .map_err(|err| StorageError::InvalidBackupFormat(err.to_string()))?;

        let mut existing_video_ids: HashSet<String> =
            videos.iter().map(|video| video.id.clone()).collect();
        let mut video_meta_dup_ids: HashSet<String> = HashSet::new();
        for incoming in &backup.videos {
            let video_id = sanitize_plain_text(&incoming.video_id);
            let bvid_clean = sanitize_plain_text(&incoming.bvid);
            let effective_id = if !video_id.is_empty() {
                video_id
            } else {
                bvid_clean.clone()
            };
            if effective_id.is_empty() {
                continue;
            }
            let effective_bvid = if !bvid_clean.is_empty() {
                bvid_clean
            } else {
                effective_id.clone()
            };
            if existing_video_ids.contains(&effective_id) {
                if video_meta_dup_ids.insert(effective_id) {
                    summary.skipped_duplicates += 1;
                }
                continue;
            }
            existing_video_ids.insert(effective_id.clone());
            videos.push(StoredFavoriteVideo {
                id: effective_id,
                bvid: effective_bvid,
                title: sanitize_plain_text(&incoming.title),
                creator: sanitize_plain_text(&incoming.creator),
                duration_ms: incoming.duration_ms,
                cover_url: sanitize_plain_text(&incoming.cover_url),
            });
            summary.imported_videos += 1;
        }
        // Count folder-level duplicate video_ids that were not already counted in video metadata.
        for dup_vid in folder_dup_video_ids {
            if !video_meta_dup_ids.contains(&dup_vid) {
                summary.skipped_duplicates += 1;
            }
        }

        let now_ms = current_unix_millis();
        for incoming in &backup.bookmarks {
            let video_id = sanitize_plain_text(&incoming.video_id);
            if video_id.is_empty() {
                continue;
            }
            if incoming.end_ms <= incoming.start_ms
                || incoming.end_ms.saturating_sub(incoming.start_ms) < MIN_BACKUP_BOOKMARK_SPAN_MS
            {
                continue;
            }
            let part_id = incoming
                .part_id
                .as_deref()
                .map(sanitize_plain_text)
                .filter(|s| !s.is_empty());
            let entries = bookmarks_map.entry(video_id.clone()).or_default();
            let duplicate = entries.iter().any(|existing| {
                existing.part_id == part_id
                    && existing.start_ms == incoming.start_ms
                    && existing.end_ms == incoming.end_ms
            });
            if duplicate {
                summary.skipped_duplicates += 1;
                continue;
            }
            let scope_count = entries
                .iter()
                .filter(|existing| existing.part_id == part_id)
                .count();
            if scope_count >= MAX_BOOKMARKS_PER_SCOPE {
                // Non-destructive cap: preserve all existing user bookmarks.
                continue;
            }
            let label_clean = sanitize_plain_text(&incoming.label);
            let label =
                normalize_bookmark_label(Some(&label_clean), incoming.start_ms, incoming.end_ms);
            entries.push(StoredLoopBookmark {
                id: uuid::Uuid::new_v4().simple().to_string(),
                video_id,
                part_id,
                label,
                start_ms: incoming.start_ms,
                end_ms: incoming.end_ms,
                created_at: if incoming.created_at > 0 {
                    incoming.created_at
                } else {
                    now_ms
                },
            });
            summary.imported_bookmarks += 1;
        }
        bookmarks_map.retain(|_, entries| {
            sort_loop_bookmarks(entries);
            !entries.is_empty()
        });

        let mut merged_scenes = self.load_audio_scenes()?;
        let scenes_touched = !backup.audio_scenes.is_empty();
        if scenes_touched {
            let mut existing_names: HashSet<String> = merged_scenes
                .iter()
                .map(|scene| scene.name.trim().to_lowercase())
                .collect();
            let mut existing_ids: HashSet<String> =
                merged_scenes.iter().map(|scene| scene.id.clone()).collect();
            for incoming in &backup.audio_scenes {
                let (name, nodes) = validate_audio_scene_fields(&incoming.name, &incoming.nodes)
                    .map_err(|err| StorageError::InvalidBackupFormat(err.to_string()))?;
                let lower = name.to_lowercase();
                if existing_names.contains(&lower) || merged_scenes.len() >= MAX_AUDIO_SCENES {
                    summary.skipped_duplicates += 1;
                    continue;
                }
                let candidate_id = sanitize_plain_text(&incoming.id);
                let id = if !candidate_id.is_empty() && !existing_ids.contains(&candidate_id) {
                    candidate_id
                } else {
                    format!("scene-{}", uuid::Uuid::new_v4().simple())
                };
                let created_at = if incoming.created_at > 0 {
                    incoming.created_at
                } else {
                    now_ms
                };
                let updated_at = if incoming.updated_at > 0 {
                    incoming.updated_at
                } else {
                    created_at
                };
                existing_names.insert(lower);
                existing_ids.insert(id.clone());
                merged_scenes.push(StoredAudioScene {
                    id,
                    name,
                    created_at,
                    updated_at,
                    nodes,
                });
                summary.imported_audio_scenes += 1;
            }
            sort_audio_scenes(&mut merged_scenes);
        }

        // Serialize all payloads before opening SQLite transaction for atomic commit.
        let tree_json = serde_json::to_string(&merged_tree)?;
        let videos_json = serde_json::to_string(&videos)?;
        let bookmarks_json = serde_json::to_string(&bookmarks_map)?;
        let scenes_json = scenes_touched
            .then(|| serde_json::to_string(&merged_scenes))
            .transpose()?;

        let transaction = self.connection.transaction()?;
        for (key, json) in [
            ("favorites", tree_json),
            ("favorite_videos", videos_json),
            ("loop_bookmarks", bookmarks_json),
        ] {
            transaction.execute(
                "INSERT INTO app_state(state_key, state_json, updated_at)
                 VALUES (?1, ?2, unixepoch())
                 ON CONFLICT(state_key) DO UPDATE SET
                   state_json = excluded.state_json,
                   updated_at = excluded.updated_at",
                params![key, json],
            )?;
        }
        if let Some(json) = scenes_json {
            transaction.execute(
                "INSERT INTO app_state(state_key, state_json, updated_at)
                 VALUES (?1, ?2, unixepoch())
                 ON CONFLICT(state_key) DO UPDATE SET
                   state_json = excluded.state_json,
                   updated_at = excluded.updated_at",
                params![AUDIO_SCENES_STATE_KEY, json],
            )?;
        }
        transaction.commit()?;
        Ok(summary)
    }

    pub fn load_saved_queue(&self) -> Result<SavedQueueState, StorageError> {
        let raw: Option<String> = self
            .connection
            .query_row(
                "SELECT state_json FROM app_state WHERE state_key = ?1",
                params![SAVED_QUEUE_STATE_KEY],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = raw else {
            return Ok(SavedQueueState::default());
        };
        match serde_json::from_str::<SavedQueueState>(&json) {
            Ok(parsed) => Ok(normalize_saved_queue_state(&parsed)),
            Err(_) => Ok(SavedQueueState::default()),
        }
    }

    pub fn save_saved_queue(&self, state: &SavedQueueState) -> Result<usize, StorageError> {
        let normalized = normalize_saved_queue_state(state);
        let count = normalized.items.len();
        self.save_json(SAVED_QUEUE_STATE_KEY, &normalized)?;
        Ok(count)
    }

    pub fn clear_saved_queue(&self) -> Result<bool, StorageError> {
        let deleted = self.connection.execute(
            "DELETE FROM app_state WHERE state_key = ?1",
            params![SAVED_QUEUE_STATE_KEY],
        )?;
        Ok(deleted > 0)
    }

    pub fn load_audio_scenes(&self) -> Result<Vec<StoredAudioScene>, StorageError> {
        let raw: Option<String> = self
            .connection
            .query_row(
                "SELECT state_json FROM app_state WHERE state_key = ?1",
                params![AUDIO_SCENES_STATE_KEY],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = raw else {
            return Ok(Vec::new());
        };
        match serde_json::from_str::<Vec<StoredAudioScene>>(&json) {
            Ok(mut scenes) => {
                sort_audio_scenes(&mut scenes);
                Ok(scenes)
            }
            Err(_) => Ok(Vec::new()),
        }
    }

    pub fn save_audio_scene(
        &self,
        input: AudioSceneSaveInput,
    ) -> Result<(StoredAudioScene, Vec<StoredAudioScene>), StorageError> {
        let (name, nodes) = validate_audio_scene_fields(&input.name, &input.nodes)?;
        let requested_id = input
            .id
            .as_deref()
            .map(sanitize_plain_text)
            .filter(|id| !id.is_empty());
        let mut scenes = self.load_audio_scenes()?;
        let max_existing_ts = scenes.iter().map(|s| s.updated_at).max().unwrap_or(0);
        let now_ms = current_unix_millis().max(max_existing_ts.saturating_add(1));

        let lower_name = name.to_lowercase();
        let existing_idx = requested_id
            .as_deref()
            .and_then(|id| scenes.iter().position(|scene| scene.id == id))
            .or_else(|| {
                scenes
                    .iter()
                    .position(|scene| scene.name.trim().to_lowercase() == lower_name)
            });

        let saved_item = if let Some(idx) = existing_idx {
            let entry = &mut scenes[idx];
            entry.name = name;
            entry.nodes = nodes;
            entry.updated_at = now_ms;
            entry.clone()
        } else {
            if scenes.len() >= MAX_AUDIO_SCENES {
                return Err(StorageError::LimitExceeded(
                    "声效场景数量已达上限（20 个）".into(),
                ));
            }
            let item = StoredAudioScene {
                id: requested_id
                    .unwrap_or_else(|| format!("scene-{}", uuid::Uuid::new_v4().simple())),
                name,
                created_at: now_ms,
                updated_at: now_ms,
                nodes,
            };
            scenes.push(item.clone());
            item
        };

        sort_audio_scenes(&mut scenes);
        self.save_json(AUDIO_SCENES_STATE_KEY, &scenes)?;
        Ok((saved_item, scenes))
    }

    pub fn remove_audio_scene(
        &self,
        id: &str,
    ) -> Result<(bool, Vec<StoredAudioScene>), StorageError> {
        let target = id.trim();
        let mut scenes = self.load_audio_scenes()?;
        let before = scenes.len();
        scenes.retain(|scene| scene.id != target);
        let removed = scenes.len() != before;
        if removed {
            sort_audio_scenes(&mut scenes);
            self.save_json(AUDIO_SCENES_STATE_KEY, &scenes)?;
        }
        Ok((removed, scenes))
    }

    pub fn load_local_lyrics(
        &self,
        video_id: &str,
        part_id: Option<&str>,
    ) -> Result<Option<StoredLocalLyrics>, StorageError> {
        let scope_key = local_lyrics_scope_key(video_id, part_id);
        if scope_key.is_empty() {
            return Ok(None);
        }
        let map = self.load_local_lyrics_map()?;
        Ok(map.get(&scope_key).cloned())
    }

    pub fn save_local_lyrics(
        &self,
        input: LocalLyricsSaveInput,
    ) -> Result<StoredLocalLyrics, StorageError> {
        let video_id = sanitize_plain_text(&input.video_id);
        if video_id.is_empty() || video_id.chars().count() > 128 {
            return Err(StorageError::InvalidInput(
                "local lyrics videoId must be 1..=128 characters".into(),
            ));
        }
        let part_id = input
            .part_id
            .as_deref()
            .map(sanitize_plain_text)
            .filter(|s| !s.is_empty() && s.chars().count() <= 64);
        let format = match input.format.trim().to_ascii_lowercase().as_str() {
            "lrc" => "lrc".to_owned(),
            "srt" => "srt".to_owned(),
            _ => {
                return Err(StorageError::InvalidInput(
                    "local lyrics format must be 'lrc' or 'srt'".into(),
                ));
            }
        };
        let label_clean = sanitize_single_line_text(&input.label);
        let label: String = if label_clean.is_empty() {
            "本地歌词".into()
        } else {
            label_clean
                .chars()
                .take(MAX_LOCAL_LYRICS_LABEL_CHARS)
                .collect()
        };
        let cues = sanitize_local_lyrics_cues(input.cues)?;
        if cues.is_empty() {
            return Err(StorageError::InvalidInput(
                "local lyrics must contain at least one valid cue".into(),
            ));
        }
        let secondary_cues = sanitize_local_lyrics_cues(input.secondary_cues)?;

        let mut map = self.load_local_lyrics_map()?;
        let max_existing_ts = map.values().map(|item| item.updated_at).max().unwrap_or(0);
        let updated_at = current_unix_millis().max(max_existing_ts.saturating_add(1));
        let scope_key = local_lyrics_scope_key(&video_id, part_id.as_deref());

        let entry = StoredLocalLyrics {
            scope_key: scope_key.clone(),
            video_id,
            part_id,
            label,
            format,
            cues,
            secondary_cues,
            updated_at,
        };
        let serialized_len = serde_json::to_vec(&entry)?.len();
        if serialized_len > MAX_LOCAL_LYRICS_PAYLOAD_BYTES {
            return Err(StorageError::InvalidInput(
                "local lyrics payload exceeds 1 MB limit".into(),
            ));
        }

        map.insert(scope_key, entry.clone());
        while map.len() > MAX_LOCAL_LYRICS_SCOPES {
            let oldest_key = map
                .iter()
                .min_by_key(|(key, item)| (item.updated_at, key.as_str()))
                .map(|(key, _)| key.clone());
            let Some(evict) = oldest_key else {
                break;
            };
            map.remove(&evict);
        }
        self.save_json(LOCAL_LYRICS_STATE_KEY, &map)?;
        Ok(entry)
    }

    pub fn remove_local_lyrics(
        &self,
        video_id: &str,
        part_id: Option<&str>,
    ) -> Result<bool, StorageError> {
        let scope_key = local_lyrics_scope_key(video_id, part_id);
        if scope_key.is_empty() {
            return Ok(false);
        }
        let mut map = self.load_local_lyrics_map()?;
        let removed = map.remove(&scope_key).is_some();
        if removed {
            self.save_json(LOCAL_LYRICS_STATE_KEY, &map)?;
        }
        Ok(removed)
    }

    fn load_local_lyrics_map(&self) -> Result<BTreeMap<String, StoredLocalLyrics>, StorageError> {
        let raw: Option<String> = self
            .connection
            .query_row(
                "SELECT state_json FROM app_state WHERE state_key = ?1",
                params![LOCAL_LYRICS_STATE_KEY],
                |row| row.get(0),
            )
            .optional()?;
        let Some(json) = raw else {
            return Ok(BTreeMap::new());
        };
        match serde_json::from_str::<BTreeMap<String, StoredLocalLyrics>>(&json) {
            Ok(parsed) => Ok(parsed),
            Err(_) => Ok(BTreeMap::new()),
        }
    }

    pub fn load_diagnostics_counts(&self) -> Result<DiagnosticsCounts, StorageError> {
        let tree = self.load_favorites()?;
        let folders = count_favorite_child_folders(&tree.root().children);
        let favorite_videos = self.load_favorite_videos()?.len();
        let watch_history = self.load_watch_history()?.len();
        let bookmarks = self
            .load_all_loop_bookmarks()?
            .values()
            .map(Vec::len)
            .sum();
        let audio_scenes = self.load_audio_scenes()?.len();
        let local_lyrics = self.load_local_lyrics_map()?.len();
        Ok(DiagnosticsCounts {
            folders,
            favorite_videos,
            watch_history,
            bookmarks,
            audio_scenes,
            local_lyrics,
        })
    }

    pub fn load_thumbhash(&self, url_hash: &str) -> Result<Option<Vec<u8>>, StorageError> {
        let value: Option<Vec<u8>> = self
            .connection
            .query_row(
                "SELECT thumbhash FROM image_thumbhashes WHERE url_hash = ?1",
                params![url_hash],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value)
    }

    pub fn load_recent_thumbhashes(
        &self,
        limit: usize,
    ) -> Result<HashMap<String, Vec<u8>>, StorageError> {
        let capped = limit.min(MAX_THUMBHASH_ENTRIES) as i64;
        let mut statement = self.connection.prepare(
            "SELECT url_hash, thumbhash
             FROM image_thumbhashes
             ORDER BY updated_at DESC
             LIMIT ?1",
        )?;
        let rows = statement.query_map(params![capped], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (hash, bytes) = row?;
            if (5..=64).contains(&bytes.len()) {
                out.insert(hash, bytes);
            }
        }
        Ok(out)
    }

    pub fn save_thumbhash(&self, url_hash: &str, thumbhash: &[u8]) -> Result<(), StorageError> {
        if url_hash.len() != 64 || !(5..=64).contains(&thumbhash.len()) {
            return Err(StorageError::InvalidInput("invalid thumbhash entry".into()));
        }
        self.connection.execute(
            "INSERT INTO image_thumbhashes(url_hash, thumbhash, updated_at)
             VALUES (?1, ?2, unixepoch())
             ON CONFLICT(url_hash) DO UPDATE SET
               thumbhash = excluded.thumbhash,
               updated_at = excluded.updated_at",
            params![url_hash, thumbhash],
        )?;
        let count: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM image_thumbhashes",
            [],
            |row| row.get(0),
        )?;
        if count > MAX_THUMBHASH_ENTRIES as i64 {
            let excess = count - MAX_THUMBHASH_ENTRIES as i64;
            self.connection.execute(
                "DELETE FROM image_thumbhashes
                 WHERE url_hash IN (
                   SELECT url_hash FROM image_thumbhashes
                   ORDER BY updated_at ASC
                   LIMIT ?1
                 )",
                params![excess],
            )?;
        }
        Ok(())
    }

    pub fn clear_thumbhashes(&self) -> Result<(), StorageError> {
        self.connection.execute("DELETE FROM image_thumbhashes", [])?;
        Ok(())
    }

    fn load_json<T: for<'de> Deserialize<'de>>(
        &self,
        key: &str,
    ) -> Result<Option<T>, StorageError> {
        let json: Option<String> = self
            .connection
            .query_row(
                "SELECT state_json FROM app_state WHERE state_key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        json.map(|value| serde_json::from_str(&value))
            .transpose()
            .map_err(StorageError::from)
    }

    fn save_json<T: Serialize>(&self, key: &str, value: &T) -> Result<(), StorageError> {
        let json = serde_json::to_string(value)?;
        self.connection.execute(
            "INSERT INTO app_state(state_key, state_json, updated_at)
             VALUES (?1, ?2, unixepoch())
             ON CONFLICT(state_key) DO UPDATE SET
               state_json = excluded.state_json,
               updated_at = excluded.updated_at",
            params![key, json],
        )?;
        Ok(())
    }
}

fn sort_loop_bookmarks(items: &mut [StoredLoopBookmark]) {
    items.sort_by_key(|item| (item.start_ms, item.end_ms, item.created_at));
}

fn normalize_saved_queue_play_mode(raw: &str) -> String {
    match raw.trim() {
        "order" => "order".into(),
        "single" => "single".into(),
        "loop" => "loop".into(),
        "shuffle" => "shuffle".into(),
        _ => "order".into(),
    }
}

fn normalize_saved_queue_state(state: &SavedQueueState) -> SavedQueueState {
    let mut items = Vec::with_capacity(state.items.len().min(MAX_SAVED_QUEUE_ITEMS));
    for item in &state.items {
        let video_id = sanitize_plain_text(&item.video_id);
        if video_id.is_empty() {
            continue;
        }
        items.push(SavedQueueItem {
            video_id,
            part_id: sanitize_plain_text(&item.part_id),
            title: sanitize_plain_text(&item.title),
            author_name: sanitize_plain_text(&item.author_name),
            author_id: item
                .author_id
                .as_deref()
                .map(sanitize_plain_text)
                .filter(|s| !s.is_empty()),
            cover_id: item
                .cover_id
                .as_deref()
                .map(sanitize_plain_text)
                .filter(|s| !s.is_empty()),
            duration_ms: item.duration_ms,
        });
        if items.len() >= MAX_SAVED_QUEUE_ITEMS {
            break;
        }
    }
    let current_index = if items.is_empty() {
        -1
    } else {
        state.current_index.clamp(-1, items.len() as i32 - 1)
    };
    SavedQueueState {
        items,
        current_index,
        play_mode: normalize_saved_queue_play_mode(&state.play_mode),
    }
}

fn node_to_backup(node: &FavoriteNode) -> MiaoBackupFolderNode {
    MiaoBackupFolderNode {
        name: node.name.clone(),
        video_ids: node.video_ids.clone(),
        children: node.children.iter().map(node_to_backup).collect(),
    }
}

fn count_backup_folders(nodes: &[MiaoBackupFolderNode]) -> usize {
    nodes
        .iter()
        .map(|node| 1 + count_backup_folders(&node.children))
        .sum()
}

pub fn validate_backup_json(content: &str) -> Result<MiaoBackupV1, StorageError> {
    if content.len() > MAX_BACKUP_BYTES {
        return Err(StorageError::InvalidBackupFormat(format!(
            "backup exceeds maximum allowed size of {} bytes",
            MAX_BACKUP_BYTES
        )));
    }
    let backup: MiaoBackupV1 = serde_json::from_str(content)
        .map_err(|err| StorageError::InvalidBackupFormat(format!("malformed JSON: {err}")))?;
    if backup.schema_version != 1 {
        return Err(StorageError::InvalidBackupFormat(format!(
            "unsupported schemaVersion: {}",
            backup.schema_version
        )));
    }
    if backup.app.trim() != "MiaoMusic" {
        return Err(StorageError::InvalidBackupFormat(
            "missing or invalid backup app identifier".into(),
        ));
    }
    if backup.videos.len() > MAX_BACKUP_VIDEOS {
        return Err(StorageError::InvalidBackupFormat(format!(
            "backup exceeds maximum video count of {MAX_BACKUP_VIDEOS}"
        )));
    }
    if backup.bookmarks.len() > MAX_BACKUP_BOOKMARKS {
        return Err(StorageError::InvalidBackupFormat(format!(
            "backup exceeds maximum bookmark count of {MAX_BACKUP_BOOKMARKS}"
        )));
    }
    let mut total_folders = 0usize;
    let mut total_refs = backup.favorites.video_ids.len();
    if total_refs > MAX_BACKUP_FOLDER_VIDEO_REFS {
        return Err(StorageError::InvalidBackupFormat(
            "backup exceeds maximum video reference count".into(),
        ));
    }
    validate_backup_children(
        &backup.favorites.children,
        1,
        &mut total_folders,
        &mut total_refs,
    )?;
    for video in &backup.videos {
        if video.video_id.trim().is_empty() && video.bvid.trim().is_empty() {
            return Err(StorageError::InvalidBackupFormat(
                "backup contains a video entry without videoId or bvid".into(),
            ));
        }
    }
    if backup.audio_scenes.len() > MAX_BACKUP_AUDIO_SCENES {
        return Err(StorageError::InvalidBackupFormat(format!(
            "backup exceeds maximum audio scene count of {MAX_BACKUP_AUDIO_SCENES}"
        )));
    }
    for scene in &backup.audio_scenes {
        validate_audio_scene_fields(&scene.name, &scene.nodes)
            .map_err(|err| StorageError::InvalidBackupFormat(err.to_string()))?;
    }
    Ok(backup)
}

pub fn local_lyrics_scope_key(video_id: &str, part_id: Option<&str>) -> String {
    let vid = video_id.trim();
    if vid.is_empty() {
        return String::new();
    }
    match part_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(pid) => format!("{vid}::{pid}"),
        None => vid.to_owned(),
    }
}

fn sort_audio_scenes(scenes: &mut [StoredAudioScene]) {
    scenes.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn sanitize_single_line_text(input: &str) -> String {
    input
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn validate_audio_scene_fields(
    raw_name: &str,
    raw_nodes: &[StoredAudioSceneNode],
) -> Result<(String, Vec<StoredAudioSceneNode>), StorageError> {
    let name = sanitize_single_line_text(raw_name);
    let name_len = name.chars().count();
    if name_len == 0 || name_len > MAX_AUDIO_SCENE_NAME_CHARS {
        return Err(StorageError::InvalidInput(format!(
            "audio scene name must be 1..={MAX_AUDIO_SCENE_NAME_CHARS} characters"
        )));
    }
    if raw_nodes.is_empty() || raw_nodes.len() > MAX_AUDIO_SCENE_NODES {
        return Err(StorageError::InvalidInput(format!(
            "audio scene must contain 1..={MAX_AUDIO_SCENE_NODES} nodes"
        )));
    }
    let mut normalized_nodes = Vec::with_capacity(raw_nodes.len());
    for node in raw_nodes {
        let plugin_id = sanitize_single_line_text(&node.plugin_id);
        let node_id = sanitize_single_line_text(&node.node_id);
        if plugin_id.is_empty()
            || plugin_id.chars().count() > 128
            || plugin_id.eq_ignore_ascii_case("$host")
        {
            return Err(StorageError::InvalidInput(
                "audio scene node pluginId is invalid".into(),
            ));
        }
        if node_id.is_empty() || node_id.chars().count() > 128 {
            return Err(StorageError::InvalidInput(
                "audio scene node nodeId is invalid".into(),
            ));
        }
        let parameters = match &node.parameters {
            Some(map) => {
                if map.len() > MAX_AUDIO_SCENE_PARAMS_PER_NODE {
                    return Err(StorageError::InvalidInput(format!(
                        "audio scene node exceeds {MAX_AUDIO_SCENE_PARAMS_PER_NODE} parameters"
                    )));
                }
                let mut clean = BTreeMap::new();
                for (key, &value) in map {
                    let clean_key = sanitize_single_line_text(key);
                    if clean_key.is_empty() || clean_key.chars().count() > 64 {
                        return Err(StorageError::InvalidInput(
                            "audio scene parameter key is invalid".into(),
                        ));
                    }
                    if !value.is_finite() {
                        return Err(StorageError::InvalidInput(
                            "audio scene parameter value must be finite".into(),
                        ));
                    }
                    clean.insert(clean_key, value);
                }
                (!clean.is_empty()).then_some(clean)
            }
            None => None,
        };
        let configuration = match &node.configuration {
            Some(obj) => {
                let bytes = serde_json::to_vec(obj)?;
                if bytes.len() > MAX_AUDIO_SCENE_CONFIG_BYTES {
                    return Err(StorageError::InvalidInput(format!(
                        "audio scene node configuration exceeds {MAX_AUDIO_SCENE_CONFIG_BYTES} bytes"
                    )));
                }
                (!obj.is_empty()).then(|| obj.clone())
            }
            None => None,
        };
        normalized_nodes.push(StoredAudioSceneNode {
            plugin_id,
            node_id,
            parameters,
            configuration,
        });
    }
    Ok((name, normalized_nodes))
}

fn sanitize_local_lyrics_cues(raw: Vec<SubtitleCue>) -> Result<Vec<SubtitleCue>, StorageError> {
    if raw.len() > MAX_LOCAL_LYRICS_CUES {
        return Err(StorageError::InvalidInput(format!(
            "local lyrics exceeds maximum of {MAX_LOCAL_LYRICS_CUES} cues"
        )));
    }
    let mut cleaned: Vec<(u64, u64, String)> = Vec::with_capacity(raw.len());
    for cue in raw {
        let text: String = cue
            .text
            .chars()
            .filter(|&ch| ch != '\0' && (ch == '\n' || !ch.is_control()))
            .collect::<String>()
            .trim()
            .chars()
            .take(MAX_LOCAL_LYRICS_CUE_CHARS)
            .collect();
        if text.is_empty() {
            continue;
        }
        let to_ms = cue.to_ms.max(cue.from_ms.saturating_add(1));
        cleaned.push((cue.from_ms, to_ms, text));
    }
    cleaned.sort_by_key(|(from_ms, to_ms, _)| (*from_ms, *to_ms));
    Ok(cleaned
        .into_iter()
        .enumerate()
        .map(|(index, (from_ms, to_ms, text))| SubtitleCue {
            index,
            from_ms,
            to_ms,
            text,
        })
        .collect())
}

fn validate_backup_children(
    children: &[MiaoBackupFolderNode],
    depth: usize,
    total_folders: &mut usize,
    total_refs: &mut usize,
) -> Result<(), StorageError> {
    if depth > MAX_BACKUP_TREE_DEPTH && !children.is_empty() {
        return Err(StorageError::InvalidBackupFormat(format!(
            "folder nesting exceeds maximum depth of {MAX_BACKUP_TREE_DEPTH}"
        )));
    }
    for child in children {
        if child.name.trim().is_empty() {
            return Err(StorageError::InvalidBackupFormat(
                "folder name cannot be empty".into(),
            ));
        }
        *total_folders += 1;
        if *total_folders > MAX_BACKUP_FOLDERS {
            return Err(StorageError::InvalidBackupFormat(format!(
                "backup exceeds maximum folder count of {MAX_BACKUP_FOLDERS}"
            )));
        }
        *total_refs = total_refs.saturating_add(child.video_ids.len());
        if *total_refs > MAX_BACKUP_FOLDER_VIDEO_REFS {
            return Err(StorageError::InvalidBackupFormat(
                "backup exceeds maximum video reference count".into(),
            ));
        }
        validate_backup_children(&child.children, depth + 1, total_folders, total_refs)?;
    }
    Ok(())
}

fn merge_folder_contents(
    target: &mut FavoriteNode,
    incoming_video_ids: &[String],
    incoming_children: &[MiaoBackupFolderNode],
    summary: &mut LibraryImportSummary,
    folder_dup_video_ids: &mut HashSet<String>,
) {
    for raw_vid in incoming_video_ids {
        let vid = sanitize_plain_text(raw_vid);
        if vid.is_empty() {
            continue;
        }
        if target.video_ids.iter().any(|existing| existing == &vid) {
            folder_dup_video_ids.insert(vid);
        } else {
            target.video_ids.push(vid);
        }
    }
    for child_in in incoming_children {
        let child_name = sanitize_plain_text(&child_in.name);
        if child_name.is_empty() {
            continue;
        }
        if let Some(existing_idx) = target
            .children
            .iter()
            .position(|existing| existing.name.trim() == child_name)
        {
            let existing_child = &mut target.children[existing_idx];
            merge_folder_contents(
                existing_child,
                &child_in.video_ids,
                &child_in.children,
                summary,
                folder_dup_video_ids,
            );
        } else {
            let mut new_child = FavoriteNode {
                id: format!("folder-{}", uuid::Uuid::new_v4()),
                name: child_name,
                children: Vec::new(),
                video_ids: Vec::new(),
            };
            summary.imported_folders += 1;
            merge_folder_contents(
                &mut new_child,
                &child_in.video_ids,
                &child_in.children,
                summary,
                folder_dup_video_ids,
            );
            target.children.push(new_child);
        }
    }
}

fn sanitize_plain_text(input: &str) -> String {
    input
        .chars()
        .filter(|&ch| ch != '\0')
        .collect::<String>()
        .trim()
        .to_owned()
}

fn sanitize_m3u8_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;
    for ch in input.chars() {
        let mapped = if ch == '\r' || ch == '\n' || ch.is_control() {
            ' '
        } else {
            ch
        };
        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

fn sanitize_m3u8_identifier(input: &str) -> String {
    input
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
        .collect()
}

fn sanitize_filename_stem(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "playlist".to_owned()
    } else {
        trimmed.chars().take(64).collect()
    }
}

fn current_unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn current_utc_iso_and_date() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    let date_str = format!("{year:04}-{month:02}-{day:02}");
    let iso = format!("{date_str}T{hour:02}:{minute:02}:{second:02}Z");
    (iso, date_str)
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    if m <= 2 {
        y += 1;
    }
    (y, m, d)
}

fn count_favorite_child_folders(nodes: &[FavoriteNode]) -> usize {
    nodes
        .iter()
        .map(|node| 1 + count_favorite_child_folders(&node.children))
        .sum()
}
