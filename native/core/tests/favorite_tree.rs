use miaobb_native_core::domain::favorites::{FavoriteNode, FavoriteTree, FavoriteTreeError};

#[test]
fn creates_nested_folders_and_prevents_invalid_mutations() {
    let mut tree = FavoriteTree::new("本地收藏");
    let root_id = tree.root_id().to_owned();
    let parent_id = tree.create_folder(&root_id, "KTV 必点").unwrap();
    let child_id = tree.create_folder(&parent_id, "练唱").unwrap();

    tree.add_video(&child_id, "BV1TEST").unwrap();
    tree.add_video(&child_id, "BV1TEST").unwrap();

    let child = tree.find(&child_id).unwrap();
    assert_eq!(child.video_ids, vec!["BV1TEST"]);
    assert_eq!(
        tree.create_folder(&parent_id, "  "),
        Err(FavoriteTreeError::EmptyName)
    );
    assert_eq!(
        tree.delete_folder(&root_id),
        Err(FavoriteTreeError::RootMutation)
    );
}

#[test]
fn renames_and_deletes_a_whole_subtree() {
    let mut tree = FavoriteTree::new("本地收藏");
    let root_id = tree.root_id().to_owned();
    let parent_id = tree.create_folder(&root_id, "Live").unwrap();
    let child_id = tree.create_folder(&parent_id, "2026").unwrap();

    tree.rename_folder(&child_id, "现场").unwrap();
    assert_eq!(tree.find(&child_id).unwrap().name, "现场");
    tree.delete_folder(&parent_id).unwrap();
    assert!(tree.find(&child_id).is_none());
}

#[test]
fn can_restore_a_valid_native_owned_tree() {
    let root = FavoriteNode {
        id: "root".into(),
        name: "本地收藏".into(),
        children: vec![],
        video_ids: vec![],
    };
    let tree = FavoriteTree::restore(root).unwrap();
    assert_eq!(tree.root_id(), "root");
}
