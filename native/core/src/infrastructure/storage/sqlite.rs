use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::application::ports::{ApplicationError, FavoriteRepository};
use crate::domain::favorites::FavoriteTree;

const MAX_WATCH_HISTORY_ITEMS: usize = 200;
const MAX_SEARCH_HISTORY_ITEMS: usize = 30;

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
