use tauri::{AppHandle, State};

use crate::models::GameProvider;
use crate::modules::storage::adapters::installer;
use crate::modules::storage::structs::ports::UpdateStart;
use crate::modules::storage::use_cases::locations::{self as install_locations, InstallLocation};
use crate::modules::storage::use_cases::queue::{self as download_queue, DownloadQueue};
use crate::AppState;

/// Adds an owned Steam title to the download queue and returns at once.
/// `location` is an id from `list_install_locations`; without one the
/// game's current location (or the last one used) is kept.
/// Progress and completion arrive through `steam-download-progress`.
#[tauri::command]
pub fn enqueue_steam_download(
    app: AppHandle,
    app_id: String,
    location: Option<String>,
) -> Result<(), String> {
    installer(&GameProvider::Steam)?.download(&app, &app_id, location.as_deref())
}

/// Repair Installation: Steam checks every file of an installed game and
/// downloads what is missing or changed, then the game's install scripts run
/// again. Returns `queued` (progress in the download queue) or `steam` when
/// the open Steam for Mac window validates it instead.
#[tauri::command]
pub fn repair_steam_game(app: AppHandle, app_id: String) -> Result<String, String> {
    Ok(
        match installer(&GameProvider::Steam)?.update(&app, &app_id)? {
            UpdateStart::InClient => "steam",
            UpdateStart::Queued => "queued",
        }
        .into(),
    )
}

#[tauri::command]
pub fn get_download_queue() -> DownloadQueue {
    download_queue::snapshot()
}

/// Removes a waiting title, or cancels it when it is the one downloading.
#[tauri::command]
pub fn remove_queued_download(app: AppHandle, app_id: String) {
    download_queue::remove(&app, &app_id);
}

#[tauri::command]
pub fn start_queued_download_now(app: AppHandle, app_id: String) {
    download_queue::start_now(&app, &app_id);
}

#[tauri::command]
pub fn pause_active_download() {
    download_queue::pause_active();
}

/// This Mac and each folder the person added, with free space.
#[tauri::command]
pub fn list_install_locations() -> Vec<InstallLocation> {
    install_locations::list()
}

#[tauri::command]
pub fn add_install_location(
    state: State<'_, AppState>,
    path: String,
) -> Result<InstallLocation, String> {
    install_locations::add(&state.repo, std::path::Path::new(&path))
}

#[tauri::command]
pub fn remove_install_location(state: State<'_, AppState>, id: String) -> Result<(), String> {
    install_locations::remove(&state.repo, &id)
}
