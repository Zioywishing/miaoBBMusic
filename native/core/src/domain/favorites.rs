use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteNode {
    pub id: String,
    pub name: String,
    pub children: Vec<FavoriteNode>,
    pub video_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteTree {
    root: FavoriteNode,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum FavoriteTreeError {
    #[error("favorite folder name cannot be empty")]
    EmptyName,
    #[error("favorite folder was not found")]
    NotFound,
    #[error("the favorite root cannot be renamed or deleted")]
    RootMutation,
    #[error("favorite tree contains invalid or duplicate ids")]
    InvalidTree,
}

impl FavoriteTree {
    pub fn new(root_name: impl Into<String>) -> Self {
        Self {
            root: FavoriteNode {
                id: "root".into(),
                name: root_name.into(),
                children: Vec::new(),
                video_ids: Vec::new(),
            },
        }
    }

    pub fn restore(root: FavoriteNode) -> Result<Self, FavoriteTreeError> {
        let mut ids = HashSet::new();
        if root.id.is_empty() || root.name.trim().is_empty() || !collect_unique_ids(&root, &mut ids)
        {
            return Err(FavoriteTreeError::InvalidTree);
        }
        Ok(Self { root })
    }

    pub fn root_id(&self) -> &str {
        &self.root.id
    }

    pub fn root(&self) -> &FavoriteNode {
        &self.root
    }

    pub fn find(&self, node_id: &str) -> Option<&FavoriteNode> {
        find_node(&self.root, node_id)
    }

    pub fn create_folder(
        &mut self,
        parent_id: &str,
        name: &str,
    ) -> Result<String, FavoriteTreeError> {
        let normalized = normalized_name(name)?;
        let parent = find_node_mut(&mut self.root, parent_id).ok_or(FavoriteTreeError::NotFound)?;
        let id = format!("folder-{}", Uuid::new_v4());
        parent.children.push(FavoriteNode {
            id: id.clone(),
            name: normalized,
            children: Vec::new(),
            video_ids: Vec::new(),
        });
        Ok(id)
    }

    pub fn rename_folder(&mut self, node_id: &str, name: &str) -> Result<(), FavoriteTreeError> {
        if node_id == self.root.id {
            return Err(FavoriteTreeError::RootMutation);
        }
        let normalized = normalized_name(name)?;
        let node = find_node_mut(&mut self.root, node_id).ok_or(FavoriteTreeError::NotFound)?;
        node.name = normalized;
        Ok(())
    }

    pub fn delete_folder(&mut self, node_id: &str) -> Result<(), FavoriteTreeError> {
        if node_id == self.root.id {
            return Err(FavoriteTreeError::RootMutation);
        }
        if remove_node(&mut self.root, node_id) {
            Ok(())
        } else {
            Err(FavoriteTreeError::NotFound)
        }
    }

    pub fn add_video(&mut self, node_id: &str, video_id: &str) -> Result<(), FavoriteTreeError> {
        let node = find_node_mut(&mut self.root, node_id).ok_or(FavoriteTreeError::NotFound)?;
        if !node.video_ids.iter().any(|id| id == video_id) {
            node.video_ids.push(video_id.to_owned());
        }
        Ok(())
    }

    pub fn remove_video(&mut self, node_id: &str, video_id: &str) -> Result<(), FavoriteTreeError> {
        let node = find_node_mut(&mut self.root, node_id).ok_or(FavoriteTreeError::NotFound)?;
        node.video_ids.retain(|id| id != video_id);
        Ok(())
    }
}

fn normalized_name(name: &str) -> Result<String, FavoriteTreeError> {
    let normalized = name.trim();
    if normalized.is_empty() {
        Err(FavoriteTreeError::EmptyName)
    } else {
        Ok(normalized.to_owned())
    }
}

fn find_node<'a>(node: &'a FavoriteNode, node_id: &str) -> Option<&'a FavoriteNode> {
    if node.id == node_id {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| find_node(child, node_id))
}

fn find_node_mut<'a>(node: &'a mut FavoriteNode, node_id: &str) -> Option<&'a mut FavoriteNode> {
    if node.id == node_id {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_node_mut(child, node_id))
}

fn remove_node(node: &mut FavoriteNode, node_id: &str) -> bool {
    if let Some(index) = node.children.iter().position(|child| child.id == node_id) {
        node.children.remove(index);
        return true;
    }
    node.children
        .iter_mut()
        .any(|child| remove_node(child, node_id))
}

fn collect_unique_ids(node: &FavoriteNode, ids: &mut HashSet<String>) -> bool {
    ids.insert(node.id.clone())
        && node
            .children
            .iter()
            .all(|child| collect_unique_ids(child, ids))
}
