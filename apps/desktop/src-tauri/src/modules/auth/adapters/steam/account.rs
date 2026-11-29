//! The Steam for Windows account Orbit remembers: status, preferences, sign-out.
use crate::database::GameRepository;
use crate::modules::auth::adapters::steam::sign_in::*;
use crate::modules::clients::adapters::steam::windows::*;
use crate::modules::library::adapters::steam::windows_library::*;
use crate::modules::settings::use_cases::steam as steam_settings;
use crate::utils::paths::app_data_dir;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

pub fn session_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("steam-windows")
}

pub fn status(repo: &GameRepository) -> Result<SteamWindowsStatus, String> {
    adopt_existing_client_login(repo)?;
    let account = stored_account(repo)?;
    let owned_count = stored_entries(repo)?.len();
    let signed_in = account.is_some();
    let steam_installed = steam_client_ready(&steam_prefix());
    let client_running = live_client_running();
    let client_logged_in = live_client_logged_on();
    let (client_phase, client_caption) =
        crate::modules::auth::adapters::steam::client_status::describe(
            signed_in,
            steam_installed,
            client_running,
            client_logged_in,
        );
    Ok(SteamWindowsStatus {
        signed_in,
        account_name: account,
        steam_installed,
        client_running,
        client_logged_in,
        client_phase,
        client_caption,
        owned_count,
        session_ready: crate::modules::clients::adapters::steam::native::session::has_saved(
            &session_dir(&app_data_dir()),
        ),
        mac_steam_installed: crate::modules::clients::adapters::steam::mac::client::installed(),
    })
}

pub(crate) fn emit_status(app: &AppHandle, repo: &GameRepository) {
    if let Ok(current) = status(repo) {
        if let Err(err) = app.emit("steam-client", &current) {
            eprintln!("Could not emit Steam client status: {err}");
        }
    }
}

pub(crate) fn set_login_window_running(running: bool) {
    CLIENT_RUNNING.store(running, Ordering::Relaxed);
}

pub(crate) fn login_in_progress() -> bool {
    CLIENT_RUNNING.load(Ordering::Relaxed)
}

pub fn cancel_sign_in() {
    CANCEL_SIGN_IN.store(true, Ordering::Relaxed);
}

pub fn begin_sign_in() {
    CANCEL_SIGN_IN.store(false, Ordering::Relaxed);
}

pub fn sign_in_cancelled() -> bool {
    CANCEL_SIGN_IN.load(Ordering::Relaxed)
}

pub fn disconnect(repo: &GameRepository, data_dir: &Path) -> Result<(), String> {
    if let Some(wine) = steam_wine_binary() {
        stop_steam_wineserver(&wine, &session_dir(data_dir).join("prefix"));
    }
    crate::modules::library::adapters::steam::catalog::background_sync::remove_sync_dir(
        &crate::modules::compatibility::adapters::wine::root(),
    )?;
    remove_session_dir(data_dir)?;
    steam_settings::ACCOUNT.save(repo, &None)?;
    steam_settings::LIBRARY.save(repo, &json!([]))?;
    Ok(())
}

pub fn preferences(repo: &GameRepository) -> Result<SteamWindowsPreferences, String> {
    Ok(steam_settings::PREFERENCES
        .load_lossy(repo)?
        .unwrap_or_default())
}

pub fn set_preferences(
    repo: &GameRepository,
    mut preferences: SteamWindowsPreferences,
) -> Result<SteamWindowsPreferences, String> {
    preferences.additional_library_paths =
        crate::modules::clients::adapters::steam::common::library_paths::validate(
            &preferences.additional_library_paths,
        )?;
    steam_settings::PREFERENCES.save(repo, &preferences)?;
    Ok(preferences)
}

pub(crate) fn save_account(repo: &GameRepository, name: &str) -> Result<(), String> {
    steam_settings::ACCOUNT.save(repo, &Some(name.to_string()))
}

pub(crate) fn stored_account(repo: &GameRepository) -> Result<Option<String>, String> {
    Ok(steam_settings::ACCOUNT
        .load_lossy(repo)?
        .flatten()
        .filter(|name| {
            crate::modules::clients::adapters::steam::common::account::valid_account_name(name)
        }))
}

pub(crate) fn remove_session_dir(data_dir: &Path) -> Result<(), String> {
    let session = session_dir(data_dir);
    if !session.exists() {
        return Ok(());
    }
    let parent = data_dir.canonicalize().map_err(|err| err.to_string())?;
    let target = session.canonicalize().map_err(|err| err.to_string())?;
    if target.parent() != Some(parent.as_path()) {
        return Err("Refusing to delete a Steam folder outside Orbit's data".into());
    }
    fs::remove_dir_all(&target).map_err(|err| err.to_string())
}
