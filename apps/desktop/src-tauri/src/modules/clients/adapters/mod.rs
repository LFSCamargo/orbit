//! Client adapters and the registry. A new launcher client (Epic, MS Store)
//! adds a folder here, its declaration in `structs/adapters.rs`, and an entry in [`all`].
pub mod steam;

use crate::modules::clients::ports::game_client::GameClient;
use crate::modules::clients::structs::adapters::{SteamMac, SteamWindows};

pub fn all() -> [&'static dyn GameClient; 2] {
    [&SteamMac, &SteamWindows]
}

pub fn get(id: &str) -> Result<&'static dyn GameClient, String> {
    all()
        .into_iter()
        .find(|client| client.id() == id)
        .ok_or_else(|| format!("Unknown game client: {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clients_have_unique_ids() {
        let ids: Vec<_> = all().iter().map(|client| client.id()).collect();
        assert_eq!(ids, ["steam-mac", "steam-windows"]);
        assert!(get("epic").is_err());
    }
}
