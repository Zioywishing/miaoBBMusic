use thiserror::Error;


use crate::domain::favorites::{FavoriteTree, FavoriteTreeError};

#[derive(Debug, Error)]
pub enum ApplicationError {
    #[error(transparent)]
    Favorite(#[from] FavoriteTreeError),
    #[error("native repository failed: {0}")]
    Repository(String),
}

pub trait FavoriteRepository {
    fn load_favorites(&self) -> Result<FavoriteTree, ApplicationError>;
    fn save_favorites(&self, tree: &FavoriteTree) -> Result<(), ApplicationError>;
}

