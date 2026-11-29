//! Steam settings: Steam for Windows preferences and the signed-in account.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::modules::settings::structs::ports::Setting;

pub const PREFERENCES: Setting<SteamWindowsPreferences> = Setting::new("steam-windows-settings-v1");
/// The Steam account name the Windows client is signed in with.
pub const ACCOUNT: Setting<Option<String>> = Setting::new("steam-windows-account-v1");
/// The owned-games catalog, in `library::sources::steam::catalog`'s stored format.
pub const LIBRARY: Setting<Value> = Setting::new("steam-windows-library-v1");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SteamWindowsPreferences {
    pub offline_mode: bool,
    pub verify_files: bool,
    #[serde(default)]
    pub additional_library_paths: Vec<String>,
    /// Steam Input (controller configuration) for games. Off by default: under
    /// Wine and Rosetta it translates every controller report in Steam's own
    /// process, which stutters games; winebus already hands the pad to the
    /// game as XInput (see `runtimes::controllers`).
    #[serde(default)]
    pub steam_input: bool,
    /// Steam's in-game overlay (Shift+Tab). Off: it hooks the game's rendering.
    #[serde(default)]
    pub steam_overlay: bool,
    /// Retired `playEngine` choice. Read so older settings still load (unknown
    /// fields are refused), never written back.
    #[serde(default, rename = "playEngine", skip_serializing)]
    pub(crate) _legacy_play_engine: Option<serde_json::Value>,
}

impl Default for SteamWindowsPreferences {
    fn default() -> Self {
        Self {
            offline_mode: false,
            verify_files: true,
            additional_library_paths: Vec::new(),
            steam_input: false,
            steam_overlay: false,
            _legacy_play_engine: None,
        }
    }
}
