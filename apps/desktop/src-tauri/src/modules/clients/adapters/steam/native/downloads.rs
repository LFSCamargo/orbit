//! Where a Steam game's files live: its per-game container, never the shared
//! steam-windows prefix.
use std::path::{Path, PathBuf};

use crate::modules::clients::adapters::steam::common::install as steam_download;

pub fn container_id(app_id: &str) -> Result<String, String> {
    if !steam_download::valid_app_id(app_id) {
        return Err("Steam app id must be a number".into());
    }
    Ok(format!("steam-{app_id}"))
}

pub fn install_dir(runtimes_root: &Path, app_id: &str) -> Result<PathBuf, String> {
    let id = container_id(app_id)?;
    crate::modules::compatibility::adapters::wine::containers::layout::validate_id(&id)
        .map_err(|err| format!("{err:#}"))?;
    let install = crate::modules::compatibility::adapters::wine::containers::root_in(runtimes_root)
        .join("games")
        .join(id)
        .join("install");
    if install
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("Install directory escapes the game container".into());
    }
    Ok(install)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_downloads_land_in_the_per_game_container() {
        let root = std::env::temp_dir().join(format!("orbit-ct-dl-{}", uuid::Uuid::new_v4()));
        let dest = install_dir(&root, "883710").unwrap();
        assert_eq!(container_id("883710").unwrap(), "steam-883710");
        assert!(dest.ends_with("games/steam-883710/install"));
        assert!(!dest
            .to_string_lossy()
            .contains("steam-windows/games/883710"));
        assert!(install_dir(&root, "re2").is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
