use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::models::SwitchLibraryScan;
use crate::modules::library::adapters::astris::library::{
    scan_switch_library, scan_switch_library_from_library as scan_library_from_db,
};
use crate::AppState;

#[tauri::command]
pub async fn scan_switch_library_folder(
    app: AppHandle,
    folder: String,
) -> Result<SwitchLibraryScan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_switch_library(&app.state::<AppState>().repo, &PathBuf::from(folder))
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn scan_switch_library_from_library(
    app: AppHandle,
) -> Result<SwitchLibraryScan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_library_from_db(&app.state::<AppState>().repo)
    })
    .await
    .map_err(|err| err.to_string())?
}
