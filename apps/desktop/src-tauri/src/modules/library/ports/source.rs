use crate::modules::library::structs::ports::ImportError;
use async_trait::async_trait;

use crate::models::ImportedGame;

#[async_trait]
pub trait GameImporter: Send + Sync {
    async fn detect(&self) -> Result<bool, ImportError>;
    async fn discover_games(&self) -> Result<Vec<ImportedGame>, ImportError>;
}
