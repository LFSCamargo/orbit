//! Auto-login, a hidden tray and the updater lock for the container client.
use super::*;

/// True when `user.reg` already disables Wine's systray icon, skipping a
/// redundant `reg add` Wine spawn on launch.
pub(crate) fn tray_already_hidden(prefix: &Path) -> bool {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let path = prefix.join("user.reg");
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > LIMIT {
        return false;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut text = String::new();
    if file.take(LIMIT + 1).read_to_string(&mut text).is_err() || text.len() as u64 > LIMIT {
        return false;
    }
    let mut in_explorer = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_explorer = trimmed.starts_with(r"[Software\\Wine\\Explorer]");
            continue;
        }
        if in_explorer && trimmed == "\"ShowSystray\"=dword:00000000" {
            return true;
        }
    }
    false
}

pub(crate) fn hide_tray(host: &SteamHost, cancel: &AtomicBool) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut command = hidden_steam_command(&host.wine, &host.prefix);
    command
        .arg("reg")
        .arg("add")
        .args(crate::modules::compatibility::adapters::wine::settings::hide_tray_icons())
        .arg("/f")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut child) = command.spawn() {
        if let Err(err) = crate::modules::compatibility::adapters::wine::process::wait_bounded(
            &mut child,
            Duration::from_secs(20),
            cancel,
        ) {
            if !cancel.load(Ordering::Relaxed) {
                eprintln!("Wine systray setting did not finish cleanly: {err}");
            }
        }
    }
}

pub(crate) fn saved_account_name(loginusers: &Path) -> Option<String> {
    let file = std::fs::File::open(loginusers).ok()?;
    let mut content = String::new();
    file.take(1024 * 1024).read_to_string(&mut content).ok()?;
    steam_account::most_recent_account(&content).map(|account| account.name)
}

/// Steam stays logged off in silent mode unless this registry value names the
/// saved account. The account name is not a secret; the token stays in the
/// login files.
pub(crate) fn enable_auto_login(
    host: &SteamHost,
    account: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Launch cancelled".into());
    }
    if !steam_account::valid_account_name(account) {
        return Err("Sign in with Steam before playing this game".into());
    }
    let mut command = hidden_steam_command(&host.wine, &host.prefix);
    command
        .args([
            "reg",
            "add",
            r"HKCU\Software\Valve\Steam",
            "/v",
            "AutoLoginUser",
            "/t",
            "REG_SZ",
            "/d",
            account,
            "/f",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|_| "Steam could not use the saved account for this game".to_string())?;
    let status = crate::modules::compatibility::adapters::wine::process::wait_bounded(
        &mut child,
        Duration::from_secs(15),
        cancel,
    )
    .map_err(|_| {
        if cancel.load(Ordering::Relaxed) {
            "Launch cancelled".to_string()
        } else {
            "Steam could not use the saved account for this game".to_string()
        }
    })?;
    if !status.success() {
        return Err("Steam could not use the saved account for this game".into());
    }
    Ok(())
}

pub(crate) fn write_updater_lock(root: &Path) -> Result<(), String> {
    crate::modules::compatibility::adapters::wine::containers::steam::write_updater_config(
        root,
        "Steam could not skip its updater before play",
    )
}
