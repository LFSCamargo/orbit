use crate::models::{Game, GameProvider, LaunchConfiguration};
use crate::modules::library::ports::provider::Provider;
use crate::modules::library::structs::adapters::ManualProvider;

impl Provider for ManualProvider {
    fn id(&self) -> GameProvider {
        GameProvider::Manual
    }

    fn label(&self) -> &'static str {
        "Added manually"
    }

    /// A Windows game added by hand keeps the Steam app id found in its install.
    fn source_is_steam_app_id(&self, game: &Game) -> bool {
        matches!(game.launch_config, LaunchConfiguration::Wine { .. })
    }

    fn may_retitle(&self, _game: &Game) -> bool {
        true
    }
}
