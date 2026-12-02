//! The installer port: download, update and uninstall a provider's games.
use crate::models::GamePlatform;
use crate::modules::storage::structs::ports::{UninstallReport, UpdateStart};
use tauri::AppHandle;

pub trait GameInstaller: Send + Sync {
    /// Queues the title's download and returns at once. `location` names an
    /// install location; without one the title's current one is kept.
    /// `platform` selects the target build (`macos` or `windows`); without one
    /// the provider chooses its default. `compress` opts into compressing the
    /// installed game folder after download completes.
    fn download(
        &self,
        app: &AppHandle,
        title_id: &str,
        location: Option<&str>,
        platform: Option<GamePlatform>,
        compress: bool,
    ) -> Result<(), String>;

    /// Brings an installed title up to date, re-fetching missing or changed files.
    /// `platform` disambiguates when both macOS and Windows builds are installed.
    fn update(
        &self,
        app: &AppHandle,
        title_id: &str,
        platform: Option<GamePlatform>,
    ) -> Result<UpdateStart, String>;

    /// Deletes the title's files; `delete_data` also deletes its saves.
    fn uninstall(
        &self,
        app: &AppHandle,
        title_id: &str,
        delete_data: bool,
    ) -> Result<UninstallReport, String>;
}
