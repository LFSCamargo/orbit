//! The owned-games library of the signed-in Steam for Windows account.
use crate::database::GameRepository;
use crate::modules::auth::adapters::steam::account::*;
use crate::modules::clients::adapters::steam::common::account::{
    self as steam_account, most_recent_account, userdata_account_id,
};
use crate::modules::clients::adapters::steam::windows::*;
use crate::modules::library::adapters::steam::catalog::{self as steam_catalog, SteamCatalogEntry};
use crate::utils::paths::app_data_dir;
use std::fs;
use std::io::Read;
use std::path::Path;

pub fn library(repo: &GameRepository) -> Result<Vec<SteamOwnedGame>, String> {
    Ok(present(
        stored_entries(repo)?,
        &preferences(repo)?.additional_library_paths,
    ))
}

pub fn present(entries: Vec<SteamCatalogEntry>, paths: &[String]) -> Vec<SteamOwnedGame> {
    let library = install_index(paths);
    entries
        .into_iter()
        .filter_map(|entry| {
            let library_install = library.by_id.get(&entry.app_id);
            let installed = orbit_installed(&entry.app_id) || library_install.is_some();
            if !steam_catalog::is_game(&entry, installed) {
                return None;
            }
            let title = if steam_catalog::is_placeholder_title(&entry.title, &entry.app_id) {
                library_install
                    .map(|install| install.title.clone())
                    .unwrap_or(entry.title)
            } else {
                entry.title
            };
            Some(SteamOwnedGame {
                installed,
                cover_url: entry
                    .cover_url
                    .filter(|url| url.starts_with("https://"))
                    .unwrap_or_else(|| steam_catalog::cover_url(&entry.app_id)),
                hero_url: entry
                    .hero_url
                    .filter(|url| url.starts_with("https://"))
                    .unwrap_or_else(|| steam_catalog::hero_url(&entry.app_id)),
                description: entry.description,
                title,
                app_id: entry.app_id,
            })
        })
        .collect()
}

pub fn stored_entries(repo: &GameRepository) -> Result<Vec<SteamCatalogEntry>, String> {
    Ok(steam_catalog::parse_stored_library(
        crate::modules::settings::use_cases::steam::LIBRARY.load(repo)?,
    ))
}

pub fn play_records() -> std::collections::HashMap<
    String,
    crate::modules::clients::adapters::steam::common::playtime::SteamPlayRecord,
> {
    let mut roots = Vec::new();
    if let Some(root) = crate::modules::clients::adapters::steam::common::paths::detect_steam_root()
    {
        roots.push(root);
    }
    if let Some(root) = steam_support_dir() {
        roots.push(root);
    }
    crate::modules::clients::adapters::steam::common::playtime::load_roots(&roots)
}

pub fn save_library(repo: &GameRepository, entries: &[SteamCatalogEntry]) -> Result<(), String> {
    crate::modules::settings::use_cases::steam::LIBRARY
        .save(repo, &steam_catalog::serialize_library(entries))
}

pub fn refresh_library(repo: &GameRepository) -> Result<Vec<SteamOwnedGame>, String> {
    refresh_owned_ids(repo)?;
    library(repo)
}

pub fn refresh_owned_ids(repo: &GameRepository) -> Result<(), String> {
    let account =
        stored_account(repo)?.ok_or("Sign in with Steam before refreshing the library")?;
    let recent = saved_account_identity(&account)?;
    let primary_root = steam_support_dir();
    let mac_root = crate::modules::clients::adapters::steam::common::paths::detect_steam_root();
    let containers_root = crate::modules::compatibility::adapters::wine::containers::root_in(
        &crate::modules::compatibility::adapters::wine::root(),
    );
    let roots = crate::modules::library::adapters::steam::catalog::local::matching_steam_roots(
        &recent,
        primary_root.as_deref(),
        mac_root.as_deref(),
        &containers_root,
    );
    let local = crate::modules::library::adapters::steam::catalog::local::discover(&recent, &roots);
    // The web cookie is DPAPI-wrapped by the sign-in prefix's own Wine, so only
    // that Wine can read it (never the Wine games play with). Skip spawning Wine
    // when the cookie database is already past its 24h JWT lifetime.
    let prefix = steam_prefix();
    let fetched = if crate::modules::auth::adapters::steam::web_session::has_fresh_cookies(&prefix)
    {
        steam_wine_binary().and_then(|wine| {
            crate::modules::auth::adapters::steam::web_session::web_token(
                &wine,
                &prefix,
                &recent.steam_id,
            )
            .ok()
            .and_then(|token| {
                crate::modules::auth::adapters::steam::qr::fetch_owned_games(token.expose()).ok()
            })
        })
    } else {
        None
    };
    let entries = steam_catalog::apply_owned_snapshot_with_local(
        &stored_entries(repo)?,
        &local.local_ids,
        &local.entries,
        fetched.as_deref(),
    );
    if entries.is_empty() {
        return Err(
            "Steam has not saved your owned games yet. Keep Steam signed in, then refresh the library."
                .into(),
        );
    }
    save_library(repo, &entries)
}

pub(crate) fn saved_account_identity(account: &str) -> Result<steam_account::SteamAccount, String> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    if let Some(support) = steam_support_dir() {
        let login_path = support.join("config/loginusers.vdf");
        if let Ok(metadata) = fs::symlink_metadata(&login_path) {
            if metadata.is_file() && !metadata.file_type().is_symlink() {
                if metadata.len() > LIMIT {
                    return Err("Steam login file was too large".into());
                }
                let mut login = String::new();
                fs::File::open(&login_path)
                    .map_err(|_| "Steam has not saved a local login yet")?
                    .take(LIMIT + 1)
                    .read_to_string(&mut login)
                    .map_err(|_| "Steam has not saved a local login yet")?;
                if login.len() as u64 > LIMIT {
                    return Err("Steam login file was too large".into());
                }
                let recent =
                    most_recent_account(&login).ok_or("Steam has not saved a local login yet")?;
                if !recent.name.eq_ignore_ascii_case(account) {
                    return Err("Steam is signed in as a different account. Sign in again.".into());
                }
                return Ok(recent);
            }
        }
    }
    if let Some(identity) =
        crate::modules::clients::adapters::steam::native::session::saved_identity(&session_dir(
            &app_data_dir(),
        ))
    {
        if identity.name.eq_ignore_ascii_case(account) {
            return Ok(identity);
        }
        return Err("Steam is signed in as a different account. Sign in again.".into());
    }
    Err("Sign in with Steam before refreshing the library".into())
}

/// Fill an empty owned catalog from the signed-in prefix without failing Library reads.
pub fn ensure_owned_snapshot(repo: &GameRepository) -> Result<(), String> {
    if stored_account(repo)?.is_none() || !stored_entries(repo)?.is_empty() {
        return Ok(());
    }
    let _ = snapshot_local_owned(repo);
    Ok(())
}

pub(crate) fn snapshot_local_owned(repo: &GameRepository) -> Result<(), String> {
    let account =
        stored_account(repo)?.ok_or("Sign in with Steam before refreshing the library")?;
    let Some(support) = steam_support_dir() else {
        return Ok(());
    };
    let Some(recent) = read_support_account() else {
        return Ok(());
    };
    if recent.name != account {
        return Ok(());
    }
    let local_ids = read_owned_ids(&support, &recent.steam_id)?;
    let entries = steam_catalog::apply_owned_snapshot(&stored_entries(repo)?, &local_ids, None);
    if entries.is_empty() {
        return Ok(());
    }
    save_library(repo, &entries)
}

pub(crate) fn read_support_account(
) -> Option<crate::modules::clients::adapters::steam::common::account::SteamAccount> {
    let path = steam_support_dir()?.join("config/loginusers.vdf");
    let content = fs::read_to_string(path).ok()?;
    most_recent_account(&content)
}

pub(crate) fn read_owned_ids(support: &Path, steam_id: &str) -> Result<Vec<String>, String> {
    let mut files = Vec::new();
    if let Some(account_id) = userdata_account_id(steam_id) {
        files.push(
            support
                .join("userdata")
                .join(account_id)
                .join("config/localconfig.vdf"),
        );
    }
    if let Ok(entries) = fs::read_dir(support.join("userdata")) {
        for entry in entries.flatten().take(4) {
            files.push(entry.path().join("config/localconfig.vdf"));
        }
    }
    for path in files {
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if metadata.len() > 8 * 1024 * 1024 {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let ids =
            crate::modules::clients::adapters::steam::common::account::local_library_ids(&content);
        if !ids.is_empty() {
            return Ok(ids);
        }
    }
    Ok(Vec::new())
}

pub(crate) fn install_index(
    paths: &[String],
) -> crate::modules::clients::adapters::steam::common::manifest::SteamInstallIndex {
    crate::modules::clients::adapters::steam::common::library_paths::index(paths)
}
