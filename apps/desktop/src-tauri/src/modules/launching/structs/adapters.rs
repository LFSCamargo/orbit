//! The launching adapters. Each one's port implementation lives in `adapters/`.
use tauri::AppHandle;

pub struct SteamWindowsHost;

pub struct SteamSessionHooks;

/// The launch card for one launch: shows each step and remembers the one a
/// failure is reported against.
pub struct LaunchSteps<'a> {
    pub(crate) app: &'a AppHandle,
    pub(crate) game: &'a crate::models::Game,
    pub(crate) current: parking_lot::Mutex<String>,
}
