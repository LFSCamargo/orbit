use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::Command;

use crate::models::{Game, LaunchConfiguration};
use crate::modules::launching::use_cases::context::LaunchContext;
use crate::utils::paths::resolve_switch_base_launch_path;

pub fn launch_game(game: &Game, ctx: &LaunchContext) -> Result<()> {
    spawn_screen_watchers(game, ctx);

    launch_configuration(&game.launch_config)
}

fn spawn_screen_watchers(game: &Game, ctx: &LaunchContext) {
    let names = crate::modules::library::use_cases::launch_rules::screen_watchers(game);
    if names.is_empty() {
        return;
    }
    ctx.spawn_fullscreen_watchers(names.iter().map(String::as_str));
}

pub fn launch_configuration(config: &LaunchConfiguration) -> Result<()> {
    match config {
        LaunchConfiguration::Wine { .. } => bail!("Wine requires an owned runtime session"),
        LaunchConfiguration::OpenFile {
            file_path,
            application_path,
        } => launch_open_file(file_path, application_path.as_deref())?,
        LaunchConfiguration::OpenApplication {
            application_path,
            arguments,
        } => {
            #[cfg(target_os = "macos")]
            {
                let mut cmd = Command::new("open");
                cmd.arg(application_path);
                if let Some(args) = arguments {
                    if !args.is_empty() {
                        cmd.arg("--args");
                        cmd.args(args);
                    }
                }
                let status = cmd.status().context("Failed to open application")?;
                if !status.success() {
                    bail!("open exited with {status}");
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (application_path, arguments);
                bail!("open-application launching is only implemented for macOS in this MVP");
            }
        }
        LaunchConfiguration::OpenUrl { url } => {
            open_url(url)?;
        }
        LaunchConfiguration::Steam { app_id } => {
            crate::modules::launching::adapters::steam::mac::run_game(app_id)?
        }
        LaunchConfiguration::CustomCommand {
            executable,
            arguments,
        } => {
            let status = Command::new(executable)
                .args(arguments)
                .status()
                .with_context(|| format!("Failed to spawn {executable}"))?;
            if !status.success() {
                bail!("custom command exited with {status}");
            }
        }
    }
    Ok(())
}

fn launch_open_file(file_path: &str, application_path: Option<&str>) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let resolved = resolve_switch_base_launch_path(Path::new(file_path))
            .map_err(|error| anyhow::anyhow!(error))?;
        if !resolved.is_file() {
            bail!("Game file not found: {file_path}");
        }

        let launch_path = resolved.to_string_lossy().into_owned();

        let emulator = crate::modules::compatibility::use_cases::emulators::for_file(&resolved)
            .and_then(|emulator| emulator.app_path());
        let status = if let Some(emulator) = emulator {
            Command::new("open")
                .arg("-a")
                .arg(&emulator)
                .arg(&launch_path)
                .status()
                .context("Failed to open the game in its emulator")?
        } else if let Some(app) = application_path {
            Command::new("open")
                .args(["-a", app])
                .arg(&launch_path)
                .status()
                .context("Failed to open file with application")?
        } else {
            Command::new("open")
                .arg(&launch_path)
                .status()
                .context("Failed to open file")?
        };

        if !status.success() {
            bail!("open exited with {status}");
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (file_path, application_path);
        bail!("open-file launching is only implemented for macOS in this MVP");
    }
}

pub(crate) fn open_url(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg(url)
            .status()
            .context("Failed to open URL")?;
        if !status.success() {
            bail!("open exited with {status}");
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let status = Command::new("cmd")
            .args(["/C", "start", "", url])
            .status()
            .context("Failed to open URL")?;
        if !status.success() {
            bail!("start exited with {status}");
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let status = Command::new("xdg-open")
            .arg(url)
            .status()
            .context("Failed to open URL")?;
        if !status.success() {
            bail!("xdg-open exited with {status}");
        }
        Ok(())
    }
}
