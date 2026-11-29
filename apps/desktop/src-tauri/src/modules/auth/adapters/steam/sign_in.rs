//! Capturing and restoring the Steam for Windows sign-in.
use crate::database::GameRepository;
use crate::modules::auth::adapters::steam::account::*;
use crate::modules::clients::adapters::steam::common::account::most_recent_account;
use crate::modules::clients::adapters::steam::common::install::valid_app_id;
use crate::modules::clients::adapters::steam::windows::*;
use crate::modules::library::adapters::steam::catalog::SteamCatalogEntry;
use crate::modules::library::adapters::steam::windows_library::*;
use crate::utils::paths::app_data_dir;
use parking_lot::Mutex;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Keeps a login that the Windows Steam files already saved. A new sign-in uses
/// the in-app QR modal and does not open a Steam window.
pub fn connect(repo: &GameRepository) -> Result<SteamWindowsStatus, String> {
    let Some(existing) = read_support_account() else {
        return Err("Sign in with the QR code.".into());
    };
    save_account(repo, &existing.name)?;
    refresh_library(repo)?;
    status(repo)
}

/// Saves a login that Steam already wrote. A web cookie is not required. The
/// Steam window is closed once that login is stored.
pub fn capture_login(
    repo: &GameRepository,
) -> Result<(Option<SteamWindowsStatus>, Option<String>), String> {
    if !adopt_existing_client_login(repo)? {
        return Ok((None, None));
    }
    let library_error = if wine_steam_root().join("config/loginusers.vdf").is_file() {
        refresh_owned_ids(repo).err()
    } else {
        None
    };
    Ok((Some(status(repo)?), library_error))
}

/// Store a refresh token that is already on disk and stop the Wine process
/// that was only open to keep that login. Returns false when no client login
/// exists yet.
pub(crate) fn adopt_existing_client_login(repo: &GameRepository) -> Result<bool, String> {
    let session = session_dir(&app_data_dir());
    if !crate::modules::clients::adapters::steam::native::session::needs_capture(
        &steam_prefix(),
        &session,
    ) {
        let saved = crate::modules::clients::adapters::steam::native::session::has_saved(&session);
        if let Some(account) = account_to_restore(
            stored_account(repo)?,
            saved,
            account_name_in(&steam_prefix()),
        ) {
            save_account(repo, &account)?;
            // The library could not refresh without an account; fill it now.
            let _ = refresh_owned_ids(repo);
        }
        return Ok(saved);
    }
    if !capture_client_session()? {
        return Ok(false);
    }
    let Some(account) = account_name_in(&steam_prefix()) else {
        return Ok(true);
    };
    if stored_account(repo)?.is_some_and(|name| name != account) {
        save_library(repo, &[])?;
    }
    save_account(repo, &account)?;
    Ok(true)
}

/// The account to record when a client session is saved but no account is:
/// after Disconnect and a new sign-in, the session was kept while the account
/// stayed empty, so library refreshes failed and the catalog stopped growing.
pub(crate) fn account_to_restore(
    stored: Option<String>,
    session_saved: bool,
    signed_in: Option<String>,
) -> Option<String> {
    (stored.is_none() && session_saved)
        .then_some(signed_in)
        .flatten()
}

/// A `local.vdf` whose token could not be unwrapped, so status polls do not
/// start Wine again until Steam saves a different login.
pub(crate) static FAILED_UNWRAP: Mutex<Option<(u64, std::time::SystemTime)>> = Mutex::new(None);

/// Save the client token from the Settings sign-in so game containers can log
/// on with it, then stop that sign-in's Steam. Only the sign-in prefix is read:
/// game containers hold tokens Orbit wrote. Returns whether a client session
/// is saved.
pub(crate) fn capture_client_session() -> Result<bool, String> {
    let session = session_dir(&app_data_dir());
    let prefix = steam_prefix();
    if !crate::modules::clients::adapters::steam::native::session::needs_capture(&prefix, &session)
    {
        return Ok(crate::modules::clients::adapters::steam::native::session::has_saved(&session));
    }
    let wine = steam_wine_binary();
    let stamp = local_vdf_stamp(&prefix);
    crate::modules::clients::adapters::steam::native::session::capture_from_client(
        &prefix,
        &session,
        |account| {
            let wine = wine.as_deref()?;
            if stamp.is_some() && *FAILED_UNWRAP.lock() == stamp {
                return None;
            }
            let token =
                crate::modules::clients::adapters::steam::native::agent_host::unwrap_saved_token(
                    wine, &prefix, account,
                );
            if token.is_none() {
                *FAILED_UNWRAP.lock() = stamp;
            }
            token
        },
    )?;
    if !crate::modules::clients::adapters::steam::native::session::has_saved(&session) {
        return Ok(false);
    }
    crate::modules::clients::adapters::steam::common::account::enable_saved_login(
        &crate::modules::compatibility::adapters::wine::containers::steam::steam_root(&prefix)
            .join("config/loginusers.vdf"),
    );
    if let Some(wine) = wine {
        stop_steam_runtime(&wine, &prefix);
    }
    Ok(true)
}

pub(crate) fn local_vdf_stamp(prefix: &Path) -> Option<(u64, std::time::SystemTime)> {
    let stamp = |path: &Path| {
        let meta = fs::symlink_metadata(path).ok()?;
        (!meta.file_type().is_symlink() && meta.is_file())
            .then(|| Some((meta.len(), meta.modified().ok()?)))
            .flatten()
    };
    if let Some(active) =
        crate::modules::clients::adapters::steam::native::agent_host::profile_user(prefix)
    {
        let active_path = prefix
            .join("drive_c/users")
            .join(active)
            .join("AppData/Local/Steam/local.vdf");
        if let Some(found) = stamp(&active_path) {
            return Some(found);
        }
    }
    let users = fs::read_dir(prefix.join("drive_c/users")).ok()?;
    let mut names: Vec<PathBuf> = users
        .flatten()
        .take(16)
        .filter(|entry| entry.file_name() != "Public")
        .map(|entry| entry.path())
        .collect();
    names.sort();
    names
        .into_iter()
        .find_map(|dir| stamp(&dir.join("AppData/Local/Steam/local.vdf")))
}

pub(crate) fn saved_client_waiting() -> bool {
    crate::modules::clients::adapters::steam::native::session::client_login_ready(&steam_prefix())
}

pub(crate) fn account_name_in(prefix: &Path) -> Option<String> {
    let path = crate::modules::compatibility::adapters::wine::containers::steam::steam_root(prefix)
        .join("config/loginusers.vdf");
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > 8 * 1024 * 1024 {
        return None;
    }
    most_recent_account(&text).map(|account| account.name)
}

/// Saves the account confirmed by a QR login and the owned catalog fetched with it.
pub fn complete_qr_sign_in(
    repo: &GameRepository,
    name: &str,
    games: &[SteamCatalogEntry],
) -> Result<SteamWindowsStatus, String> {
    if !crate::modules::clients::adapters::steam::common::account::valid_account_name(name) {
        return Err("Steam did not return an account name".into());
    }
    save_account(repo, name)?;
    let entries: Vec<SteamCatalogEntry> = games
        .iter()
        .filter(|game| valid_app_id(&game.app_id))
        .take(2_000)
        .cloned()
        .collect();
    save_library(repo, &entries)?;
    status(repo)
}
