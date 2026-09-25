use miaobb_contracts::generated::FavoriteNodeDto;

use crate::domain::favorites::{FavoriteNode, FavoriteTree};

pub fn favorite_tree_to_dto(tree: &FavoriteTree) -> FavoriteNodeDto {
    favorite_node_to_dto(tree.root())
}

fn favorite_node_to_dto(node: &FavoriteNode) -> FavoriteNodeDto {
    FavoriteNodeDto {
        id: node.id.clone(),
        name: node.name.clone(),
        children: node.children.iter().map(favorite_node_to_dto).collect(),
        video_ids: node.video_ids.clone(),
    }
}
