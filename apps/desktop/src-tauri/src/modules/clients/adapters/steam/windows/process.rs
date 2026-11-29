//! Stopping Steam for Windows and reading its processes and connection log.
use super::*;

pub(crate) fn shutdown_argv(steam_exe: &Path) -> Vec<String> {
    vec![steam_exe.to_string_lossy().into_owned(), "-shutdown".into()]
}

/// Ask the official client to exit so it can write ConnectCache / ssfn before
/// wineserver is killed.
pub(crate) fn request_steam_shutdown(wine: &Path, prefix: &Path) {
    let steam = steam_exe();
    if !steam.is_file() || !wine.is_file() || !prefix.is_dir() {
        return;
    }
    // `steam.exe -shutdown` starts Steam when none is running, and Orbit's quit
    // then left that client behind.
    if !crate::modules::clients::adapters::steam::windows::container::client_running(prefix) {
        return;
    }
    let mut command = hidden_steam_command(wine, prefix);
    command.args(shutdown_argv(&steam));
    if let Some(dir) = steam.parent() {
        command.current_dir(dir);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let cancel = AtomicBool::new(false);
    if let Ok(mut child) = command.spawn() {
        let _ = crate::modules::compatibility::adapters::wine::process::wait_bounded(
            &mut child,
            Duration::from_secs(8),
            &cancel,
        );
    }
}

pub(crate) fn wait_for_saved_session(steam_root: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        if steam_account::saved_client_session(steam_root) {
            return;
        }
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub(crate) fn stop_steam_prefix() {
    if let Some(wine) = steam_wine_binary() {
        stop_steam_runtime(&wine, &steam_prefix());
    }
}

pub(crate) fn stop_steam_runtime(wine: &Path, prefix: &Path) {
    stop_steam_wineserver(wine, prefix);
    reap_prefix_processes(prefix);
}

pub(crate) fn resolve_wineserver(wine: &Path) -> Option<PathBuf> {
    let parent = wine.parent()?;
    let beside = parent.join("wineserver");
    if beside.is_file() {
        return Some(beside);
    }
    let bundled = parent.parent()?.join("bin/wineserver");
    bundled.is_file().then_some(bundled)
}

pub(crate) fn stop_steam_wineserver(wine: &Path, prefix: &Path) {
    let Some(server) = resolve_wineserver(wine) else {
        return;
    };
    if !prefix.is_dir() {
        return;
    }
    let cancel = AtomicBool::new(false);
    if let Ok(mut kill) = steam_runtime_command(&server, prefix)
        .arg("-k")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        let _ = crate::modules::compatibility::adapters::wine::process::wait_bounded(
            &mut kill,
            Duration::from_secs(5),
            &cancel,
        );
    }
    if let Ok(mut waiter) = steam_runtime_command(&server, prefix)
        .arg("-w")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        let _ = crate::modules::compatibility::adapters::wine::process::wait_bounded(
            &mut waiter,
            Duration::from_secs(8),
            &cancel,
        );
    }
}

pub(crate) fn live_client_running() -> bool {
    prefix_has_steam_exe(&process_listing(), &steam_prefix())
        || CLIENT_RUNNING.load(Ordering::Relaxed)
}

pub(crate) fn live_client_logged_on() -> bool {
    prefix_client_logged_on(&process_listing(), &steam_prefix(), &read_connection_log())
}

pub(crate) fn prefix_client_logged_on(listing: &str, prefix: &Path, connection: &str) -> bool {
    prefix_has_steam_exe(listing, prefix) && steam_account::connection_logged_on(connection)
}

pub(crate) fn prefix_has_steam_exe(listing: &str, prefix: &Path) -> bool {
    let needle = prefix.to_string_lossy();
    !needle.is_empty()
        && listing.lines().any(|line| {
            line.contains(needle.as_ref()) && line.to_ascii_lowercase().contains("steam.exe")
        })
}

pub(crate) fn process_listing() -> String {
    listing(Listing::PidCommand).unwrap_or_default()
}

pub(crate) fn read_connection_log() -> String {
    const LIMIT: u64 = 256 * 1024;
    let path = wine_steam_root().join("logs/connection_log.txt");
    let Ok(metadata) = fs::metadata(&path) else {
        return String::new();
    };
    let Ok(mut file) = fs::File::open(&path) else {
        return String::new();
    };
    if metadata.len() > LIMIT && file.seek(SeekFrom::Start(metadata.len() - LIMIT)).is_err() {
        return String::new();
    }
    let mut content = String::new();
    if file.take(LIMIT).read_to_string(&mut content).is_err() {
        return String::new();
    }
    content
}

pub(crate) fn cwd_process_ids(listing: &str, prefix: &Path) -> Vec<u32> {
    let needle = prefix.to_string_lossy();
    if needle.is_empty() {
        return Vec::new();
    }
    let inside = format!("{needle}/");
    let self_pid = std::process::id();
    let mut pid = None;
    let mut ids = Vec::new();
    for line in listing.lines().take(20_000) {
        if let Some(rest) = line.strip_prefix('p') {
            pid = rest.parse().ok();
            continue;
        }
        let Some(cwd) = line.strip_prefix('c') else {
            continue;
        };
        let Some(pid) = pid else {
            continue;
        };
        if pid > 1 && pid != self_pid && (cwd == needle.as_ref() || cwd.starts_with(&inside)) {
            ids.push(pid);
            if ids.len() == 32 {
                break;
            }
        }
    }
    ids
}

pub(crate) fn prefix_process_ids(listing: &str, prefix: &Path) -> Vec<u32> {
    let needle = prefix.to_string_lossy();
    if needle.is_empty() {
        return Vec::new();
    }
    let self_pid = std::process::id();
    listing
        .lines()
        .filter(|line| line.contains(needle.as_ref()))
        .filter_map(|line| line.split_whitespace().next()?.parse::<u32>().ok())
        .filter(|pid| *pid > 1 && *pid != self_pid)
        .take(32)
        .collect()
}

pub(crate) fn reap_prefix_processes(prefix: &Path) {
    let Some(listing) = listing(Listing::PidCommand) else {
        return;
    };
    let mut pids = prefix_process_ids(&listing, prefix);
    if let Ok(cwd) = Command::new("lsof")
        .args(["-nP", "-F", "pc", "-d", "cwd"])
        .output()
    {
        if cwd.stdout.len() <= 8 * 1024 * 1024 {
            let cwd_listing = String::from_utf8_lossy(&cwd.stdout);
            for pid in cwd_process_ids(&cwd_listing, prefix) {
                if !pids.contains(&pid) && pids.len() < 32 {
                    pids.push(pid);
                }
            }
        }
    }
    for pid in pids {
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
    }
}
