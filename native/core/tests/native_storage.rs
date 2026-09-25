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
        wifi_only: false,
        resume_playback: true,
        auto_profile: false,
        follow_system: true,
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
