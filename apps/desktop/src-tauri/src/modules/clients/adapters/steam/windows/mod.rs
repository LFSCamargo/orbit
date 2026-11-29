//! Windows Steam runs inside Orbit's compatibility environment. The Mac Steam
//! app is never started. SteamCMD runs only for a download.

pub mod browser;

pub mod container;

pub mod resident;

mod paths;
mod process;
mod runtime;
mod setup;
#[cfg(test)]
mod tests;

pub(crate) use self::paths::*;
pub(crate) use self::process::*;
pub(crate) use self::runtime::*;
pub(crate) use self::setup::*;
use crate::modules::auth::adapters::steam::account::*;

use crate::utils::process::{listing, Listing};

use std::fs;

use std::io::{Read, Seek, SeekFrom, Write};

use std::path::{Path, PathBuf};

use std::process::{Child, Command, Stdio};

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

use std::time::{Duration, Instant};

use parking_lot::Mutex;

use serde::Serialize;

use serde_json::json;

use tauri::{AppHandle, Emitter};

use crate::database::GameRepository;

use crate::modules::library::adapters::steam::catalog::SteamCatalogEntry;

use crate::modules::clients::adapters::steam::common::account::{self as steam_account};

use crate::modules::clients::adapters::steam::common::install::{
    find_game_executable, install_dir,
};

use crate::modules::compatibility::adapters::wine::{self as runtimes};

pub use crate::modules::settings::use_cases::steam::SteamWindowsPreferences;
use crate::utils::paths::app_data_dir;

pub(crate) const STEAM_WINE_URL: &str = "https://github.com/Gcenx/macOS_Wine_builds/releases/download/11.21/wine-devel-11.21-osx64.tar.xz";

pub(crate) const STEAM_WINE_SHA256: &str =
    "9909b486657e10ab66c7279371ae1f990345b596b3b1b3a0cf21f28af24fa0ce";

pub(crate) const STEAM_WINE_LIMIT: u64 = 260_000_000;

pub(crate) const STEAM_SETUP_KEY: &str = "steam:setup";

pub(crate) const STEAM_SETUP_LABEL: &str = "Steam for Windows";

pub(crate) const STEAM_SETUP_TIMEOUT: Duration = Duration::from_secs(10 * 60);

pub(crate) const STEAM_CLIENT_TIMEOUT: Duration = Duration::from_secs(20 * 60);

pub(crate) static CLIENT_RUNNING: AtomicBool = AtomicBool::new(false);

pub(crate) static CANCEL_SIGN_IN: AtomicBool = AtomicBool::new(false);

pub(crate) static DOWNLOAD_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) static DOWNLOAD_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Why the running download was stopped, so a pause is not reported as a failure.
pub(crate) static DOWNLOAD_STOP: AtomicU8 = AtomicU8::new(STOP_NONE);

/// Cancels container start-up for a download (shared with the launch path).
pub(crate) static DOWNLOAD_CANCEL: AtomicBool = AtomicBool::new(false);

pub(crate) const STOP_NONE: u8 = 0;

pub(crate) const STOP_CANCEL: u8 = 1;

pub(crate) const STOP_PAUSE: u8 = 2;

pub(crate) const STOP_OFFLINE: u8 = 3;

/// Largest total SteamCMD reported for the current download, in bytes.
pub(crate) static LAST_TOTAL: AtomicU64 = AtomicU64::new(0);

/// How a game download ended when SteamCMD did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadOutcome {
    Completed,
    Cancelled,
    Paused,
    /// Stopped because the Mac went offline; the queue resumes it.
    Offline,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamWindowsStatus {
    pub signed_in: bool,
    pub account_name: Option<String>,
    pub steam_installed: bool,
    pub client_running: bool,
    pub client_logged_in: bool,
    pub client_phase: String,
    pub client_caption: String,
    pub owned_count: usize,
    /// A refresh token games can log on with. The account name alone is not enough.
    pub session_ready: bool,
    /// True when Valve's Steam for Mac app is installed locally.
    pub mac_steam_installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamOwnedGame {
    pub app_id: String,
    pub title: String,
    pub description: Option<String>,
    pub cover_url: String,
    pub hero_url: String,
    pub installed: bool,
}
