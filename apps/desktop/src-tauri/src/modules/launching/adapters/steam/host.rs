//! Steam for Windows hosts its games' Wine sessions: the game's container gets
//! a signed-in Steam client first, then Steam starts the title.
use crate::modules::launching::structs::adapters::SteamWindowsHost;
use std::path::PathBuf;

use anyhow::{anyhow, Result};
use tauri::Emitter;

use crate::modules::clients::adapters::steam::common::install::valid_app_id;
use crate::modules::launching::ports::session::{LaunchReporter, WineHost};
use crate::modules::launching::structs::ports::HostedLaunch;
use crate::modules::launching::structs::ports::SessionHost;
use crate::modules::launching::structs::ports::WineLaunch;

use crate::modules::launching::adapters::steam::play;

impl WineHost for SteamWindowsHost {
    fn launch(
        &self,
        launch: WineLaunch<'_>,
        reporter: &dyn LaunchReporter,
    ) -> Result<HostedLaunch> {
        let WineLaunch {
            app,
            repo,
            game,
            mut profile,
            cancel,
        } = launch;
        let app_id = game
            .source_id
            .clone()
            .filter(|id| valid_app_id(id))
            .ok_or_else(|| anyhow!("This game's Steam id must be a number"))?;
        let preferences =
            crate::modules::auth::adapters::steam::account::preferences(repo).unwrap_or_default();
        reporter.step("container");
        let prefix =
            match play::play_environment(&profile, &app_id, cancel, &preferences, &mut |step| {
                reporter.step(step)
            }) {
                Ok(prefix) => prefix,
                Err(error) => {
                    reporter.failed(&error);
                    if let Err(err) = app.emit(
                        "game-session-error",
                        serde_json::json!({ "message": error }),
                    ) {
                        eprintln!("Could not emit game session error: {err}");
                    }
                    crate::modules::auth::adapters::steam::account::emit_status(app, repo);
                    return Err(anyhow!(error));
                }
            };
        let host = SessionHost {
            wine: PathBuf::from(&profile.runtime_path),
            prefix: prefix.clone(),
        };
        profile.shared_prefix = Some(prefix.to_string_lossy().into_owned());
        let process = play::start_title(&profile, &game.id, &app_id, cancel, &mut |step| {
            reporter.step(step)
        })
        .map_err(|error| anyhow!(error))?;
        Ok(HostedLaunch { process, host })
    }
}
