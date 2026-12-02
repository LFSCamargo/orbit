use tauri::{AppHandle, Manager, State};

use crate::modules::compression::use_cases::job::{self, CompressionStatus, CompressionTarget};
use crate::AppState;

/// Per-game compression tracking, active job progress.
#[tauri::command]
pub fn get_game_compression(state: State<'_, AppState>) -> CompressionStatus {
    job::status(&state.repo)
}

/// Enqueues compression or decompression for one installed game folder on the
/// shared Downloads activity queue. Progress arrives through both
/// `steam-download-progress` and `game-compression-progress`.
#[tauri::command]
pub async fn set_game_folder_compression(
    app: AppHandle,
    path: String,
    enabled: bool,
) -> Result<CompressionStatus, String> {
    tauri::async_runtime::spawn_blocking(move || job::enqueue_root(&app, &path, enabled))
        .await
        .map_err(|_| "Could not start game compression".to_string())?
}

/// Returns the installed APFS target.
#[tauri::command]
pub async fn get_compression_target(app: AppHandle, path: String) -> Option<CompressionTarget> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let entries = crate::modules::library::use_cases::listing::entries(&state).ok()?;
        job::target_info(&state.repo, &entries, &path)
    })
    .await
    .ok()
    .flatten()
}
