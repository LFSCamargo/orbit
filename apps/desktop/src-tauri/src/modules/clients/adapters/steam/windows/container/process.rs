//! Finding the container client's processes and wineserver.
use super::*;

/// Whether this prefix's wineserver is alive: Wine names its socket after the
/// prefix directory's device and inode. A stale directory without a listening
/// socket means the server is gone.
pub(crate) fn server_alive(prefix: &Path) -> bool {
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    server_socket_in(&PathBuf::from(format!("/tmp/.wine-{uid}")), prefix)
        .is_some_and(|socket| std::os::unix::net::UnixStream::connect(socket).is_ok())
}

pub(crate) fn server_socket_in(base: &Path, prefix: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(prefix).ok()?;
    Some(
        base.join(format!("server-{:x}-{:x}", meta.dev(), meta.ino()))
            .join("socket"),
    )
}

/// Processes started for exactly this prefix (`WINEPREFIX=` in their
/// environment) whose server is gone. Never Orbit itself.
pub(crate) fn orphan_pids(listing: &str, prefix: &Path) -> Vec<u32> {
    let marker = format!("WINEPREFIX={}", prefix.to_string_lossy());
    let own = std::process::id();
    listing
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let (pid, rest) = line.split_once(char::is_whitespace)?;
            let pid: u32 = pid.parse().ok()?;
            let tagged = rest.match_indices(&marker).any(|(at, _)| {
                rest[at + marker.len()..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
            });
            (tagged && pid != own).then_some(pid)
        })
        .collect()
}

pub(crate) fn process_commands() -> String {
    listing(Listing::CommandEnv).unwrap_or_default()
}

/// Whether Valve's client is running in this prefix right now.
pub(crate) fn client_running(prefix: &Path) -> bool {
    steam_running(&process_commands(), prefix)
}

pub(crate) fn steam_running(commands: &str, prefix: &Path) -> bool {
    let needle = prefix.to_string_lossy();
    !needle.is_empty()
        && commands.lines().any(|line| {
            line.contains(needle.as_ref()) && line.to_ascii_lowercase().contains("steam.exe")
        })
}
