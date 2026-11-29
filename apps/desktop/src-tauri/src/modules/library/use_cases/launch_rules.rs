//! What each provider changes about a launch: the Wine binary its games play
//! with and the macOS processes Orbit moves onto its screen.
use std::path::PathBuf;

use crate::database::GameRepository;
use crate::models::{Game, LaunchConfiguration};
use crate::modules::compatibility::adapters::wine::WineProfile;
use crate::modules::launching::use_cases::screen_placement::screen_watcher_process_names;
use crate::modules::library::adapters::adapter;

pub fn screen_watchers(game: &Game) -> Vec<String> {
    adapter(&game.provider)
        .screen_watchers(game)
        .unwrap_or_else(|| screen_watcher_process_names(&game.launch_config))
}

/// The game's Wine profile with the provider's play runtime, if it has one.
pub fn play_profile(repo: &GameRepository, game: &Game, profile: &WineProfile) -> WineProfile {
    with_runtime(profile, adapter(&game.provider).play_runtime(repo, game))
}

/// A launch configuration as it will play: see [`play_profile`].
pub fn play_config(
    repo: &GameRepository,
    game: &Game,
    config: LaunchConfiguration,
) -> LaunchConfiguration {
    match config {
        LaunchConfiguration::Wine { .. } => {
            config_with_runtime(config, adapter(&game.provider).play_runtime(repo, game))
        }
        other => other,
    }
}

fn config_with_runtime(
    config: LaunchConfiguration,
    runtime: Option<PathBuf>,
) -> LaunchConfiguration {
    match config {
        LaunchConfiguration::Wine { profile } => LaunchConfiguration::Wine {
            profile: with_runtime(&profile, runtime),
        },
        other => other,
    }
}

fn with_runtime(profile: &WineProfile, runtime: Option<PathBuf>) -> WineProfile {
    let mut profile = profile.clone();
    if let Some(path) = runtime {
        profile.runtime_path = path.to_string_lossy().into_owned();
    }
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_play_runtime_replaces_only_the_wine_path() {
        let stored = WineProfile {
            executable: "/Games/GoW.exe".into(),
            runtime_path: "/old/wine".into(),
            ..Default::default()
        };
        let play = with_runtime(&stored, Some(PathBuf::from("/steam/wine-11.21/bin/wine")));
        assert_eq!(play.runtime_path, "/steam/wine-11.21/bin/wine");
        assert_eq!(play.executable, stored.executable);
        assert!(play.shared_prefix.is_none());
        assert_eq!(with_runtime(&stored, None), stored);
    }

    fn wine(runtime: &str) -> LaunchConfiguration {
        LaunchConfiguration::Wine {
            profile: WineProfile {
                executable: "/Games/GodOfWar/GoW.exe".into(),
                runtime_path: runtime.into(),
                ..Default::default()
            },
        }
    }

    fn runtime_of(config: &LaunchConfiguration) -> &str {
        match config {
            LaunchConfiguration::Wine { profile } => &profile.runtime_path,
            _ => panic!("not a Wine launch"),
        }
    }

    fn game(provider: &str, platform: &str) -> Game {
        serde_json::from_value(serde_json::json!({
            "id": "g1", "title": "God of War", "sortTitle": "god of war",
            "provider": provider, "platform": platform, "sourceId": "1593500",
            "launchConfig": {"type": "wine", "profile": {"executable": "/Games/GoW.exe", "runtimePath": "/Wine/bin/wine"}},
            "artwork": {}, "favorite": false, "hidden": false, "dateAdded": "",
            "totalPlaytimeSeconds": 0, "achievements": []
        }))
        .expect("fixture")
    }

    #[test]
    fn a_steam_game_saves_with_the_current_play_wine() {
        // Regression: God of War kept .../orbit-wine/26.3.0/bin/wine after Orbit
        // Wine became an app bundle, and every settings save was refused.
        let stale = "/Orbit/orbit-wine/26.3.0/bin/wine";
        let play = PathBuf::from("/Orbit/Orbit Wine.app/Contents/MacOS/wine");
        let saved = config_with_runtime(wine(stale), Some(play.clone()));
        assert_eq!(runtime_of(&saved), play.to_str().unwrap());
        assert_eq!(runtime_of(&config_with_runtime(wine(stale), None)), stale);
    }

    #[test]
    fn only_windows_steam_games_have_a_play_runtime() {
        let repo = GameRepository::open_in_memory().expect("repo");
        for (provider, platform) in [
            ("manual", "windows"),
            ("steam", "macos"),
            ("astris", "nintendo-switch"),
        ] {
            let game = game(provider, platform);
            assert!(adapter(&game.provider).play_runtime(&repo, &game).is_none());
            assert_eq!(
                runtime_of(&play_config(&repo, &game, wine("/Wine/bin/wine"))),
                "/Wine/bin/wine"
            );
        }
    }
}
