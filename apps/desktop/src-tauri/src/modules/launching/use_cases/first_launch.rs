//! First launch of a Windows game: container → compatibility → Steam files →
//! saved login → cloud folder → start. steam-windows is a seed, never a wipe.
//! The container client logs on afterwards, in `container_steam`.
use anyhow::{Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
};

use crate::modules::clients::adapters::steam::native as steam_native;
use crate::modules::compatibility::adapters::wine::containers::{
    self, layout::prefix_ready, Container,
};
use crate::modules::compatibility::adapters::wine::{
    detection::WineInstallation, settings::GraphicsBackend,
};

#[derive(Debug, Clone)]
pub struct FirstLaunchRequest {
    pub game_id: String,
    pub app_id: Option<String>,
    pub wine: WineInstallation,
    pub steam_source: Option<PathBuf>,
    pub graphics: GraphicsBackend,
    pub selections: std::collections::BTreeMap<String, String>,
}

pub struct PreparedContainer {
    pub container: Container,
}

pub fn prepare(
    runtimes_root: &Path,
    request: &FirstLaunchRequest,
    cancel: &AtomicBool,
    log: &Arc<Mutex<fs::File>>,
    progress: &mut impl FnMut(&str),
) -> Result<PreparedContainer> {
    progress("container");
    let steam_source = request
        .steam_source
        .as_deref()
        .filter(|path| prefix_ready(path));
    // Clone from the slim per-Wine base prefix rather than steam-windows/prefix
    // so per-game containers never inherit Steam caches, CEF, or other games.
    let container = containers::prepare_game(
        runtimes_root,
        &request.game_id,
        &request.wine,
        None,
        cancel,
        log,
    )?;
    progress("compatibility");
    crate::modules::compatibility::use_cases::graphics::apply(
        &container.prefix,
        request.graphics,
        &request.selections,
    )?;
    if let Some(source) = steam_source {
        progress("steam");
        containers::steam::seed(source, &container.prefix)?;
    }
    if let (Some(app_id), Some(source)) = (request.app_id.as_deref(), steam_source) {
        progress("cloud");
        sync_cloud_dir(&container.prefix, source, app_id)?;
    }
    Ok(PreparedContainer { container })
}

/// Copies the game's Steam Cloud folder into the container once.
fn sync_cloud_dir(prefix: &Path, source: &Path, app_id: &str) -> Result<()> {
    let Ok(session) = steam_native::session::from_prefix(source) else {
        return Ok(());
    };
    let app_id = orbit_steam::parse_app_id(app_id).map_err(anyhow::Error::msg)?;
    let dest = steam_native::cloud::destination(prefix, &session.steam_id, app_id)
        .map_err(anyhow::Error::msg)?;
    let source_dir = steam_native::cloud::destination(source, &session.steam_id, app_id)
        .map_err(anyhow::Error::msg)?;
    if source_dir.is_dir() && !dest.exists() {
        containers::clone::clone_tree(&source_dir, &dest)
            .context("Steam Cloud saves could not be copied into the container")?;
    } else {
        fs::create_dir_all(&dest)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::compatibility::adapters::wine::process;

    #[test]
    fn first_launch_clones_slim_base_links_steam_and_creates_cloud_folder() {
        let root = std::env::temp_dir().join(format!("orbit-first-{}", uuid::Uuid::new_v4()));
        let runtimes = root.join("runtimes");
        let runtime = WineInstallation {
            path: "/wine/bin/wine".into(),
            server_path: "/wine/bin/wineserver".into(),
            version: "wine-10.0".into(),
        };
        let base_prefix = containers::layout::directory(
            &containers::root_in(&runtimes),
            "bases",
            &containers::layout::wine_key(&runtime),
        )
        .unwrap()
        .join("prefix");
        fs::create_dir_all(base_prefix.join("drive_c/windows")).unwrap();
        fs::write(base_prefix.join("system.reg"), b"base-reg").unwrap();

        let steam = root.join("steam-windows/prefix");
        let steam_root = steam.join("drive_c/Program Files (x86)/Steam");
        fs::create_dir_all(steam_root.join("config")).unwrap();
        fs::create_dir_all(steam_root.join("htmlcache")).unwrap();
        fs::write(steam.join("system.reg"), b"steam-reg").unwrap();
        fs::write(steam_root.join("steam.exe"), b"MZ").unwrap();
        fs::write(steam_root.join("htmlcache/big.cache"), vec![1u8; 4096]).unwrap();
        fs::write(
            steam_root.join("config/loginusers.vdf"),
            r#"
"users"
{
	"76561198000000000"
	{
		"AccountName"		"orbit_user"
		"MostRecent"		"1"
	}
}
"#,
        )
        .unwrap();
        let log = process::log_file(&root.join("latest.log")).unwrap();
        let mut steps = Vec::new();
        let prepared = prepare(
            &runtimes,
            &FirstLaunchRequest {
                game_id: "game-1".into(),
                app_id: Some("480".into()),
                wine: runtime,
                steam_source: Some(steam.clone()),
                graphics: GraphicsBackend::Wine,
                selections: Default::default(),
            },
            &AtomicBool::new(false),
            &log,
            &mut |step| steps.push(step.to_string()),
        )
        .unwrap();
        assert_eq!(
            fs::read(prepared.container.prefix.join("system.reg")).unwrap(),
            b"base-reg",
            "container clones from the slim base prefix, not steam-windows"
        );
        let container_steam = containers::steam::steam_root(&prepared.container.prefix);
        assert!(container_steam.join("steam.exe").is_file());
        #[cfg(unix)]
        assert!(container_steam
            .join("steam.exe")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(
            !container_steam.join("htmlcache/big.cache").exists(),
            "Steam caches are never copied into per-game containers"
        );
        assert!(steam_root.join("steam.exe").is_file());
        let session = steam_native::session::from_prefix(&steam).unwrap();
        assert!(steam_native::cloud::destination(
            &prepared.container.prefix,
            &session.steam_id,
            480
        )
        .unwrap()
        .is_dir());
        assert!(steps.contains(&"container".to_string()));
        assert!(steps.contains(&"steam".to_string()));
        assert!(steps.contains(&"cloud".to_string()));
        let _ = fs::remove_dir_all(root);
    }
}
