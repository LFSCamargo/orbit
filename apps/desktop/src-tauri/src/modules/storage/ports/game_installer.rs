//! The installer port: download, update and uninstall a provider's games.
use crate::modules::storage::structs::ports::{UninstallReport, UpdateStart};
use tauri::AppHandle;

pub trait GameInstaller: Send + Sync {
    /// Queues the title's download and returns at once. `location` names an
    /// install location; without one the title's current one is kept.
    fn download(
        &self,
        app: &AppHandle,
        title_id: &str,
        location: Option<&str>,
    ) -> Result<(), String>;

    /// Brings an installed title up to date, re-fetching missing or changed files.
    fn update(&self, app: &AppHandle, title_id: &str) -> Result<UpdateStart, String>;

    /// Deletes the title's files; `delete_data` also deletes its saves.
    fn uninstall(
        &self,
        app: &AppHandle,
        title_id: &str,
        delete_data: bool,
    ) -> Result<UninstallReport, String>;
}
