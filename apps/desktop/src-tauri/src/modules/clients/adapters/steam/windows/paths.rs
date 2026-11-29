//! Where Steam for Windows, its Wine and its game installs live.
use super::*;

pub(crate) fn steam_prefix() -> PathBuf {
    session_dir(&app_data_dir()).join("prefix")
}

pub(crate) fn wine_steam_root() -> PathBuf {
    wine_steam_root_in(&steam_prefix())
}

pub(crate) fn steam_exe() -> PathBuf {
    wine_steam_root().join("steam.exe")
}

pub(crate) fn steam_support_dir() -> Option<PathBuf> {
    let path = wine_steam_root();
    path.is_dir().then_some(path)
}

/// Steam library `common` folders Orbit plays Windows games from.
pub fn windows_library_paths(repo: &GameRepository) -> Vec<String> {
    play_library_paths(repo)
}

pub(crate) fn play_library_paths(repo: &GameRepository) -> Vec<String> {
    let extra = preferences(repo)
        .map(|prefs| prefs.additional_library_paths)
        .unwrap_or_default();
    play_library_paths_from(&extra)
}

pub(crate) fn play_library_paths_from(extra: &[String]) -> Vec<String> {
    let merged = crate::modules::storage::use_cases::locations::merge_library_paths(extra);
    crate::modules::clients::adapters::steam::native::installed::library_paths(
        dirs::home_dir().as_deref(),
        crate::modules::clients::adapters::steam::common::paths::detect_steam_root().as_deref(),
        &merged,
    )
}

pub fn installed_app_ids(
    entries: &[SteamCatalogEntry],
    paths: &[String],
) -> std::collections::HashSet<String> {
    let libraries = play_library_paths_from(paths);
    let mut ids = crate::modules::clients::adapters::steam::native::installed::discover(
        &libraries,
        &crate::modules::compatibility::adapters::wine::containers::root_in(
            &crate::modules::compatibility::adapters::wine::root(),
        )
        .join("games"),
        &session_dir(&app_data_dir()).join("games"),
    );
    for entry in entries {
        if orbit_installed(&entry.app_id) {
            ids.insert(entry.app_id.clone());
        }
    }
    // A library can lose an app's manifest while the game folder stays; Steam's
    // appinfo cache still names that folder.
    let missing: Vec<String> = entries
        .iter()
        .filter(|entry| !ids.contains(&entry.app_id))
        .map(|entry| entry.app_id.clone())
        .collect();
    for (app_id, installdir) in
        crate::modules::clients::adapters::steam::native::installed::install_dirs(
            &wine_steam_root(),
            &missing,
        )
    {
        if crate::modules::clients::adapters::steam::native::installed::executable_by_installdir(
            &installdir,
            &libraries,
        )
        .is_some()
        {
            ids.insert(app_id);
        }
    }
    ids
}

/// The Wine a Steam title plays with. A CrossOver-class Orbit Wine (MSync and
/// D3DMetal hooks) wins, the build chosen in Settings first; the sign-in Wine
/// lacks both and runs games slowly.
pub(crate) fn play_wine_binary(repo: &GameRepository) -> Option<PathBuf> {
    runtimes::orbit_wine_selection::play_loader(repo, &runtimes::root())
        .or_else(steam_wine_binary)
        .or_else(|| wine_executable(repo))
}

/// The manifest the game container's own Steam keeps for this app.
pub(crate) fn container_manifest(app_id: &str) -> Option<PathBuf> {
    let id =
        crate::modules::clients::adapters::steam::native::downloads::container_id(app_id).ok()?;
    let prefix = crate::modules::compatibility::adapters::wine::containers::root_in(
        &crate::modules::compatibility::adapters::wine::root(),
    )
    .join("games")
    .join(id)
    .join("prefix");
    Some(
        crate::modules::compatibility::adapters::wine::containers::steam::steam_root(&prefix)
            .join(format!("steamapps/appmanifest_{app_id}.acf")),
    )
}

pub(crate) fn orbit_install_dirs(app_id: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    // Installed by the game container's own Steam client.
    if let Some(dir) =
        crate::modules::storage::adapters::steam::client_download::client_install_dir(app_id)
    {
        dirs.push(dir);
    }
    if let Ok(dir) = crate::modules::clients::adapters::steam::native::downloads::install_dir(
        &crate::modules::compatibility::adapters::wine::root(),
        app_id,
    ) {
        dirs.push(dir);
    }
    if let Ok(dir) = install_dir(&session_dir(&app_data_dir()), app_id) {
        dirs.push(dir);
    }
    dirs
}

pub(crate) fn orbit_installed(app_id: &str) -> bool {
    orbit_install_dirs(app_id).iter().any(|dir| {
        dir.join(format!("steamapps/appmanifest_{app_id}.acf"))
            .is_file()
            || find_game_executable(dir).is_some()
    })
}

/// Prefixes whose Steam only signs in or syncs the library, never a game.
pub(crate) fn helper_prefixes() -> [PathBuf; 2] {
    [
        steam_prefix(),
        crate::modules::library::adapters::steam::catalog::background_sync::sync_prefix(
            &runtimes::root(),
        ),
    ]
}

pub(crate) fn is_helper_prefix(prefix: &Path, helpers: &[PathBuf]) -> bool {
    helpers.iter().any(|helper| helper == prefix)
}

pub(crate) fn steam_wine_root() -> PathBuf {
    session_dir(&app_data_dir()).join("wine-11.21")
}

pub(crate) fn steam_wine_binary() -> Option<PathBuf> {
    find_wine_binary(&steam_wine_root())
}

pub(crate) fn wine_steam_root_in(prefix: &Path) -> PathBuf {
    prefix.join("drive_c/Program Files (x86)/Steam")
}

pub(crate) fn steam_exe_in(prefix: &Path) -> PathBuf {
    wine_steam_root_in(prefix).join("steam.exe")
}

pub(crate) fn steam_webhelper_in(prefix: &Path) -> Option<PathBuf> {
    crate::modules::clients::adapters::steam::windows::browser::helper_exe(&wine_steam_root_in(
        prefix,
    ))
}

pub(crate) fn find_wine_binary(root: &Path) -> Option<PathBuf> {
    let mut seen = 0usize;
    for entry in walkdir::WalkDir::new(root)
        .max_depth(8)
        .into_iter()
        .filter_map(Result::ok)
    {
        seen += 1;
        if seen > 800 {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if entry.file_name() != "wine" {
            continue;
        }
        let server = entry.path().parent()?.join("wineserver");
        if server.is_file() {
            return Some(entry.into_path());
        }
    }
    None
}

pub(crate) fn wine_executable(repo: &GameRepository) -> Option<PathBuf> {
    let actives =
        crate::modules::compatibility::use_cases::components::selections::load(repo).ok()?;
    let path = PathBuf::from(
        crate::modules::compatibility::use_cases::components::selections::active_wine_path(
            &runtimes::root(),
            &actives,
        )?,
    );
    if path
        .file_name()
        .is_some_and(|name| name == "wine" || name == "wine64")
    {
        return Some(path);
    }
    let mut seen = 0usize;
    for entry in walkdir::WalkDir::new(&path)
        .max_depth(8)
        .into_iter()
        .filter_map(Result::ok)
    {
        seen += 1;
        if seen > 500 {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if name != "wine" && name != "wine64" {
            continue;
        }
        let sibling = entry.path().parent()?.join("wineserver");
        if sibling.is_file() {
            return Some(entry.into_path());
        }
    }
    None
}
