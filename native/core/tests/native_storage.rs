use miaobb_native_core::domain::favorites::FavoriteTree;
use miaobb_native_core::infrastructure::storage::sqlite::{
    AppSettings, SqliteUserDataStore, StoredFavoriteVideo,
};

#[test]
fn persists_user_favorites_and_settings_in_native_sqlite() {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("user-data.sqlite3");
    let mut store = SqliteUserDataStore::open(&database).unwrap();
    let mut tree = FavoriteTree::new("本地收藏");
    let root_id = tree.root_id().to_owned();
    let folder_id = tree.create_folder(&root_id, "KTV").unwrap();
    tree.add_video(&folder_id, "BV1TEST").unwrap();
    let settings = AppSettings {
        resume_playback: true,
        follow_system: true,
        ..AppSettings::default()
    };

    store.save_settings(&settings).unwrap();
    let videos = vec![StoredFavoriteVideo {
        id: "BV1TEST".into(),
        bvid: "BV1TEST".into(),
        title: "真实标题".into(),
        creator: "真实作者".into(),
        duration_ms: 42_000,
        cover_url: "https://i0.hdslb.com/cover.jpg".into(),
    }];
    store.save_favorite_state(&tree, &videos).unwrap();
    drop(store);

    let reopened = SqliteUserDataStore::open(&database).unwrap();
    assert_eq!(reopened.load_favorites().unwrap(), tree);
    assert_eq!(reopened.load_settings().unwrap(), settings);
    assert_eq!(reopened.load_favorite_videos().unwrap(), videos);
}

#[test]
fn creates_defaults_for_a_first_launch() {
    let store = SqliteUserDataStore::open_in_memory().unwrap();

    assert_eq!(store.load_favorites().unwrap().root().name, "本地收藏");
    assert_eq!(store.load_settings().unwrap(), AppSettings::default());
    assert!(store.load_favorite_videos().unwrap().is_empty());
}

#[test]
fn persists_deduplicates_and_caps_watch_history() {
    use miaobb_native_core::infrastructure::storage::sqlite::StoredWatchHistoryItem;

    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("user-data.sqlite3");
    let store = SqliteUserDataStore::open(&database).unwrap();

    for index in 0..205_u64 {
        store
            .upsert_watch_history(StoredWatchHistoryItem {
                video_id: format!("BV1HIST{index:03}"),
                part_id: Some("1001".into()),
                title: format!("Video {index}"),
                author_name: "Author".into(),
                author_id: Some("42".into()),
                cover_url: format!("https://i0.hdslb.com/{index}.jpg"),
                duration_ms: 180_000,
                position_ms: index * 1000,
                watched_at: 1_700_000_000 + index,
            })
            .unwrap();
    }
    let loaded = store.load_watch_history().unwrap();
    assert_eq!(loaded.len(), 200);
    assert_eq!(loaded[0].video_id, "BV1HIST204");
    assert_eq!(loaded[199].video_id, "BV1HIST005");

    // Re-upserting an existing video deduplicates and moves it to index 0.
    let updated = store
        .upsert_watch_history(StoredWatchHistoryItem {
            video_id: "BV1HIST010".into(),
            part_id: Some("1002".into()),
            title: "Video 10 Updated".into(),
            author_name: "Author".into(),
            author_id: Some("42".into()),
            cover_url: "https://i0.hdslb.com/10.jpg".into(),
            duration_ms: 180_000,
            position_ms: 99_000,
            watched_at: 1_800_000_000,
        })
        .unwrap();
    assert_eq!(updated.len(), 200);
    assert_eq!(updated[0].video_id, "BV1HIST010");
    assert_eq!(updated[0].position_ms, 99_000);
    assert_eq!(
        updated.iter().filter(|item| item.video_id == "BV1HIST010").count(),
        1
    );

    store.remove_watch_history("BV1HIST010").unwrap();
    drop(store);

    let reopened = SqliteUserDataStore::open(&database).unwrap();
    let persisted = reopened.load_watch_history().unwrap();
    assert_eq!(persisted.len(), 199);
    assert_eq!(persisted[0].video_id, "BV1HIST204");

    reopened.clear_watch_history().unwrap();
    assert!(reopened.load_watch_history().unwrap().is_empty());
}

#[test]
fn persists_deduplicates_and_caps_search_history() {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("user-data.sqlite3");
    let store = SqliteUserDataStore::open(&database).unwrap();

    for index in 0..35_u32 {
        store.add_search_history(&format!("  keyword-{index}  ")).unwrap();
    }
    let loaded = store.load_search_history().unwrap();
    assert_eq!(loaded.len(), 30);
    assert_eq!(loaded[0], "keyword-34");
    assert_eq!(loaded[29], "keyword-5");

    let deduped = store.add_search_history("keyword-10").unwrap();
    assert_eq!(deduped.len(), 30);
    assert_eq!(deduped[0], "keyword-10");
    assert_eq!(deduped.iter().filter(|k| k.as_str() == "keyword-10").count(), 1);

    store.remove_search_history("keyword-10").unwrap();
    drop(store);

    let reopened = SqliteUserDataStore::open(&database).unwrap();
    let persisted = reopened.load_search_history().unwrap();
    assert_eq!(persisted.len(), 29);
    assert_eq!(persisted[0], "keyword-34");

    reopened.clear_search_history().unwrap();
    assert!(reopened.load_search_history().unwrap().is_empty());
}
