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

#[test]
fn persists_sorts_truncates_and_caps_loop_bookmarks() {
    use miaobb_native_core::infrastructure::storage::sqlite::StoredLoopBookmark;

    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("user-data.sqlite3");
    let store = SqliteUserDataStore::open(&database).unwrap();

    // Auto-generated default label when blank
    let (auto_item, _) = store
        .save_loop_bookmark(StoredLoopBookmark {
            id: "b-auto".into(),
            video_id: "BV1LOOP".into(),
            part_id: Some("1001".into()),
            label: "   ".into(),
            start_ms: 65_000,
            end_ms: 85_000,
            created_at: 100,
        })
        .unwrap();
    assert_eq!(auto_item.label, "片段 01:05–01:25");

    // Truncates CJK label cleanly to 40 Unicode chars
    let long_label = "副歌高音练习".repeat(10); // 60 chars
    let (trunc_item, scoped) = store
        .save_loop_bookmark(StoredLoopBookmark {
            id: "b-early".into(),
            video_id: "BV1LOOP".into(),
            part_id: Some("1001".into()),
            label: long_label,
            start_ms: 12_000,
            end_ms: 25_000,
            created_at: 200,
        })
        .unwrap();
    assert_eq!(trunc_item.label.chars().count(), 40);
    // Sorted ascending by start_ms
    assert_eq!(scoped.len(), 2);
    assert_eq!(scoped[0].id, "b-early");
    assert_eq!(scoped[1].id, "b-auto");

    // Different partId is isolated from the 50-bookmark cap
    store
        .save_loop_bookmark(StoredLoopBookmark {
            id: "b-p2".into(),
            video_id: "BV1LOOP".into(),
            part_id: Some("1002".into()),
            label: "P2 副歌".into(),
            start_ms: 10_000,
            end_ms: 20_000,
            created_at: 50,
        })
        .unwrap();

    // Insert 55 bookmarks into part 1001 -> capped at 50 (oldest created_at evicted)
    for i in 0..55_u64 {
        store
            .save_loop_bookmark(StoredLoopBookmark {
                id: format!("b-cap-{i:02}"),
                video_id: "BV1LOOP".into(),
                part_id: Some("1001".into()),
                label: format!("段 {i}"),
                start_ms: 100_000 + i * 1_000,
                end_ms: 100_500 + i * 1_000,
                created_at: 1_000 + i,
            })
            .unwrap();
    }
    let part1 = store.load_loop_bookmarks("BV1LOOP", Some("1001")).unwrap();
    assert_eq!(part1.len(), 50);
    assert!(!part1.iter().any(|b| b.id == "b-auto"));
    assert_eq!(
        store.load_loop_bookmarks("BV1LOOP", Some("1002")).unwrap().len(),
        1
    );

    // Remove by id without video_id and reopen database to verify SQLite durability
    store.remove_loop_bookmark(None, None, "b-p2").unwrap();
    drop(store);

    let reopened = SqliteUserDataStore::open(&database).unwrap();
    assert!(reopened.load_loop_bookmarks("BV1LOOP", Some("1002")).unwrap().is_empty());
    assert_eq!(
        reopened.load_loop_bookmarks("BV1LOOP", Some("1001")).unwrap().len(),
        50
    );
}

#[test]
fn exports_and_imports_library_backup_atomically_with_hard_bounds_and_m3u8_sanitization() {
    use miaobb_native_core::infrastructure::storage::sqlite::{
        LibraryImportMode, MAX_BACKUP_BOOKMARKS, MAX_BACKUP_BYTES, MAX_BACKUP_FOLDERS,
        MAX_BACKUP_VIDEOS, StorageError, StoredLoopBookmark,
    };

    let temp = tempfile::tempdir().unwrap();
    let src_db = temp.path().join("source.sqlite3");
    let mut source = SqliteUserDataStore::open(&src_db).unwrap();

    let mut tree = FavoriteTree::new("本地收藏");
    let root_id = tree.root_id().to_owned();
    let f_sing = tree.create_folder(&root_id, "练唱\r\n#EXT-X-INJECT").unwrap();
    let f_sub = tree.create_folder(&f_sing, "高音段落").unwrap();
    tree.add_video(&root_id, "BV1ROOT").unwrap();
    tree.add_video(&f_sing, "BV1SONG1").unwrap();
    tree.add_video(&f_sub, "BV1SONG2").unwrap();

    source
        .save_favorite_state(
            &tree,
            &[
                StoredFavoriteVideo {
                    id: "BV1ROOT".into(),
                    bvid: "BV1ROOT".into(),
                    title: "根收藏曲".into(),
                    creator: "UP0".into(),
                    duration_ms: 120_000,
                    cover_url: "https://i0.hdslb.com/r.jpg".into(),
                },
                StoredFavoriteVideo {
                    id: "BV1SONG1".into(),
                    bvid: "BV1SONG1".into(),
                    title: "晴天 Live\r\n#EXTINF:999,evil".into(),
                    creator: "音乐现场\n#EXTM3U".into(),
                    duration_ms: 245_000,
                    cover_url: "https://i0.hdslb.com/1.jpg".into(),
                },
                StoredFavoriteVideo {
                    id: "BV1SONG2".into(),
                    bvid: "BV1SONG2".into(),
                    title: "副歌练习".into(),
                    creator: "歌手B".into(),
                    duration_ms: 190_000,
                    cover_url: "https://i0.hdslb.com/2.jpg".into(),
                },
            ],
        )
        .unwrap();

    source
        .save_loop_bookmark(StoredLoopBookmark {
            id: "bm-1".into(),
            video_id: "BV1SONG1".into(),
            part_id: Some("1001".into()),
            label: "副歌高音".into(),
            start_ms: 42_000,
            end_ms: 68_000,
            created_at: 1000,
        })
        .unwrap();

    // 1. M3U8 export sanitizes \r\n injection across playlist name, creator, and title
    let m3u8 = source.export_folder_m3u8(&f_sing).unwrap();
    assert_eq!(m3u8.count, 1);
    assert_eq!(m3u8.mime_type, "audio/x-mpegurl");
    let lines: Vec<&str> = m3u8.content.lines().collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], "#EXTM3U");
    assert!(lines[1].starts_with("#PLAYLIST:"));
    assert!(!lines[1].contains('\r'));
    assert_eq!(
        lines[2],
        "#EXTINF:245,音乐现场 #EXTM3U - 晴天 Live #EXTINF:999,evil"
    );
    assert_eq!(lines[3], "https://www.bilibili.com/video/BV1SONG1");

    // 2. JSON export
    let exported = source.export_library_json().unwrap();
    assert_eq!(exported.stats.folders, 2);
    assert_eq!(exported.stats.videos, 3);
    assert_eq!(exported.stats.bookmarks, 1);
    assert!(exported.filename.ends_with(".miaomusic.json"));

    // 3. Import into target DB that already has existing data (non-destructive merge)
    let dst_db = temp.path().join("target.sqlite3");
    let mut target = SqliteUserDataStore::open(&dst_db).unwrap();
    let mut dst_tree = FavoriteTree::new("本地收藏");
    let dst_root = dst_tree.root_id().to_owned();
    let existing_folder = dst_tree.create_folder(&dst_root, "已有歌单").unwrap();
    dst_tree.add_video(&existing_folder, "BV1EXISTING").unwrap();
    target
        .save_favorite_state(
            &dst_tree,
            &[StoredFavoriteVideo {
                id: "BV1EXISTING".into(),
                bvid: "BV1EXISTING".into(),
                title: "保留曲目".into(),
                creator: "原UP".into(),
                duration_ms: 100_000,
                cover_url: "https://i0.hdslb.com/e.jpg".into(),
            }],
        )
        .unwrap();

    let first_merge = target
        .import_library_json(&exported.content, LibraryImportMode::Merge)
        .unwrap();
    assert_eq!(first_merge.imported_folders, 2);
    assert_eq!(first_merge.imported_videos, 3);
    assert_eq!(first_merge.imported_bookmarks, 1);
    assert_eq!(first_merge.skipped_duplicates, 0);

    // Existing folder & video must remain intact
    let merged_tree = target.load_favorites().unwrap();
    assert!(merged_tree
        .root()
        .children
        .iter()
        .any(|c| c.name == "已有歌单"));
    assert_eq!(target.load_favorite_videos().unwrap().len(), 4);
    assert_eq!(
        target
            .load_loop_bookmarks("BV1SONG1", Some("1001"))
            .unwrap()
            .len(),
        1
    );

    // Re-importing identical backup in Merge mode deduplicates everything cleanly
    let second_merge = target
        .import_library_json(&exported.content, LibraryImportMode::Merge)
        .unwrap();
    assert_eq!(second_merge.imported_folders, 0);
    assert_eq!(second_merge.imported_videos, 0);
    assert_eq!(second_merge.imported_bookmarks, 0);
    assert_eq!(second_merge.skipped_duplicates, 4);

    // Subfolder mode mounts imported tree under "导入的收藏 · YYYY-MM-DD"
    let sub_import = target
        .import_library_json(&exported.content, LibraryImportMode::Subfolder)
        .unwrap();
    assert_eq!(sub_import.imported_folders, 3); // container + 2 imported folders
    let sub_tree = target.load_favorites().unwrap();
    assert!(sub_tree
        .root()
        .children
        .iter()
        .any(|c| c.name.starts_with("导入的收藏 · ")));

    // 4. Hard validation bounds reject with InvalidBackupFormat and perform ZERO partial writes
    let before_state = target.read_all_state().unwrap();

    // Malformed JSON
    assert!(matches!(
        target.import_library_json("{bad json", LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));
    // Oversized > 5MB
    let oversized = " ".repeat(MAX_BACKUP_BYTES + 1);
    assert!(matches!(
        target.import_library_json(&oversized, LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));
    // Unsupported schemaVersion
    let bad_ver = serde_json::json!({
        "schemaVersion": 2,
        "app": "MiaoMusic",
        "favorites": { "rootName": "本地收藏", "videoIds": [], "children": [] },
        "videos": [],
        "bookmarks": []
    })
    .to_string();
    assert!(matches!(
        target.import_library_json(&bad_ver, LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));
    // Depth > 10
    let mut deep = serde_json::json!({ "name": "L11", "videoIds": [], "children": [] });
    for lvl in (1..=10).rev() {
        deep = serde_json::json!({ "name": format!("L{lvl}"), "videoIds": [], "children": [deep] });
    }
    let too_deep = serde_json::json!({
        "schemaVersion": 1,
        "app": "MiaoMusic",
        "favorites": { "rootName": "本地收藏", "videoIds": [], "children": [deep] },
        "videos": [],
        "bookmarks": []
    })
    .to_string();
    assert!(matches!(
        target.import_library_json(&too_deep, LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));
    // Folders > 200
    let many_folders: Vec<_> = (0..=MAX_BACKUP_FOLDERS)
        .map(|i| serde_json::json!({ "name": format!("F{i}"), "videoIds": [], "children": [] }))
        .collect();
    let too_many_folders = serde_json::json!({
        "schemaVersion": 1,
        "app": "MiaoMusic",
        "favorites": { "rootName": "本地收藏", "videoIds": [], "children": many_folders },
        "videos": [],
        "bookmarks": []
    })
    .to_string();
    assert!(matches!(
        target.import_library_json(&too_many_folders, LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));
    // Videos > 5000
    let many_videos: Vec<_> = (0..=MAX_BACKUP_VIDEOS)
        .map(|i| serde_json::json!({ "videoId": format!("BV{i}"), "bvid": format!("BV{i}") }))
        .collect();
    let too_many_videos = serde_json::json!({
        "schemaVersion": 1,
        "app": "MiaoMusic",
        "favorites": { "rootName": "本地收藏", "videoIds": [], "children": [] },
        "videos": many_videos,
        "bookmarks": []
    })
    .to_string();
    assert!(matches!(
        target.import_library_json(&too_many_videos, LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));
    // Bookmarks > 2000
    let many_bms: Vec<_> = (0..=MAX_BACKUP_BOOKMARKS)
        .map(|i| serde_json::json!({ "videoId": "BV1", "startMs": i * 1000, "endMs": i * 1000 + 500 }))
        .collect();
    let too_many_bms = serde_json::json!({
        "schemaVersion": 1,
        "app": "MiaoMusic",
        "favorites": { "rootName": "本地收藏", "videoIds": [], "children": [] },
        "videos": [],
        "bookmarks": many_bms
    })
    .to_string();
    assert!(matches!(
        target.import_library_json(&too_many_bms, LibraryImportMode::Merge),
        Err(StorageError::InvalidBackupFormat(_))
    ));

    // Confirm ZERO partial writes occurred!
    let after_state = target.read_all_state().unwrap();
    assert_eq!(before_state, after_state);
}

#[test]
fn persists_caps_sanitizes_recovers_and_clears_saved_queue_in_sqlite() {
    use miaobb_native_core::infrastructure::storage::sqlite::{
        MAX_SAVED_QUEUE_ITEMS, SavedQueueItem, SavedQueueState,
    };

    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("queue-data.sqlite3");
    let store = SqliteUserDataStore::open(&database).unwrap();

    // Default empty state before any save
    let initial = store.load_saved_queue().unwrap();
    assert!(initial.items.is_empty());
    assert_eq!(initial.current_index, -1);
    assert_eq!(initial.play_mode, "order");

    // Save 120 items (+ blank item) with out-of-bounds index & invalid play_mode -> capped at 100
    let mut items = vec![SavedQueueItem {
        video_id: "   ".into(),
        part_id: "1".into(),
        title: "ignored".into(),
        author_name: "none".into(),
        author_id: None,
        cover_id: None,
        duration_ms: 0,
    }];
    for i in 0..120_u64 {
        items.push(SavedQueueItem {
            video_id: format!("BV1Q{i:03}"),
            part_id: format!("{}", 1000 + i),
            title: format!("  曲目 {i}\0 "),
            author_name: "歌手".into(),
            author_id: Some("42".into()),
            cover_id: Some(format!("https://i0.hdslb.com/{i}.jpg")),
            duration_ms: 180_000,
        });
    }
    let saved_count = store
        .save_saved_queue(&SavedQueueState {
            items,
            current_index: 500,
            play_mode: "bogus-mode".into(),
        })
        .unwrap();
    assert_eq!(saved_count, MAX_SAVED_QUEUE_ITEMS);
    drop(store);

    // Reopen SQLite and confirm persistence, truncation, clamping, sanitization
    let reopened = SqliteUserDataStore::open(&database).unwrap();
    let loaded = reopened.load_saved_queue().unwrap();
    assert_eq!(loaded.items.len(), MAX_SAVED_QUEUE_ITEMS);
    assert_eq!(loaded.items[0].video_id, "BV1Q000");
    assert_eq!(loaded.items[0].title, "曲目 0");
    assert_eq!(loaded.current_index, 99);
    assert_eq!(loaded.play_mode, "order");

    // Corrupt JSON in saved_queue_v1 degrades safely to empty default without blocking boot
    {
        let raw_conn = rusqlite::Connection::open(&database).unwrap();
        raw_conn
            .execute(
                "INSERT INTO app_state(state_key, state_json, updated_at) VALUES ('saved_queue_v1', '{corrupt', unixepoch())
                 ON CONFLICT(state_key) DO UPDATE SET state_json = excluded.state_json",
                [],
            )
            .unwrap();
    }
    let recovered = reopened.load_saved_queue().unwrap();
    assert!(recovered.items.is_empty());
    assert_eq!(recovered.current_index, -1);
    assert_eq!(recovered.play_mode, "order");

    // Clear removes the row cleanly
    assert!(reopened.clear_saved_queue().unwrap());
    assert!(!reopened.clear_saved_queue().unwrap());
    assert!(reopened.load_saved_queue().unwrap().items.is_empty());
}

#[test]
fn thumbhash_persists_across_reopen_and_clears_cleanly() {
    use miaobb_native_core::infrastructure::image_variants::canonical_image_hash;

    let temp_dir = tempfile::tempdir().unwrap();
    let db_path = temp_dir.path().join("thumbhash.sqlite3");
    let url_hash = canonical_image_hash("https://i0.hdslb.com/bfs/archive/demo.jpg");
    let sample_hash = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10];

    {
        let store = SqliteUserDataStore::open(&db_path).unwrap();
        assert_eq!(store.load_thumbhash(&url_hash).unwrap(), None);
        store.save_thumbhash(&url_hash, &sample_hash).unwrap();
        assert_eq!(
            store.load_thumbhash(&url_hash).unwrap().as_deref(),
            Some(sample_hash.as_slice())
        );
        // Invalid keys / payloads are rejected cleanly.
        assert!(store.save_thumbhash("short", &sample_hash).is_err());
        assert!(store.save_thumbhash(&url_hash, &[1, 2, 3]).is_err());
    }

    let reopened = SqliteUserDataStore::open(&db_path).unwrap();
    let recent = reopened.load_recent_thumbhashes(64).unwrap();
    assert_eq!(recent.get(&url_hash), Some(&sample_hash));

    reopened.clear_thumbhashes().unwrap();
    assert!(reopened.load_recent_thumbhashes(64).unwrap().is_empty());
}
