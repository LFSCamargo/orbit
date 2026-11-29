use tauri::AppHandle;

use crate::models::GameProvider;
use crate::modules::storage::adapters::installer;
use crate::modules::storage::structs::ports::UninstallReport;

/// Deletes a Windows Steam game Orbit downloaded or reads from a Steam
/// library folder. The owned title stays in the library as not installed.
/// Saves are kept unless `delete_prefix` is set.
#[tauri::command]
pub async fn uninstall_steam_game(
    app: AppHandle,
    app_id: String,
    delete_prefix: bool,
) -> Result<UninstallReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        installer(&GameProvider::Steam)?.uninstall(&app, &app_id, delete_prefix)
    })
    .await
    .map_err(|_| "Uninstall stopped".to_string())?
}
