//! Reading the container client's logs to tell when it is ready or refused.
use super::*;

pub(crate) fn prepare_fresh_logs(root: &Path) {
    let logs = root.join("logs");
    for (current, previous) in [
        ("connection_log.txt", "connection_log.previous.txt"),
        ("console_log.txt", "console_log.previous.txt"),
    ] {
        let from = logs.join(current);
        let Ok(meta) = from.symlink_metadata() else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let to = logs.join(previous);
        if to
            .symlink_metadata()
            .is_ok_and(|item| item.file_type().is_symlink())
        {
            continue;
        }
        let _ = std::fs::rename(&from, &to);
    }
}

pub(crate) fn ready(prefix: &Path, root: &Path, since: LogMarks, wait: ClientWait) -> bool {
    let connection = read_log_from(root, "connection_log.txt", since.connection);
    let console = read_log_from(root, "console_log.txt", since.console);
    client_ready(
        &process_commands(),
        prefix,
        server_alive(prefix),
        &ClientLogs {
            bootstrap: &read_log(root, "bootstrap_log.txt"),
            connection: &connection,
            console: &console,
        },
        wait,
    )
}

pub(crate) fn client_ready(
    commands: &str,
    prefix: &Path,
    server_alive: bool,
    logs: &ClientLogs,
    wait: ClientWait,
) -> bool {
    steam_running(commands, prefix)
        && server_alive
        && !bootstrap_busy(logs.bootstrap)
        && steam_account::connection_logged_on(logs.connection)
        && (wait == ClientWait::LoggedOn || startup_finished(logs.console))
}

/// Steam logs on before it serves games. A game that starts in between cannot
/// reach it, asks Steam to relaunch it, and exits 53.
pub(crate) fn startup_finished(console: &str) -> bool {
    console.contains("System startup time:")
}

/// Steam refused the saved login in either `connection_log.txt` or `console_log.txt`.
pub(crate) fn logon_refused_in(connection: &str, console: &str) -> bool {
    const CONNECTION_REASONS: &[&str] = &[
        "'Invalid Password'",
        "'Expired'",
        "'Access Denied'",
        "'Revoked'",
        "'Account Logon Denied'",
        "'Invalid Login Auth Code'",
    ];
    const CONSOLE_FAILURES: &[&str] = &[
        "LogonFailure Access Denied",
        "LogonFailure Invalid Password",
        "LogonFailure Expired",
        "LogonFailure Revoked",
        "LogonFailure Account Logon Denied",
    ];
    connection.lines().any(|line| {
        (line.contains("RecvMsgClientLogOnResponse()")
            && CONNECTION_REASONS
                .iter()
                .any(|reason| line.contains(reason)))
            || (line.contains("Clearing in-memory token") && line.contains("LogonFailureReceived"))
    }) || connection.contains("Do not reconnect")
        || console.lines().any(|line| {
            CONSOLE_FAILURES
                .iter()
                .any(|failure| line.contains(failure))
        })
}

pub(crate) fn log_len(root: &Path, name: &str) -> u64 {
    std::fs::metadata(root.join("logs").join(name))
        .map(|meta| meta.len())
        .unwrap_or(0)
}

pub(crate) fn bootstrap_busy(log: &str) -> bool {
    let Some(last) = log.lines().rev().find(|line| !line.trim().is_empty()) else {
        return false;
    };
    let last = last.to_ascii_lowercase();
    last.contains("verifying all executable checksums")
        || last.contains("verifying installation")
        || last.contains("checking for available updates")
        || last.contains("downloading manifest")
        || last.contains("updating steam")
}

pub(crate) fn read_log(root: &Path, name: &str) -> String {
    read_log_from(root, name, 0)
}

/// The log's last `LOG_LIMIT` bytes, starting no earlier than `offset`. A log
/// shorter than `offset` was rotated by Steam, so all of it is new.
pub(crate) fn read_log_from(root: &Path, name: &str, offset: u64) -> String {
    let path = root.join("logs").join(name);
    let Ok(metadata) = std::fs::metadata(&path) else {
        return String::new();
    };
    let Ok(mut file) = std::fs::File::open(&path) else {
        return String::new();
    };
    let offset = if offset > metadata.len() { 0 } else { offset };
    let start = offset.max(metadata.len().saturating_sub(LOG_LIMIT));
    if file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut content = String::new();
    let _ = file.take(LOG_LIMIT).read_to_string(&mut content);
    content
}
