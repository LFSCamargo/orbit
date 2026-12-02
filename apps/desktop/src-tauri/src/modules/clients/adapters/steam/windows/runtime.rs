//! The Wine that runs Steam for Windows, and the commands that start it.
use super::*;

pub(crate) fn steam_runtime_command(wine: &Path, prefix: &Path) -> Command {
    let mut command = Command::new(wine);
    command.env_clear();
    for key in ["HOME", "USER", "TMPDIR", "LOGNAME"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut path = wine
        .parent()
        .map(|bin| bin.as_os_str().to_owned())
        .unwrap_or_default();
    path.push(":/usr/bin:/bin:/usr/sbin:/sbin");
    command
        .env("PATH", path)
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .env("WINEPREFIX", prefix)
        .env("WINEDEBUG", "-all")
        .envs(runtimes::wine_capabilities::container_sync_env(wine))
        .envs(runtimes::process::bundled_gstreamer_env(wine));
    if is_helper_prefix(prefix, &helper_prefixes()) {
        command.env(
            "WINEDLLOVERRIDES",
            runtimes::controllers::NO_CONTROLLERS_DLL,
        );
    } else {
        // Games Steam starts inherit these.
        command
            .envs(runtimes::controllers::container_controller_env())
            .envs(runtimes::audio::container_audio_env());
    }
    command
}

/// The one entry for every Windows Steam client Orbit starts (container
/// clients, the setup installer, the updater, `-shutdown`, background sync):
/// Steam runs without a Dock icon, app menu, Cmd-Tab entry or menu bar icon
/// (`runtimes::hidden_client`). Never for the game or the sign-in window,
/// which has to show its QR code. Steam for Mac has its own entry,
/// `steam_mac_client`.
pub(crate) fn hidden_steam_command(wine: &Path, prefix: &Path) -> Command {
    let mut command = steam_runtime_command(wine, prefix);
    runtimes::hidden_client::apply(&mut command);
    command
}

pub(crate) fn ensure_steam_wine() -> Result<PathBuf, String> {
    if let Some(binary) = steam_wine_binary() {
        return Ok(binary);
    }
    let root = steam_wine_root();
    fs::create_dir_all(&root).map_err(|err| err.to_string())?;
    let archive = root.join("wine-devel-11.21-osx64.tar.xz");
    crate::utils::http::download_sha256(
        STEAM_WINE_URL,
        &archive,
        STEAM_WINE_SHA256,
        STEAM_WINE_LIMIT,
        Duration::from_secs(180),
        "The Steam runtime",
    )?;
    let status = Command::new("tar")
        .args(["-xJf"])
        .arg(&archive)
        .arg("-C")
        .arg(&root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "Could not unpack the Steam compatibility runtime".to_string())?;
    let _ = fs::remove_file(&archive);
    if !status.success() {
        return Err("Could not unpack the Steam compatibility runtime".into());
    }
    find_wine_binary(&root)
        .ok_or_else(|| "The Steam compatibility runtime did not contain wine".into())
}

pub(crate) fn prepare_client_sign_in() -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let wine = ensure_steam_wine()?;
    let prefix = prepare_steam_prefix(&wine)?;
    // The sign-in prefix only needs Valve's client long enough to save the
    // account. Play kills that Wine process and reuses the saved files.
    crate::modules::clients::adapters::steam::native::client_provision::provision_container(
        &crate::modules::compatibility::adapters::wine::root(),
        &prefix,
    )?;
    let steam = steam_exe_in(&prefix);
    if !steam.is_file() {
        return Err("Steam's sign-in window is not ready".into());
    }
    Ok((wine, prefix, steam))
}
