use miaobb_native_core::application::favorites::FavoriteService;
use miaobb_native_core::infrastructure::storage::sqlite::SqliteUserDataStore;

#[test]
fn application_service_persists_every_favorite_command() {
    let temp = tempfile::tempdir().unwrap();
    let database = temp.path().join("user-data.sqlite3");
    let store = SqliteUserDataStore::open(&database).unwrap();
    let service = FavoriteService::new(&store);

    let tree = service.get_tree().unwrap();
    let folder_id = service.create_folder(tree.root_id(), "KTV").unwrap();
    service.add_video(&folder_id, "BV1TEST").unwrap();
    service.rename_folder(&folder_id, "练唱").unwrap();

    let reopened = SqliteUserDataStore::open(&database).unwrap();
    let saved = FavoriteService::new(&reopened).get_tree().unwrap();
    assert_eq!(saved.find(&folder_id).unwrap().name, "练唱");
    assert_eq!(saved.find(&folder_id).unwrap().video_ids, vec!["BV1TEST"]);
}

#[test]
fn dto_mapping_is_confined_to_the_native_interface_layer() {
    let tree = miaobb_native_core::domain::favorites::FavoriteTree::new("本地收藏");
    let dto = miaobb_native_core::interface::dto::favorite_tree_to_dto(&tree);

    assert_eq!(dto.id, "root");
    assert_eq!(dto.name, "本地收藏");
}
