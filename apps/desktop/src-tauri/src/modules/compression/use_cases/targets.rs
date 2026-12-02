//! Which folders compression may touch: installed Steam games, in a
//! `steamapps/common` library or an Orbit container's `install/`. Never
//! `steam-windows`, Orbit's data, or a folder a non-Steam game points at.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::modules::library::use_cases::listing::merge::LibraryEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub app_id: Option<String>,
    /// Library game ids of this install, to match a running session.
    pub game_ids: Vec<String>,
    pub title: String,
    pub root: PathBuf,
}

/// The game folder for a launch path when compression may touch it.
pub fn root_for(path: &str) -> Option<PathBuf> {
    if !crate::modules::library::use_cases::listing::merge::is_uninstallable(Some(path)) {
        return None;
    }
    let root = crate::modules::storage::use_cases::roots::lexical_root(Path::new(path))?;
    let named = root
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("common") || name.to_ascii_lowercase().starts_with("steam-")
        });
    named.then_some(root)
}

/// One target per installed game folder, deduplicated by real path. O(e · i).
pub fn all(entries: &[LibraryEntry]) -> Vec<Target> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for entry in entries {
        for install in entry.installations.iter().filter(|item| item.available) {
            let Some(root) = install.path.as_deref().and_then(root_for) else {
                continue;
            };
            let Ok(real) = root.canonicalize() else {
                continue;
            };
            if !seen.insert(real.clone()) {
                continue;
            }
            found.push(Target {
                app_id: entry.steam_app_id.clone(),
                game_ids: vec![entry.id.clone(), install.game_id.clone()],
                title: entry.game.title.clone(),
                root: real,
            });
        }
    }
    found
}

/// The installed folders of one Steam title.
pub fn for_app(entries: &[LibraryEntry], app_id: &str) -> Vec<PathBuf> {
    all(entries)
        .into_iter()
        .filter(|target| target.app_id.as_deref() == Some(app_id))
        .map(|target| target.root)
        .collect()
}

/// Resolves an installed game folder from either its root path or an executable
/// path inside that folder, rejecting parent traversal and non-game paths.
pub fn resolve_target(entries: &[LibraryEntry], path: &str) -> Option<Target> {
    let raw = Path::new(path);
    if !raw.is_absolute()
        || raw
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return None;
    }
    let candidate = root_for(path)
        .and_then(|root| root.canonicalize().ok())
        .or_else(|| raw.canonicalize().ok())?;
    all(entries)
        .into_iter()
        .find(|target| target.root == candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_steam_game_folders_are_targets() {
        assert_eq!(
            root_for("/Users/me/Orbit/Orbit Games/steamapps/common/God of War Ragnarök/GoWR.exe"),
            Some(PathBuf::from(
                "/Users/me/Orbit/Orbit Games/steamapps/common/God of War Ragnarök"
            ))
        );
        assert_eq!(
            root_for("/Users/me/Library/Application Support/Steam/steamapps/common/Game/Game.app/Contents/MacOS/Game"),
            Some(PathBuf::from("/Users/me/Library/Application Support/Steam/steamapps/common/Game"))
        );
        assert_eq!(
            root_for("/Volumes/HDD/SteamLibrary/SteamApps/Common/Resident Evil/re9.exe"),
            Some(PathBuf::from(
                "/Volumes/HDD/SteamLibrary/SteamApps/Common/Resident Evil"
            )),
            "exFAT / case-insensitive SteamApps/Common paths stay compressible"
        );
        assert_eq!(
            root_for("/Users/me/Library/Application Support/Orbit/steam-windows/prefix/drive_c/Program Files (x86)/Steam/steamapps/common/Game/game.exe"),
            None,
            "steam-windows is never touched"
        );
        assert_eq!(
            root_for("/Applications/Some Game.app/Contents/MacOS/game"),
            None
        );
        assert_eq!(root_for("/Users/me/Games/game.exe"), None);
    }

    #[test]
    fn resolve_target_matches_root_or_exe_and_rejects_traversal() {
        use crate::models::{Game, GamePlatform, GameProvider, LaunchConfiguration};
        use crate::modules::library::use_cases::listing::merge::Installation;
        let dir = std::env::temp_dir().join(format!("orbit-targets-{}", uuid::Uuid::new_v4()));
        let game_root = dir.join("SteamLibrary/steamapps/common/Resident Evil");
        let exe = game_root.join("re9.exe");
        std::fs::create_dir_all(&game_root).unwrap();
        std::fs::write(&exe, b"MZ").unwrap();

        let entry = LibraryEntry {
            id: "steam:3764200".into(),
            game: Game {
                id: "steam:3764200".into(),
                title: "Resident Evil".into(),
                sort_title: "resident evil".into(),
                description: None,
                provider: GameProvider::Steam,
                platform: GamePlatform::Windows,
                source_id: Some("3764200".into()),
                launch_config: LaunchConfiguration::Steam {
                    app_id: "3764200".into(),
                },
                artwork: Default::default(),
                favorite: false,
                hidden: false,
                date_added: String::new(),
                last_played_at: None,
                total_playtime_seconds: 0,
                install_size_bytes: None,
                achievements: vec![],
            },
            steam_app_id: Some("3764200".into()),
            owned: true,
            installations: vec![Installation {
                id: "inst-1".into(),
                game_id: "steam:3764200".into(),
                platform: GamePlatform::Windows,
                path: Some(exe.to_string_lossy().into_owned()),
                available: true,
                launch_type: "steam".into(),
                size_bytes: None,
                download_size_bytes: None,
            }],
            preferred_installation_id: Some("inst-1".into()),
            run_info: None,
            has_mac_build: false,
            mac_install_size_bytes: None,
            windows_install_size_bytes: None,
        };
        let entries = [entry];
        let expected = game_root.canonicalize().unwrap();
        assert_eq!(
            resolve_target(&entries, game_root.to_str().unwrap()).map(|t| t.root),
            Some(expected.clone())
        );
        assert_eq!(
            resolve_target(&entries, exe.to_str().unwrap()).map(|t| t.root),
            Some(expected)
        );
        assert_eq!(
            resolve_target(
                &entries,
                &format!("{}/../common/Resident Evil", game_root.display())
            ),
            None
        );
        assert_eq!(resolve_target(&entries, "/etc/hosts"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
