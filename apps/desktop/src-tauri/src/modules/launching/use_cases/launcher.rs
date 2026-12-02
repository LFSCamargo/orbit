use anyhow::{bail, Context, Result};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::models::{Game, LaunchConfiguration};
use crate::modules::launching::use_cases::context::LaunchContext;
use crate::utils::paths::resolve_switch_base_launch_path;

/// Script and installer extensions that must never be launched via `OpenFile`.
const BLOCKED_OPEN_FILE_EXTENSIONS: &[&str] = &[
    "command",
    "sh",
    "bash",
    "zsh",
    "csh",
    "fish",
    "scpt",
    "scptd",
    "applescript",
    "osa",
    "terminal",
    "workflow",
    "pkg",
    "mpkg",
    "dmg",
    "py",
    "rb",
    "pl",
    "js",
    "mjs",
    "cjs",
    "jar",
    "bat",
    "cmd",
    "ps1",
    "vbs",
    "hta",
];

fn validate_absolute_no_traversal(raw: &str, label: &str) -> Result<PathBuf> {
    if raw.is_empty() || raw.contains('\0') || raw.starts_with('-') {
        bail!("Invalid {label}");
    }
    let path = Path::new(raw);
    if !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        bail!("{label} must be an absolute path without '..'");
    }
    Ok(path.to_path_buf())
}

fn validate_app_bundle_path(raw: &str, label: &str) -> Result<PathBuf> {
    let path = validate_absolute_no_traversal(raw, label)?;
    let is_app = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
    if !is_app {
        bail!("{label} must point to a .app application bundle");
    }
    Ok(path)
}

pub fn validate_open_url(url: &str) -> Result<()> {
    if url.is_empty()
        || url.starts_with('-')
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        bail!("Launch URL is invalid");
    }
    let parsed = reqwest::Url::parse(url).context("Launch URL is invalid")?;
    if !matches!(parsed.scheme(), "https" | "steam") {
        bail!("Only https:// and steam:// launch URLs are allowed");
    }
    Ok(())
}

/// Validate launch configurations at both IPC save time and launch time.
pub fn validate_launch_configuration(config: &LaunchConfiguration) -> Result<()> {
    match config {
        LaunchConfiguration::Wine { .. } => Ok(()),
        LaunchConfiguration::Steam { app_id } => {
            if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
                bail!("Invalid Steam app id");
            }
            Ok(())
        }
        LaunchConfiguration::OpenUrl { url } => validate_open_url(url),
        LaunchConfiguration::OpenApplication {
            application_path,
            arguments,
        } => {
            validate_app_bundle_path(application_path, "Application path")?;
            if let Some(args) = arguments {
                if args.iter().any(|arg| arg.contains('\0')) {
                    bail!("Launch arguments contain an invalid NUL character");
                }
            }
            Ok(())
        }
        LaunchConfiguration::OpenFile {
            file_path,
            application_path,
        } => {
            let file = validate_absolute_no_traversal(file_path, "Game file path")?;
            if let Some(ext) = file.extension().and_then(|e| e.to_str()) {
                if BLOCKED_OPEN_FILE_EXTENSIONS
                    .iter()
                    .any(|blocked| ext.eq_ignore_ascii_case(blocked))
                {
                    bail!("Executable script or installer files cannot be launched directly");
                }
            }
            if let Some(app) = application_path {
                validate_app_bundle_path(app, "Application path")?;
            }
            Ok(())
        }
        LaunchConfiguration::CustomCommand { .. } => {
            bail!("Arbitrary custom commands are not supported for security reasons")
        }
    }
}

pub fn launch_game(game: &Game, ctx: &LaunchContext) -> Result<()> {
    validate_launch_configuration(&game.launch_config)?;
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
    validate_launch_configuration(config)?;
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
                let canonical = Path::new(application_path)
                    .canonicalize()
                    .with_context(|| format!("Application not found: {application_path}"))?;
                if !canonical.is_dir()
                    || !canonical
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
                {
                    bail!("Application path must resolve to a .app bundle");
                }
                let mut cmd = Command::new("open");
                cmd.arg(&canonical);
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
        LaunchConfiguration::CustomCommand { .. } => {
            bail!("Arbitrary custom commands are not supported for security reasons");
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
        if let Some(ext) = resolved.extension().and_then(|e| e.to_str()) {
            if BLOCKED_OPEN_FILE_EXTENSIONS
                .iter()
                .any(|blocked| ext.eq_ignore_ascii_case(blocked))
            {
                bail!("Executable script or installer files cannot be launched directly");
            }
        }

        let launch_path = resolved.to_string_lossy().into_owned();

        let emulator = crate::modules::compatibility::use_cases::emulators::for_file(&resolved)
            .and_then(|emulator| emulator.app_path());
        let status = if let Some(emulator) = emulator {
            Command::new("open")
                .arg("-a")
                .arg(&emulator)
                .arg("--")
                .arg(&launch_path)
                .status()
                .context("Failed to open the game in its emulator")?
        } else if let Some(app) = application_path {
            let canonical_app = Path::new(app)
                .canonicalize()
                .with_context(|| format!("Application not found: {app}"))?;
            if !canonical_app.is_dir()
                || !canonical_app
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
            {
                bail!("Application path must resolve to a .app bundle");
            }
            Command::new("open")
                .arg("-a")
                .arg(&canonical_app)
                .arg("--")
                .arg(&launch_path)
                .status()
                .context("Failed to open file with application")?
        } else {
            Command::new("open")
                .arg("--")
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
    validate_open_url(url)?;
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg("--")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_custom_command_and_unsafe_urls_and_paths() {
        assert!(
            validate_launch_configuration(&LaunchConfiguration::CustomCommand {
                executable: "/bin/sh".into(),
                arguments: vec!["-c".into(), "id".into()],
            })
            .is_err()
        );

        assert!(validate_open_url("file:///etc/passwd").is_err());
        assert!(validate_open_url("smb://evil/share").is_err());
        assert!(validate_open_url("javascript:alert(1)").is_err());
        assert!(validate_open_url("-a /Applications/Calculator.app").is_err());
        assert!(validate_open_url("https://www.xbox.com/play").is_ok());
        assert!(validate_open_url("steam://rungameid/12345").is_ok());

        assert!(
            validate_launch_configuration(&LaunchConfiguration::OpenApplication {
                application_path: "/bin/sh".into(),
                arguments: None,
            })
            .is_err()
        );
        assert!(
            validate_launch_configuration(&LaunchConfiguration::OpenApplication {
                application_path: "/Applications/../Evil.app".into(),
                arguments: None,
            })
            .is_err()
        );
        assert!(
            validate_launch_configuration(&LaunchConfiguration::OpenApplication {
                application_path: "/Applications/Game.app".into(),
                arguments: Some(vec!["--fullscreen".into()]),
            })
            .is_ok()
        );

        assert!(
            validate_launch_configuration(&LaunchConfiguration::OpenFile {
                file_path: "/tmp/pwn.command".into(),
                application_path: None,
            })
            .is_err()
        );
        assert!(
            validate_launch_configuration(&LaunchConfiguration::OpenFile {
                file_path: "/Games/Zelda.nsp".into(),
                application_path: Some("/Applications/Astris.app".into()),
            })
            .is_ok()
        );
    }
}
