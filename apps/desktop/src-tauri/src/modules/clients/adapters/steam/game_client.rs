//! Steam's `GameClient` adapters.
use std::path::Path;

use crate::modules::clients::ports::game_client::GameClient;
use crate::modules::clients::structs::adapters::{SteamMac, SteamWindows};

impl GameClient for SteamMac {
    fn id(&self) -> &'static str {
        "steam-mac"
    }

    fn release_idle(&self, _keep: Option<&Path>) {
        super::mac::client::release_if_unused();
    }
}

impl GameClient for SteamWindows {
    fn id(&self) -> &'static str {
        "steam-windows"
    }

    fn release_idle(&self, keep: Option<&Path>) {
        super::windows::resident::stop_all_except(keep);
    }
}
