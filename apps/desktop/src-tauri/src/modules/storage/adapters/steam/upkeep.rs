//! What the download queue does around a Steam download besides downloading:
//! if a game folder is already compressed it is decompressed before Steam
//! patches it; after download finishes, a repair reruns install scripts, and an
//! opted-in download (`item.compress`) or previously compressed folder is
//! compressed cleanly in Stage 4 ("Compressing"). Failures are logged and never
//! fail the finished download.
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::modules::clients::adapters::steam::windows as steam_windows;
use crate::modules::compression::adapters::afsc;
use crate::modules::compression::use_cases::job;
use crate::modules::compression::use_cases::targets;
use crate::modules::compression::use_cases::tree::Direction;
use crate::modules::storage::adapters::steam::client_download as steam_client_download;
use crate::modules::storage::adapters::steam::install_script as steam_install_script;
use crate::modules::storage::use_cases::queue::QueuedDownload;
use crate::AppState;

const EMIT_EVERY: Duration = Duration::from_millis(250);

fn key(item: &QueuedDownload) -> String {
    format!("steam:{}", item.app_id)
}

/// Selects installed folders needing compression after a download:
/// all matching roots when the user opted in (`compress_requested`), otherwise
/// only folders previously tracked as compressed.
pub(crate) fn select_compressed_roots(
    compress_requested: bool,
    tracked: &BTreeSet<String>,
    roots: Vec<PathBuf>,
) -> Vec<PathBuf> {
    if compress_requested {
        return roots;
    }
    roots
        .into_iter()
        .filter(|root| tracked.contains(&root.to_string_lossy().into_owned()))
        .collect()
}

fn target_roots(app: &AppHandle, item: &QueuedDownload, include_new: bool) -> Vec<PathBuf> {
    let state = app.state::<AppState>();
    let Ok(entries) = crate::modules::library::use_cases::listing::entries(&state) else {
        return Vec::new();
    };
    let roots = targets::for_app(&entries, &item.app_id);
    let tracked = job::tracked_roots(&state.repo);
    select_compressed_roots(include_new, &tracked, roots)
        .into_iter()
        .filter(|root| afsc::volume_supported(root))
        .collect()
}

fn run_compression_step(
    app: &AppHandle,
    item: &QueuedDownload,
    roots: &[PathBuf],
    direction: Direction,
    phase: Option<&str>,
    message: Option<&str>,
    cancel: &AtomicBool,
) {
    let shown = Mutex::new(None::<Instant>);
    if let (Some(phase), Some(message)) = (phase, message) {
        let _ = app.emit(
            "steam-download-progress",
            json!({
                "key": key(item),
                "label": item.title,
                "done": false,
                "compress": item.compress || phase == "Compressing",
                "progress": {
                    "phase": phase,
                    "component": item.title,
                    "message": message,
                    "downloadedBytes": 0,
                    "totalBytes": 0,
                }
            }),
        );
    }
    job::apply_to(roots, direction, cancel, &|done, total| {
        let (Some(phase), Some(message)) = (phase, message) else {
            return;
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let mut at = shown.lock();
        if at.is_some_and(|at| at.elapsed() < EMIT_EVERY) && done != total {
            return;
        }
        *at = Some(Instant::now());
        let _ = app.emit(
            "steam-download-progress",
            json!({
                "key": key(item),
                "label": item.title,
                "done": false,
                "compress": item.compress || phase == "Compressing",
                "progress": {
                    "phase": phase,
                    "component": item.title,
                    "message": message,
                    "downloadedBytes": done,
                    "totalBytes": total,
                }
            }),
        );
    });
}

/// Before Steam writes: decompress an installed, compressed game so the
/// update patches plain files.
pub fn before_download(app: &AppHandle, item: &QueuedDownload) {
    let roots = target_roots(app, item, false);
    if !roots.is_empty() {
        let cancel = AtomicBool::new(false);
        run_compression_step(
            app,
            item,
            &roots,
            Direction::Decompress,
            Some("Installing"),
            Some("Preparing game files"),
            &cancel,
        );
    }
}

/// After Steam stops. A finished repair reruns install scripts; a finished
/// download with opt-in compression (or a previously compressed folder) runs
/// Stage 4 (`Compressing`); a stopped download re-compresses only already-tracked
/// folders quietly. Returns `true` if cancelled during post-download compression.
pub fn after_download(
    app: &AppHandle,
    item: &QueuedDownload,
    completed: bool,
    native: bool,
    cancel: &AtomicBool,
) -> bool {
    if completed && item.repair && !native {
        rerun_install_scripts(app, item);
    }
    let roots = target_roots(app, item, completed && item.compress);
    if !roots.is_empty() {
        let (phase, message) = if completed {
            (Some("Compressing"), Some("Compressing game files"))
        } else {
            (None, None)
        };
        run_compression_step(
            app,
            item,
            &roots,
            Direction::Compress,
            phase,
            message,
            cancel,
        );
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        let state = app.state::<AppState>();
        for root in &roots {
            if let Err(err) = job::record_root(&state.repo, root, true) {
                eprintln!(
                    "[orbit] could not record compressed root {}: {err}",
                    root.display()
                );
            }
        }
    }
    false
}

pub fn emit_ready(app: &AppHandle, item: &QueuedDownload) {
    let message = if item.repair { "Repaired" } else { "Installed" };
    let _ = app.emit(
        "steam-download-progress",
        json!({
            "key": key(item),
            "label": item.title,
            "done": true,
            "compress": item.compress,
            "progress": { "phase": "Ready", "component": item.title, "message": message }
        }),
    );
}

fn rerun_install_scripts(app: &AppHandle, item: &QueuedDownload) {
    let state = app.state::<AppState>();
    let Some(wine) = steam_windows::play_wine_binary(&state.repo) else {
        return;
    };
    let Ok((prefix, _)) = steam_client_download::container_paths(&item.app_id) else {
        return;
    };
    if !crate::modules::compatibility::adapters::wine::containers::layout::prefix_ready(&prefix) {
        return;
    }
    let Some(dir) = steam_client_download::client_install_dir(&item.app_id) else {
        return;
    };
    steam_install_script::forget(&prefix);
    let mut progress = |step: &str| {
        let (_, detail) = crate::modules::launching::use_cases::progress::split_step(step);
        crate::modules::storage::adapters::steam::download::emit_game_progress(
            app,
            &key(item),
            &item.title,
            json!({
                "phase": "Installing",
                "component": item.title,
                "message": detail.unwrap_or("Running setup steps"),
            }),
        );
    };
    steam_install_script::run_pending(&wine, &prefix, &dir, &AtomicBool::new(false), &mut progress);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upkeep_compresses_opted_in_downloads_or_previously_tracked_roots_only() {
        let a = PathBuf::from("/Volumes/HDD/SteamLibrary/steamapps/common/GameA");
        let b = PathBuf::from("/Volumes/HDD/SteamLibrary/steamapps/common/GameB");
        let mut tracked = BTreeSet::new();
        tracked.insert(a.to_string_lossy().into_owned());

        assert_eq!(
            select_compressed_roots(false, &tracked, vec![a.clone(), b.clone()]),
            vec![a.clone()]
        );
        assert_eq!(
            select_compressed_roots(true, &BTreeSet::new(), vec![a.clone(), b.clone()]),
            vec![a, b]
        );
    }
}
