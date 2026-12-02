use tauri::{AppHandle, Manager};

use crate::models::GameProvider;
use crate::modules::storage::adapters::installer;
use crate::modules::storage::structs::ports::UpdateStart;
use crate::modules::storage::use_cases::locations::{self as install_locations, InstallLocation};
use crate::modules::storage::use_cases::queue::{self as download_queue, DownloadQueue};
use crate::AppState;

/// Adds an owned Steam title to the download queue and returns at once.
/// `location` is an id from `list_install_locations`; without one the
/// game's current location (or the last one used) is kept.
/// `platform` is `"macos"` or `"windows"`; without one, Orbit defaults to
/// the macOS build when available and Steam for Mac is installed.
/// Progress and completion arrive through `steam-download-progress`.
#[tauri::command]
pub async fn enqueue_steam_download(
    app: AppHandle,
    app_id: String,
    location: Option<String>,
    platform: Option<String>,
    compress: Option<bool>,
) -> Result<(), String> {
    let target = crate::modules::storage::adapters::steam::mac_download::parse_download_platform(
        platform.as_deref(),
    )?;
    let compress = compress.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        installer(&GameProvider::Steam)?.download(
            &app,
            &app_id,
            location.as_deref(),
            target,
            compress,
        )
    })
    .await
    .map_err(|_| "Steam download failed to queue".to_string())?
}

/// Repair Installation: Steam checks every file of an installed game and
/// downloads what is missing or changed, then the game's install scripts run
/// again. Returns `queued` (progress in the download queue) or `steam` when
/// the open Steam for Mac window validates it instead.
#[tauri::command]
pub async fn repair_steam_game(
    app: AppHandle,
    app_id: String,
    platform: Option<String>,
) -> Result<String, String> {
    let target = crate::modules::storage::adapters::steam::mac_download::parse_download_platform(
        platform.as_deref(),
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(
            match installer(&GameProvider::Steam)?.update(&app, &app_id, target)? {
                UpdateStart::InClient => "steam",
                UpdateStart::Queued => "queued",
            }
            .into(),
        )
    })
    .await
    .map_err(|_| "Steam repair failed to start".to_string())?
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
pub async fn list_install_locations() -> Result<Vec<InstallLocation>, String> {
    tauri::async_runtime::spawn_blocking(install_locations::list)
        .await
        .map_err(|_| "Could not read install locations".to_string())
}

#[tauri::command]
pub async fn add_install_location(
    app: AppHandle,
    path: String,
    replace_id: Option<String>,
) -> Result<InstallLocation, String> {
    tauri::async_runtime::spawn_blocking(move || {
        install_locations::add(
            &app.state::<AppState>().repo,
            std::path::Path::new(&path),
            replace_id.as_deref(),
        )
    })
    .await
    .map_err(|_| "Could not add install location".to_string())?
}

#[tauri::command]
pub async fn remove_install_location(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        install_locations::remove(&app.state::<AppState>().repo, &id)
    })
    .await
    .map_err(|_| "Could not remove install location".to_string())?
}
