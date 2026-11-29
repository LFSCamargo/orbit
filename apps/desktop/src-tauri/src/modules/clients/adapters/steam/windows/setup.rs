//! Installing Valve's Steam for Windows into Orbit's shared Wine prefix.
use super::*;

pub fn install_windows_steam(app: &AppHandle, repo: &GameRepository) -> Result<(), String> {
    let _ = repo;
    match install_windows_steam_inner(app) {
        Ok(()) => {
            emit_steam_setup(
                app,
                json!({
                    "phase": "Ready",
                    "component": STEAM_SETUP_LABEL,
                    "message": "Ready"
                }),
                true,
                None,
            );
            Ok(())
        }
        Err(error) => {
            emit_steam_setup(
                app,
                json!({
                    "phase": "Installing",
                    "component": STEAM_SETUP_LABEL
                }),
                true,
                Some(&error),
            );
            Err(error)
        }
    }
}

pub(crate) fn install_windows_steam_inner(app: &AppHandle) -> Result<(), String> {
    emit_steam_setup(
        app,
        json!({
            "phase": "Installing",
            "component": STEAM_SETUP_LABEL
        }),
        false,
        None,
    );
    if steam_client_ready(&steam_prefix()) {
        return Ok(());
    }
    let wine = ensure_steam_wine()?;
    let prefix = prepare_steam_prefix(&wine)?;
    if steam_client_ready(&prefix) {
        return Ok(());
    }
    let mut setup_child = None;
    if !steam_already_installed(&prefix) {
        let setup = session_dir(&app_data_dir()).join("SteamSetup.exe");
        if !setup.is_file() {
            emit_steam_setup(
                app,
                json!({
                    "phase": "Downloading",
                    "component": STEAM_SETUP_LABEL,
                    "downloadedBytes": 0,
                    "totalBytes": 0
                }),
                false,
                None,
            );
            download_steam_setup(&setup)?;
        }
        emit_steam_setup(
            app,
            json!({
                "phase": "Installing",
                "component": STEAM_SETUP_LABEL
            }),
            false,
            None,
        );
        setup_child = Some(
            hidden_steam_command(&wine, &prefix)
                .arg(&setup)
                .arg("/S")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "Steam's Windows installer could not be opened".to_string())?,
        );
        if !wait_for_file(
            &steam_exe_in(&prefix),
            STEAM_SETUP_TIMEOUT,
            Duration::from_millis(500),
        ) {
            if let Some(mut child) = setup_child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            return Err(
                "Steam for Windows did not finish installing. Try again from Settings → Steam."
                    .into(),
            );
        }
    }
    emit_steam_setup(
        app,
        json!({
            "phase": "Installing",
            "component": STEAM_SETUP_LABEL
        }),
        false,
        None,
    );
    let mut updater = None;
    if !steam_client_ready(&prefix) {
        if setup_child.is_none() {
            stop_steam_wineserver(&wine, &prefix);
        }
        updater = Some(
            hidden_steam_command(&wine, &prefix)
                .arg(steam_exe_in(&prefix))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|_| "Steam could not start its Windows update".to_string())?,
        );
    }
    let ready = wait_for_steam_browser(app, &prefix, STEAM_CLIENT_TIMEOUT);
    if !ready {
        if let Some(mut child) = updater.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(mut child) = setup_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        return Err(
            "Steam did not finish installing its browser. Keep this Mac online and try signing in again."
                .into(),
        );
    }
    if let Some(mut child) = updater.take() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    if let Some(mut child) = setup_child.take() {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

pub(crate) fn steam_client_ready(prefix: &Path) -> bool {
    steam_exe_in(prefix).is_file() && steam_webhelper_in(prefix).is_some()
}

pub(crate) fn prefix_has_steam(prefix: &Path) -> bool {
    steam_exe_in(prefix).is_file()
        || wine_steam_root_in(prefix)
            .join("config/loginusers.vdf")
            .is_file()
}

pub(crate) fn steam_already_installed(prefix: &Path) -> bool {
    steam_exe_in(prefix).is_file()
}

pub(crate) fn should_reset_prefix(prefix: &Path) -> bool {
    prefix.exists() && !prefix_ready(prefix) && !prefix_has_steam(prefix)
}

pub(crate) fn wait_for_file(path: &Path, timeout: Duration, poll: Duration) -> bool {
    wait_for_file_until(path, timeout, poll, sign_in_cancelled)
}

pub(crate) fn wait_for_file_until(
    path: &Path,
    timeout: Duration,
    poll: Duration,
    cancelled: impl Fn() -> bool,
) -> bool {
    let started = Instant::now();
    loop {
        if cancelled() {
            return false;
        }
        if path.is_file() {
            return true;
        }
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return path.is_file();
        }
        std::thread::sleep(poll.min(timeout - elapsed));
    }
}

pub(crate) fn wait_for_steam_browser(app: &AppHandle, prefix: &Path, timeout: Duration) -> bool {
    let started = Instant::now();
    let poll = Duration::from_millis(500);
    loop {
        if steam_client_ready(prefix) || sign_in_cancelled() {
            return steam_client_ready(prefix);
        }
        emit_steam_setup(
            app,
            json!({
                "phase": "Downloading",
                "component": STEAM_SETUP_LABEL,
                "downloadedBytes": steam_package_bytes(prefix),
                "totalBytes": 0
            }),
            false,
            None,
        );
        let elapsed = started.elapsed();
        if elapsed >= timeout {
            return steam_client_ready(prefix);
        }
        std::thread::sleep(poll.min(timeout - elapsed));
    }
}

pub(crate) fn steam_package_bytes(prefix: &Path) -> u64 {
    let dir = wine_steam_root_in(prefix).join("package");
    let Ok(entries) = fs::read_dir(&dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
}

pub(crate) fn emit_steam_setup(
    app: &AppHandle,
    progress: serde_json::Value,
    done: bool,
    error: Option<&str>,
) {
    let mut payload = json!({
        "key": STEAM_SETUP_KEY,
        "label": STEAM_SETUP_LABEL,
        "done": done,
        "progress": progress,
    });
    if let Some(error) = error {
        payload["error"] = json!(error);
    }
    let _ = app.emit("steam-download-progress", payload);
}

pub(crate) fn prepare_steam_prefix(wine: &Path) -> Result<PathBuf, String> {
    let prefix = steam_prefix();
    if prefix_has_steam(&prefix) {
        return Ok(prefix);
    }
    if should_reset_prefix(&prefix) {
        stop_steam_wineserver(wine, &prefix);
        fs::remove_dir_all(&prefix).map_err(|err| err.to_string())?;
    }
    if prefix_ready(&prefix) {
        return Ok(prefix);
    }
    fs::create_dir_all(&prefix).map_err(|err| err.to_string())?;
    let output = steam_runtime_command(wine, &prefix)
        .arg("wineboot")
        .arg("-i")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "The Steam compatibility environment could not be created".to_string())?;
    if let Some(server) = wine.parent().map(|bin| bin.join("wineserver")) {
        if server.is_file() {
            if let Ok(mut waiter) = steam_runtime_command(&server, &prefix)
                .arg("-w")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let _ = crate::modules::compatibility::adapters::wine::process::wait_bounded(
                    &mut waiter,
                    Duration::from_secs(8),
                    &AtomicBool::new(false),
                );
            }
        }
    }
    if !output.status.success() || !prefix_ready(&prefix) {
        let detail = String::from_utf8_lossy(&output.stderr);
        let detail = detail.trim();
        if !prefix_has_steam(&prefix) {
            stop_steam_wineserver(wine, &prefix);
            let _ = fs::remove_dir_all(&prefix);
        }
        return Err(if detail.is_empty() {
            "The Steam compatibility environment could not be created".into()
        } else {
            format!("The Steam compatibility environment could not be created: {detail}")
        });
    }
    Ok(prefix)
}

pub(crate) fn prefix_ready(prefix: &Path) -> bool {
    prefix.join("system.reg").is_file()
        && prefix
            .join("drive_c/windows/system32/kernel32.dll")
            .exists()
}

pub(crate) fn download_steam_setup(setup: &Path) -> Result<(), String> {
    const URL: &str = "https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe";
    let client = reqwest::blocking::Client::builder()
        .user_agent("Orbit")
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|err| err.to_string())?;
    let mut response = client.get(URL).send().map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "Could not download Steam for Windows (HTTP {})",
            response.status()
        ));
    }
    if let Some(parent) = setup.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let mut file = fs::File::create(setup).map_err(|err| err.to_string())?;
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = response.read(&mut buffer).map_err(|err| err.to_string())?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > 30_000_000 {
            return Err("Steam's Windows installer is larger than expected".into());
        }
        file.write_all(&buffer[..read])
            .map_err(|err| err.to_string())?;
    }
    let mut header = [0u8; 2];
    fs::File::open(setup)
        .and_then(|mut stored| stored.read_exact(&mut header))
        .map_err(|_| "Steam's Windows installer was empty".to_string())?;
    if header != [0x4d, 0x5a] {
        return Err("Steam's Windows installer was not a Windows program".into());
    }
    Ok(())
}
