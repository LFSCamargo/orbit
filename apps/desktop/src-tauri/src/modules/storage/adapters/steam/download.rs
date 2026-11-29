//! Game downloads through SteamCMD or the container client, and their stop/pause state.
use crate::database::GameRepository;
use crate::models::{GameArtwork, GamePlatform, GameProvider, ImportedGame, LaunchConfiguration};
use crate::modules::auth::adapters::steam::account::*;
use crate::modules::clients::adapters::steam::common::install::{
    find_game_executable, valid_app_id,
};
use crate::modules::clients::adapters::steam::windows::*;
use crate::modules::compatibility::adapters::wine::WineProfile;
use crate::modules::library::adapters::steam::catalog::{self as steam_catalog};
use crate::modules::library::adapters::steam::windows_library::*;
use serde_json::json;
use std::path::Path;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};

pub(crate) fn download_active() -> bool {
    DOWNLOAD_ACTIVE.load(Ordering::SeqCst)
}

/// Stops the running game download and reports it as cancelled.
pub fn cancel_download() {
    stop_download(STOP_CANCEL);
}

/// Stops the running game download so the queue can resume it later.
/// SteamCMD keeps partial files, so the next run continues where this one stopped.
pub fn pause_download() {
    stop_download(STOP_PAUSE);
}

/// Stops the running game download because the network is gone.
pub fn stop_for_network() {
    stop_download(STOP_OFFLINE);
}

pub(crate) fn stop_download(reason: u8) {
    if !DOWNLOAD_ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    DOWNLOAD_STOP.store(reason, Ordering::SeqCst);
    DOWNLOAD_CANCEL.store(true, Ordering::SeqCst);
    kill_download_child();
}

/// Records the size Steam reported for the finished download.
pub(crate) fn note_download_total(bytes: u64) {
    LAST_TOTAL.fetch_max(bytes, Ordering::SeqCst);
}

pub(crate) fn kill_download_child() {
    if let Some(child) = DOWNLOAD_CHILD.lock().as_mut() {
        let _ = child.kill();
    }
}

/// Bytes SteamCMD downloaded for the last finished game, when it reported any.
pub fn last_download_total() -> Option<i64> {
    let total = LAST_TOTAL.load(Ordering::SeqCst);
    (total > 0).then(|| i64::try_from(total).unwrap_or(i64::MAX))
}

pub(crate) fn stop_outcome() -> Option<DownloadOutcome> {
    match DOWNLOAD_STOP.load(Ordering::SeqCst) {
        STOP_CANCEL => Some(DownloadOutcome::Cancelled),
        STOP_PAUSE => Some(DownloadOutcome::Paused),
        STOP_OFFLINE => Some(DownloadOutcome::Offline),
        _ => None,
    }
}

/// Downloads one owned game: its macOS build through Steam for Mac when
/// `native`, otherwise the Windows build through the game container's client.
pub fn download(
    app: &AppHandle,
    repo: &GameRepository,
    app_id: &str,
    label: &str,
    native: bool,
) -> Result<DownloadOutcome, String> {
    if !valid_app_id(app_id) {
        return Err("Steam app id must be a number".into());
    }
    if DOWNLOAD_ACTIVE
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A Steam download is already running".into());
    }
    DOWNLOAD_STOP.store(STOP_NONE, Ordering::SeqCst);
    DOWNLOAD_CANCEL.store(false, Ordering::SeqCst);
    LAST_TOTAL.store(0, Ordering::SeqCst);
    let key = format!("steam:{app_id}");
    // A pause or cancel during container start-up surfaces as an error from
    // the launch path; report it as the stop it was.
    let result = prepare_and_run_download(app, repo, app_id, &key, label, native)
        .or_else(|error| stop_outcome().ok_or(error));
    DOWNLOAD_ACTIVE.store(false, Ordering::SeqCst);
    DOWNLOAD_STOP.store(STOP_NONE, Ordering::SeqCst);
    result
}

/// Downloads with the container's signed-in Windows Steam client (one login
/// for sign-in, Play and downloads), or with Steam for Mac and its own login
/// for a native build. SteamCMD is no longer used: it needs a separate login
/// the Windows client's DPAPI-wrapped token cannot provide.
pub(crate) fn prepare_and_run_download(
    app: &AppHandle,
    repo: &GameRepository,
    app_id: &str,
    key: &str,
    label: &str,
    native: bool,
) -> Result<DownloadOutcome, String> {
    emit_game_progress(
        app,
        key,
        label,
        json!({ "phase": "Installing", "component": label, "message": "Preparing" }),
    );
    let outcome = if native {
        crate::modules::storage::adapters::steam::mac_download::run(app, app_id, key, label)?
    } else {
        stored_account(repo)?.ok_or("Sign in to Steam in Settings → Steam, then try again.")?;
        crate::modules::storage::adapters::steam::client_download::run(
            app,
            repo,
            app_id,
            key,
            label,
            &DOWNLOAD_CANCEL,
        )?
    };
    if outcome == DownloadOutcome::Completed {
        let _ = app.emit(
            "steam-download-progress",
            json!({
                "key": key,
                "label": label,
                "done": true,
                "progress": { "phase": "Ready", "component": label, "message": "Installed" }
            }),
        );
    }
    Ok(outcome)
}

pub(crate) fn emit_game_progress(
    app: &AppHandle,
    key: &str,
    label: &str,
    progress: serde_json::Value,
) {
    let _ = app.emit(
        "steam-download-progress",
        json!({ "key": key, "label": label, "done": false, "progress": progress }),
    );
}

pub fn play(repo: &GameRepository, app_id: &str) -> Result<String, String> {
    if !valid_app_id(app_id) {
        return Err("Steam app id must be a number".into());
    }
    let libraries = play_library_paths(repo);
    let library = install_index(&libraries);
    let executable =
        crate::modules::clients::adapters::steam::native::installed::executable_in_libraries(
            app_id,
            &libraries,
            &orbit_install_dirs(app_id),
        )
        .or_else(|| {
            crate::modules::clients::adapters::steam::native::installed::executable_from_manifest(
                app_id,
                &libraries,
                &container_manifest(app_id)?,
            )
        })
        .or_else(|| {
            let dirs = crate::modules::clients::adapters::steam::native::installed::install_dirs(
                &wine_steam_root(),
                &[app_id.to_string()],
            );
            crate::modules::clients::adapters::steam::native::installed::executable_by_installdir(
                dirs.get(app_id)?,
                &libraries,
            )
        })
        .ok_or("Download the game before playing")?;
    let runtime = play_wine_binary(repo)
        .ok_or("Install a Windows compatibility runtime in Settings before playing this game")?;
    save_install(repo, app_id, &executable, &runtime, &library)
}

/// Saves a finished Orbit download as a library installation, so the title
/// shows as installed (with its size) before it is played the first time.
/// The runtime is filled in when one is installed; `play` refreshes it.
pub fn register_download(repo: &GameRepository, app_id: &str) -> Result<String, String> {
    if !valid_app_id(app_id) {
        return Err("Steam app id must be a number".into());
    }
    let executable = orbit_install_dirs(app_id)
        .iter()
        .find_map(|dir| find_game_executable(dir))
        .ok_or("The download finished without a game executable")?;
    let runtime = play_wine_binary(repo).unwrap_or_default();
    save_install(
        repo,
        app_id,
        &executable,
        &runtime,
        &crate::modules::clients::adapters::steam::common::manifest::SteamInstallIndex::default(),
    )
}

/// Sizes Steam recorded for an Orbit-managed install, read from the
/// appmanifest SteamCMD writes next to the game files.
pub fn orbit_install_sizes(
    app_id: &str,
) -> crate::modules::clients::adapters::steam::common::manifest::ManifestSizes {
    let client_manifest =
        crate::modules::storage::adapters::steam::client_download::game_steamapps(app_id)
            .ok()
            .map(|steamapps| {
                crate::modules::clients::adapters::steam::common::manifest::manifest_path(
                    &steamapps, app_id,
                )
            });
    orbit_install_dirs(app_id)
        .iter()
        .map(|dir| dir.join(format!("steamapps/appmanifest_{app_id}.acf")))
        .chain(client_manifest)
        .map(|manifest| {
            crate::modules::clients::adapters::steam::common::manifest::manifest_sizes(&manifest)
        })
        .find(|sizes| sizes.size_on_disk.is_some())
        .unwrap_or_default()
}

pub(crate) fn save_install(
    repo: &GameRepository,
    app_id: &str,
    executable: &Path,
    runtime: &Path,
    library: &crate::modules::clients::adapters::steam::common::manifest::SteamInstallIndex,
) -> Result<String, String> {
    let title = stored_entries(repo)?
        .into_iter()
        .find(|entry| entry.app_id == app_id)
        .map(|entry| entry.title)
        .filter(|title| !steam_catalog::is_placeholder_title(title, app_id))
        .or_else(|| {
            library
                .by_id
                .get(app_id)
                .map(|install| install.title.clone())
        })
        .unwrap_or_else(|| format!("Steam {app_id}"));
    let imported = ImportedGame {
        stable_key: format!("steam-windows:{app_id}"),
        title: title.clone(),
        sort_title: title.to_lowercase(),
        description: None,
        provider: GameProvider::Steam,
        platform: GamePlatform::Windows,
        source_id: Some(app_id.to_string()),
        launch_config: LaunchConfiguration::Wine {
            profile: WineProfile {
                executable: executable.to_string_lossy().into_owned(),
                runtime_path: runtime.to_string_lossy().into_owned(),
                ..WineProfile::default()
            },
        },
        artwork: GameArtwork {
            cover: Some(steam_catalog::cover_url(app_id)),
            hero: Some(steam_catalog::hero_url(app_id)),
            logo: Some(steam_catalog::logo_url(app_id)),
            icon: None,
        },
        total_playtime_seconds: 0,
        install_size_bytes: orbit_install_sizes(app_id).size_on_disk.or_else(|| {
            library
                .by_id
                .get(app_id)
                .and_then(|install| install.size_on_disk)
        }),
        achievements: Vec::new(),
    };
    let upserted = repo
        .upsert_imported(&[imported])
        .map_err(|err| err.to_string())?;
    upserted
        .game_ids
        .into_iter()
        .next()
        .ok_or_else(|| "The game could not be saved".into())
}
