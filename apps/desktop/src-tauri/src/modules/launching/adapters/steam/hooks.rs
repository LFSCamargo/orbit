//! Steam work around every game session: Orbit's hidden Steam for Mac lends
//! USB controllers to the game, and a resident Steam for Windows client runs
//! at background priority while its game plays.
use crate::modules::launching::ports::session::SessionHooks;
use crate::modules::launching::structs::adapters::SteamSessionHooks;
use crate::modules::launching::structs::ports::SessionHost;

use crate::modules::clients::adapters::steam::mac::client as steam_mac_client;
use crate::modules::launching::adapters::steam::helper_priority;

/// Steam for Windows exits with 53 when it was not ready to start the title.
const STEAM_NOT_READY: i32 = 53;

impl SessionHooks for SteamSessionHooks {
    /// Orbit's idle Steam for Mac holds USB controllers (2.4 GHz XInput
    /// dongles); the Windows game must get them.
    fn before_wine_launch(&self) {
        steam_mac_client::release_if_unused();
    }

    fn on_tick(&self, tick: u64, host: Option<&SessionHost>) {
        if let Some(host) = host.filter(|_| helper_priority::sweep_due(tick)) {
            helper_priority::set_background(&host.prefix, true);
        }
    }

    fn after_session(&self, host: Option<&SessionHost>) {
        // A macOS game no longer needs Orbit's hidden Steam for Mac.
        steam_mac_client::set_playing(false);
        std::thread::spawn(steam_mac_client::release_if_unused);
        if let Some(prefix) = host.map(|host| host.prefix.clone()) {
            // The resident client outlives the session at normal priority.
            std::thread::spawn(move || helper_priority::set_background(&prefix, false));
        }
    }

    fn exit_message(&self, code: i32) -> Option<String> {
        (code == STEAM_NOT_READY)
            .then(|| crate::modules::launching::adapters::steam::play::play_exit_message(code))
    }
}
