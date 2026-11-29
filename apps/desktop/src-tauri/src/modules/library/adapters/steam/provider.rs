use crate::modules::library::structs::adapters::SteamProvider;
use std::path::PathBuf;

use crate::database::GameRepository;
use crate::models::{Game, GameContentSummary, GamePlatform, GameProvider};
use crate::modules::launching::ports::session::WineHost;
use crate::modules::launching::use_cases::screen_placement::STEAM_PROCESS_NAME;
use crate::modules::library::ports::provider::Provider;
use crate::modules::library::ports::source::GameImporter;
use crate::modules::library::structs::ports::ProcessTracking;

use crate::modules::launching::structs::adapters::SteamWindowsHost;
use crate::modules::library::structs::adapters::SteamImporter;

/// Windows Steam games play inside Orbit's Steam for Windows.
fn plays_in_steam_for_windows(game: &Game) -> bool {
    game.platform == GamePlatform::Windows
}

impl Provider for SteamProvider {
    fn id(&self) -> GameProvider {
        GameProvider::Steam
    }

    fn label(&self) -> &'static str {
        "Steam"
    }

    fn detector(&self) -> Option<Box<dyn GameImporter>> {
        Some(Box::new(SteamImporter::new(None)))
    }

    fn process_tracking(&self) -> Option<ProcessTracking> {
        Some(ProcessTracking {
            process_name: "steam",
            app_is_game: false,
        })
    }

    fn screen_watchers(&self, _game: &Game) -> Option<Vec<String>> {
        Some(vec![STEAM_PROCESS_NAME.to_string()])
    }

    fn play_runtime(&self, repo: &GameRepository, game: &Game) -> Option<PathBuf> {
        plays_in_steam_for_windows(game)
            .then(|| crate::modules::clients::adapters::steam::windows::play_wine_binary(repo))
            .flatten()
    }

    fn wine_host(&self, game: &Game) -> Option<&'static dyn WineHost> {
        plays_in_steam_for_windows(game).then_some(&SteamWindowsHost as &'static dyn WineHost)
    }

    fn source_is_steam_app_id(&self, _game: &Game) -> bool {
        true
    }

    fn metadata_platform_ids(&self) -> &'static [i64] {
        &[1, 2]
    }

    /// Only a placeholder title ("Steam App 620") is replaced.
    fn may_retitle(&self, game: &Game) -> bool {
        let lower = game.title.trim().to_ascii_lowercase();
        lower.is_empty()
            || lower.starts_with("steam app ")
            || game.source_id.as_deref().is_some_and(|id| {
                crate::modules::library::adapters::steam::catalog::is_placeholder_title(
                    &game.title,
                    id,
                )
            })
    }

    fn content_summaries(
        &self,
        _repo: &GameRepository,
        games: &[Game],
    ) -> Result<Vec<GameContentSummary>, String> {
        Ok(crate::modules::library::adapters::steam::content::summaries(games))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(platform: &str, title: &str) -> Game {
        serde_json::from_value(serde_json::json!({
            "id": "g", "title": title, "sortTitle": title, "provider": "steam",
            "platform": platform, "sourceId": "620",
            "launchConfig": {"type": "steam", "appId": "620"},
            "artwork": {}, "favorite": false, "hidden": false, "dateAdded": "",
            "totalPlaytimeSeconds": 0, "achievements": []
        }))
        .expect("fixture")
    }

    #[test]
    fn only_windows_games_play_in_steam_for_windows() {
        assert!(SteamProvider
            .wine_host(&game("windows", "Portal 2"))
            .is_some());
        assert!(SteamProvider
            .wine_host(&game("macos", "Portal 2"))
            .is_none());
    }

    #[test]
    fn only_placeholder_titles_are_retitled() {
        assert!(SteamProvider.may_retitle(&game("macos", "Steam App 620")));
        assert!(SteamProvider.may_retitle(&game("macos", " ")));
        assert!(!SteamProvider.may_retitle(&game("macos", "Portal 2")));
    }
}
