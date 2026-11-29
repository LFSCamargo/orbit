//! Launching adapters: provider launch hosts and session hooks (`steam/`,
//! `xbox`), and the hooks registry. A new provider adds its `SessionHooks`
//! declaration to `structs/adapters.rs` and an entry in [`session_hooks`].
pub mod steam;
pub mod xbox;

use crate::modules::launching::ports::session::SessionHooks;
use crate::modules::launching::structs::adapters::SteamSessionHooks;

pub fn session_hooks() -> [&'static dyn SessionHooks; 1] {
    [&SteamSessionHooks]
}
