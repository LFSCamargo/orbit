use crate::database::GameRepository;
use crate::models::{Game, GameContentSummary, GameProvider, LaunchConfiguration};
use crate::modules::compatibility::adapters::astris::PROCESS_NAME as ASTRIS_PROCESS_NAME;
use crate::modules::launching::use_cases::screen_placement::screen_watcher_process_names;
use crate::modules::library::ports::provider::Provider;
use crate::modules::library::ports::source::GameImporter;
use crate::modules::library::structs::adapters::AstrisProvider;
use crate::modules::library::structs::ports::ProcessTracking;

use crate::modules::library::structs::adapters::AstrisImporter;

impl Provider for AstrisProvider {
    fn id(&self) -> GameProvider {
        GameProvider::Astris
    }

    fn label(&self) -> &'static str {
        "Nintendo Switch (Astris)"
    }

    fn detector(&self) -> Option<Box<dyn GameImporter>> {
        Some(Box::new(AstrisImporter::new(Vec::new())))
    }

    fn process_tracking(&self) -> Option<ProcessTracking> {
        Some(ProcessTracking {
            process_name: ASTRIS_PROCESS_NAME,
            app_is_game: true,
        })
    }

    /// A ROM opened without a chosen app opens in Astris.
    fn screen_watchers(&self, game: &Game) -> Option<Vec<String>> {
        let mut names = screen_watcher_process_names(&game.launch_config);
        let opens_in_astris = matches!(
            game.launch_config,
            LaunchConfiguration::OpenFile {
                application_path: None,
                ..
            }
        );
        if opens_in_astris && !names.iter().any(|name| name == ASTRIS_PROCESS_NAME) {
            names.push(ASTRIS_PROCESS_NAME.into());
        }
        Some(names)
    }

    fn metadata_platform_ids(&self) -> &'static [i64] {
        &[4971]
    }

    fn may_retitle(&self, _game: &Game) -> bool {
        true
    }

    fn content_summaries(
        &self,
        repo: &GameRepository,
        games: &[Game],
    ) -> Result<Vec<GameContentSummary>, String> {
        crate::modules::library::adapters::astris::content::summaries(repo, games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(config: LaunchConfiguration) -> Game {
        serde_json::from_value::<Game>(serde_json::json!({
            "id": "a", "title": "Zelda", "sortTitle": "zelda", "provider": "astris",
            "platform": "nintendo-switch", "launchConfig": {"type": "open-url", "url": "x"},
            "artwork": {}, "favorite": false, "hidden": false, "dateAdded": "",
            "totalPlaytimeSeconds": 0, "achievements": []
        }))
        .map(|mut game| {
            game.launch_config = config;
            game
        })
        .expect("fixture")
    }

    #[test]
    fn any_file_opened_without_an_app_watches_astris() {
        for path in ["/Games/Zelda.nsp", "/Games/Zelda.bin"] {
            let watched = AstrisProvider.screen_watchers(&game(LaunchConfiguration::OpenFile {
                file_path: path.into(),
                application_path: None,
            }));
            assert_eq!(watched, Some(vec!["Astris".to_string()]));
        }
    }

    #[test]
    fn a_file_opened_with_an_app_watches_that_app() {
        let watched = AstrisProvider.screen_watchers(&game(LaunchConfiguration::OpenFile {
            file_path: "/Games/rom.bin".into(),
            application_path: Some("/Applications/Emulator.app".into()),
        }));
        assert_eq!(watched, Some(vec!["Emulator".to_string()]));
    }
}
