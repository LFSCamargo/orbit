//! Installer adapters and the registry. A new provider that installs games
//! adds a folder here, its declaration in `structs/adapters.rs`, and an arm in [`installer`].
pub mod steam;
use crate::models::GameProvider;

use crate::modules::storage::ports::game_installer::GameInstaller;
use crate::modules::storage::structs::adapters::SteamInstaller;

pub fn installer(provider: &GameProvider) -> Result<&'static dyn GameInstaller, String> {
    match provider {
        GameProvider::Steam => Ok(&SteamInstaller),
        other => Err(format!(
            "{} games are not installed by Orbit",
            other.as_str()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_steam_installs_games_today() {
        assert!(installer(&GameProvider::Steam).is_ok());
        for other in [
            GameProvider::Astris,
            GameProvider::Native,
            GameProvider::Manual,
            GameProvider::Xcloud,
        ] {
            assert!(installer(&other).is_err());
        }
    }
}
