use crate::application::ports::{ApplicationError, FavoriteRepository};
use crate::domain::favorites::FavoriteTree;

pub struct FavoriteService<'a, R: FavoriteRepository> {
    repository: &'a R,
}

impl<'a, R: FavoriteRepository> FavoriteService<'a, R> {
    pub fn new(repository: &'a R) -> Self {
        Self { repository }
    }

    pub fn get_tree(&self) -> Result<FavoriteTree, ApplicationError> {
        self.repository.load_favorites()
    }

    pub fn create_folder(&self, parent_id: &str, name: &str) -> Result<String, ApplicationError> {
        self.mutate(|tree| tree.create_folder(parent_id, name))
    }

    pub fn rename_folder(&self, node_id: &str, name: &str) -> Result<(), ApplicationError> {
        self.mutate(|tree| tree.rename_folder(node_id, name))
    }

    pub fn delete_folder(&self, node_id: &str) -> Result<(), ApplicationError> {
        self.mutate(|tree| tree.delete_folder(node_id))
    }

    pub fn add_video(&self, node_id: &str, video_id: &str) -> Result<(), ApplicationError> {
        self.mutate(|tree| tree.add_video(node_id, video_id))
    }

    pub fn remove_video(&self, node_id: &str, video_id: &str) -> Result<(), ApplicationError> {
        self.mutate(|tree| tree.remove_video(node_id, video_id))
    }

    fn mutate<T>(
        &self,
        operation: impl FnOnce(
            &mut FavoriteTree,
        ) -> Result<T, crate::domain::favorites::FavoriteTreeError>,
    ) -> Result<T, ApplicationError> {
        let mut tree = self.repository.load_favorites()?;
        let result = operation(&mut tree)?;
        self.repository.save_favorites(&tree)?;
        Ok(result)
    }
}
