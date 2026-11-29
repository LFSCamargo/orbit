//! The Steam client a game's container needs while it plays: started silently
//! with the saved login before the game, invisible (no tray icon, no windows),
//! and shut down with the game. Steamworks titles refuse to start without it
//! and would otherwise launch a visible Steam themselves.
use crate::utils::process::{listing, Listing};

use std::io::{Read, Seek, SeekFrom};

use std::path::{Path, PathBuf};

use std::process::Stdio;

use std::sync::atomic::{AtomicBool, Ordering};

use std::time::{Duration, Instant};

use crate::modules::clients::adapters::steam::common::account as steam_account;

use crate::modules::clients::adapters::steam::common::vdf as steam_vdf;

use crate::modules::clients::adapters::steam::windows::{
    hidden_steam_command, shutdown_argv, steam_exe_in, stop_steam_runtime,
};

mod libraries;
mod lifecycle;
mod login;
mod logs;
mod process;
#[cfg(test)]
mod tests;

use self::libraries::*;
pub(crate) use self::lifecycle::*;
pub(crate) use self::login::*;
pub(crate) use self::logs::*;
pub(crate) use self::process::*;

const READY_TIMEOUT: Duration = Duration::from_secs(180);

const LOG_LIMIT: u64 = 256 * 1024;

/// `keep_steam_window_closed` moved Valve's client here in earlier builds.
const KEPT_SUFFIX: &str = "steam.exe.orbit-kept";

/// One container's Steam: the Wine that runs it and the prefix it lives in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamHost {
    pub wine: PathBuf,
    pub prefix: PathBuf,
}

const NO_CLIENT: &str =
    "This game's Windows environment has no Steam client. Sign in again from Settings → Steam";

const SIGN_IN_AGAIN: &str = "Your saved Steam sign-in is no longer valid. Sign in again from Settings → Steam, then press Play";

const SHARE_SIGN_IN: &str =
    "Sign in with Steam’s own window from Settings → Steam. Orbit closes that window after the account is saved.";

/// How far the client must get before the caller goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientWait {
    /// Fully started: a game attaching earlier exits 53.
    Startup,
    /// Logged on: Steam starts queued downloads from here, so a download
    /// does not wait for the rest of the client's start-up.
    LoggedOn,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionLaunch {
    /// `ORBIT_STEAM_AGENT=1`: the in-container agent tries first.
    Agent,
    /// Valve's silent `steam.exe` with the saved refresh token.
    Silent,
    /// No saved Settings sign-in.
    SignInAgain,
}

#[derive(PartialEq, Eq)]
pub(crate) enum AgentOutcome {
    Ready,
    UseSilentClient,
}

pub(crate) struct StageReporter<'a, F: FnMut(&str)> {
    emit: &'a mut F,
    last: Option<&'static str>,
}

impl<'a, F: FnMut(&str)> StageReporter<'a, F> {
    fn new(emit: &'a mut F) -> Self {
        Self { emit, last: None }
    }

    fn update(&mut self, detail: &'static str) {
        if self.last != Some(detail) {
            self.last = Some(detail);
            (self.emit)(&format!("login|{detail}"));
        }
    }
}

/// Where this start's lines begin in Steam's logs.
#[derive(Clone, Copy, Default)]
pub(crate) struct LogMarks {
    connection: u64,
    console: u64,
}

impl LogMarks {
    fn track(&mut self, root: &Path) {
        if log_len(root, "connection_log.txt") < self.connection {
            self.connection = 0;
        }
        if log_len(root, "console_log.txt") < self.console {
            self.console = 0;
        }
    }
}

/// Reads from a log file while permanently resetting the cursor to 0 if Steam
/// truncates or rotates the log mid-wait.
pub(crate) struct LogTracker {
    offset: u64,
    high_water: u64,
}

impl LogTracker {
    pub(crate) fn from_end(root: &Path, name: &str) -> Self {
        let offset = log_len(root, name);
        Self {
            offset,
            high_water: offset,
        }
    }

    pub(crate) fn read(&mut self, root: &Path, name: &str) -> String {
        let current = log_len(root, name);
        if current < self.high_water {
            self.offset = 0;
        }
        self.high_water = current;
        read_log_from(root, name, self.offset)
    }
}

pub(crate) struct ClientLogs<'a> {
    bootstrap: &'a str,
    connection: &'a str,
    console: &'a str,
}
