//! Steam's installer adapter: downloads and updates go through Orbit's download
//! queue (SteamCMD or the game container's Steam client); uninstall deletes
//! only folders Orbit manages.
use crate::modules::storage::structs::adapters::SteamInstaller;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::models::GamePlatform;
use crate::modules::clients::adapters::steam::common::install::valid_app_id;
use crate::modules::clients::adapters::steam::windows as steam_windows;
use crate::modules::library::adapters::steam::catalog as steam_catalog;
use crate::modules::storage::adapters::steam::repair::{self, RepairStart};
use crate::modules::storage::adapters::steam::uninstall;
use crate::modules::storage::ports::game_installer::GameInstaller;
use crate::modules::storage::structs::ports::UninstallReport;
use crate::modules::storage::structs::ports::UpdateStart;
use crate::modules::storage::use_cases::locations as install_locations;
use crate::modules::storage::use_cases::queue::{self as download_queue, QueuedDownload};
use crate::utils::paths::app_data_dir;
use crate::AppState;

const STOP_WAIT: Duration = Duration::from_secs(15);

/// The queue row for an owned title: its catalog name (a placeholder name
/// falls back to the app id) and Steam CDN cover.
fn queue_item(
    repo: &crate::database::GameRepository,
    app_id: &str,
    repair: bool,
    platform: Option<GamePlatform>,
    compress: bool,
) -> Result<QueuedDownload, String> {
    let title = crate::modules::library::adapters::steam::windows_library::stored_entries(repo)?
        .into_iter()
        .find(|entry| entry.app_id == app_id)
        .map(|entry| entry.title)
        .filter(|title| !steam_catalog::is_placeholder_title(title, app_id))
        .unwrap_or_else(|| format!("Steam {app_id}"));
    Ok(QueuedDownload {
        cover_url: Some(steam_catalog::cover_url(app_id)),
        app_id: app_id.to_string(),
        title,
        paused: false,
        repair,
        compress,
        kind: download_queue::QueueTaskKind::Download,
        target_root: None,
        steam_app_id: None,
        platform,
    })
}

impl GameInstaller for SteamInstaller {
    fn download(
        &self,
        app: &AppHandle,
        app_id: &str,
        location: Option<&str>,
        platform: Option<GamePlatform>,
        compress: bool,
    ) -> Result<(), String> {
        let state = app.state::<AppState>();
        let app_id = app_id.to_string();
        let location = location.map(str::to_string);
        let app = app.clone();

        if !valid_app_id(&app_id) {
            return Err("Steam app id must be a number".into());
        }
        let native = crate::modules::storage::adapters::steam::mac_download::resolve_native(
            &state.repo,
            &app_id,
            platform,
        )?;
        let resolved_platform = if native {
            GamePlatform::Macos
        } else {
            GamePlatform::Windows
        };
        if !native && !download_queue::is_queued(&app_id) {
            install_locations::choose_for_download(&state.repo, &app_id, location.as_deref())?;
        }
        download_queue::enqueue(
            &app,
            queue_item(
                &state.repo,
                &app_id,
                false,
                Some(resolved_platform),
                compress,
            )?,
        )
    }

    fn update(
        &self,
        app: &AppHandle,
        app_id: &str,
        platform: Option<GamePlatform>,
    ) -> Result<UpdateStart, String> {
        let state = app.state::<AppState>();
        let app_id = app_id.to_string();
        let app = app.clone();

        if download_queue::is_queued(&app_id) {
            return Err("This game is already in the download queue.".into());
        }
        if state.sessions.get_active().is_some() || state.sessions.is_launching() {
            return Err("Close your game first, then repair it.".into());
        }
        match repair::request(&state.repo, &app_id, platform)? {
            RepairStart::InSteam => Ok(UpdateStart::InClient),
            RepairStart::Queued(resolved_platform) => {
                download_queue::enqueue(
                    &app,
                    queue_item(&state.repo, &app_id, true, Some(resolved_platform), false)?,
                )?;
                Ok(UpdateStart::Queued)
            }
        }
    }

    fn uninstall(
        &self,
        app: &AppHandle,
        app_id: &str,
        delete_prefix: bool,
    ) -> Result<UninstallReport, String> {
        let app_id = app_id.to_string();
        let app = app.clone();

        stop_download(&app, &app_id)?;
        let state = app.state::<AppState>();
        let session = crate::modules::auth::adapters::steam::account::session_dir(&app_data_dir());
        let mut plan = uninstall::removal_plan(
            &crate::modules::compatibility::adapters::wine::root(),
            &session,
            &app_id,
            delete_prefix,
        )?;
        let mut libraries = steam_windows::windows_library_paths(&state.repo);
        // Games the game container's own Steam client downloaded, on This
        // Mac or in the install location the person picked.
        if let Ok((_, steamapps)) =
            crate::modules::storage::adapters::steam::client_download::container_paths(&app_id)
        {
            libraries.push(steamapps.join("common").to_string_lossy().into_owned());
        }
        if let Ok(steamapps) =
            crate::modules::storage::adapters::steam::client_download::game_steamapps(&app_id)
        {
            libraries.push(steamapps.join("common").to_string_lossy().into_owned());
        }
        uninstall::add_library_installs(&mut plan, &libraries, &session, &app_id);
        if let Ok(entries) = crate::modules::library::use_cases::listing::entries(&state) {
            uninstall::add_entry_installs(&mut plan, &entries, &session, &app_id);
        }
        if !plan.finds_game_files() {
            return Err("Orbit could not find this game's files to uninstall.".into());
        }
        let report = uninstall::execute(&plan)?;
        uninstall::forget_installs(&state.repo, &plan)?;
        crate::modules::storage::use_cases::locations::forget_app(&state.repo, &app_id)?;
        download_queue::forget_download_size(&state.repo, &app_id);
        crate::modules::storage::use_cases::disk::invalidate();
        crate::modules::storage::use_cases::roots::forget_measurements();
        let _ = app.emit("steam-library-updated", ());
        Ok(report)
    }
}

/// A queued or running download for the title is cancelled first, so
/// SteamCMD is not writing into the folder being deleted.
fn stop_download(app: &AppHandle, app_id: &str) -> Result<(), String> {
    if !download_queue::is_queued(app_id) {
        return Ok(());
    }
    download_queue::remove(app, app_id);
    let started = Instant::now();
    while download_queue::is_queued(app_id) {
        if started.elapsed() > STOP_WAIT {
            return Err("The download is still stopping. Try again in a moment.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
