//! Whether Play may start Orbit's in-container Steam agent.

/// The agent cannot host steamclient yet (`steamclient64.dll` only connects to
/// a running IPC master), so Play uses it only when this is set.
pub(crate) fn agent_enabled() -> bool {
    std::env::var_os("ORBIT_STEAM_AGENT").is_some_and(|value| value == "1")
}

#[cfg(test)]
mod tests {
    use crate::modules::compatibility::adapters::wine::containers::steam::steam_root;
    use orbit_steam::{select_presence, SteamPresence};
    use std::fs;

    #[test]
    fn silent_steam_is_the_production_default() {
        let root = std::env::temp_dir().join(format!("orbit-agent-prod-{}", uuid::Uuid::new_v4()));
        let steam = steam_root(&root);
        fs::create_dir_all(&steam).unwrap();
        fs::write(steam.join("steam.exe"), b"MZ").unwrap();
        fs::write(steam.join("steamclient64.dll"), b"MZ").unwrap();
        assert_eq!(
            orbit_steam::agent::presence(&steam),
            SteamPresence::AgentCandidate
        );
        assert_eq!(
            select_presence(SteamPresence::AgentCandidate, false),
            SteamPresence::SilentClient
        );
        let _ = fs::remove_dir_all(root);
    }
}
