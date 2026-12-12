use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::application::ports::{ApplicationError, FavoriteRepository};
use crate::domain::favorites::FavoriteTree;

const MAX_WATCH_HISTORY_ITEMS: usize = 200;
const MAX_SEARCH_HISTORY_ITEMS: usize = 30;
const MAX_BOOKMARKS_PER_SCOPE: usize = 50;
const MAX_BOOKMARK_LABEL_CHARS: usize = 40;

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
             );",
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
