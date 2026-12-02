//! Per-game transparent compression on APFS.
//! Standalone compression requests are queued through the shared download/activity
//! queue (`storage::use_cases::queue`) so active and pending jobs appear live in
//! the Downloads sidebar and never clash with concurrent downloads.
use crate::modules::settings::use_cases::compression::COMPRESSION;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use super::targets::{self, Target};
use super::tree::{Direction, Totals};
use crate::database::GameRepository;
use crate::modules::clients::adapters::steam::windows::DownloadOutcome;
use crate::modules::compression::adapters;
use crate::modules::library::use_cases::listing::merge::LibraryEntry;
use crate::modules::storage::use_cases::queue::{
    self as download_queue, QueueTaskKind, QueuedDownload,
};
use crate::AppState;

pub const EVENT: &str = "game-compression-progress";
const EMIT_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressionStatus {
    pub enabled: bool,
    pub running: bool,
    /// True while compressing, false while decompressing.
    pub compressing: bool,
    pub games_done: u32,
    pub games_total: u32,
    pub current_title: Option<String>,
    pub bytes_done: u64,
    pub bytes_total: u64,
    /// Disk space saved (negative while decompressing gives it back).
    pub saved_bytes: i64,
    pub skipped_games: u32,
    pub error: Option<String>,
    pub compressed_roots: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressionTarget {
    pub root: String,
    pub compressed: bool,
    pub codec: String,
    pub filesystem_independent: bool,
    pub ready: bool,
    pub setup_hint: Option<String>,
}

static STATUS: Mutex<Option<CompressionStatus>> = Mutex::new(None);
/// One game folder at a time, shared across queued compression and download upkeep.
static FOLDER: Mutex<()> = Mutex::new(());

pub fn tracked_roots(repo: &GameRepository) -> BTreeSet<String> {
    COMPRESSION
        .get(repo)
        .map(|setting| setting.compressed_roots)
        .unwrap_or_default()
}

pub fn status(repo: &GameRepository) -> CompressionStatus {
    let mut status = STATUS.lock().clone().unwrap_or_default();
    let setting = COMPRESSION.get(repo).unwrap_or_default();
    status.enabled = false;
    status.compressed_roots = setting.compressed_roots.into_iter().collect();
    status
}

pub fn record_root(
    repo: &GameRepository,
    root: &Path,
    compressed: bool,
) -> Result<Vec<String>, String> {
    let mut setting = COMPRESSION.get(repo).unwrap_or_default();
    let key = root
        .canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned();
    if compressed {
        setting.compressed_roots.insert(key);
    } else {
        setting.compressed_roots.remove(&key);
    }
    COMPRESSION.save(repo, &setting)?;
    Ok(setting.compressed_roots.into_iter().collect())
}

pub fn target_info(
    repo: &GameRepository,
    entries: &[LibraryEntry],
    path: &str,
) -> Option<CompressionTarget> {
    let target = targets::resolve_target(entries, path)?;
    let root = target.root.to_string_lossy().into_owned();
    if !adapters::afsc::volume_supported(&target.root) {
        return None;
    }
    let compressed = tracked_roots(repo).contains(&root);
    Some(CompressionTarget {
        root,
        compressed,
        codec: "apfs".into(),
        filesystem_independent: false,
        ready: true,
        setup_hint: None,
    })
}

fn publish(app: &AppHandle, status: &CompressionStatus) {
    *STATUS.lock() = Some(status.clone());
    let _ = app.emit(EVENT, status);
}

fn playing_target(app: &AppHandle, target: &Target) -> bool {
    let state = app.state::<AppState>();
    state
        .sessions
        .get_active()
        .is_some_and(|session| target.game_ids.contains(&session.game_id))
}

fn format_saved(bytes: i64) -> String {
    let positive = bytes.max(0) as f64;
    if positive >= 1_000_000_000.0 {
        format!("{:.1} GB", positive / 1_000_000_000.0)
    } else if positive >= 1_000_000.0 {
        format!("{:.1} MB", positive / 1_000_000.0)
    } else if positive >= 1_000.0 {
        format!("{:.0} KB", positive / 1_000.0)
    } else {
        format!("{} B", bytes.max(0))
    }
}

/// Validates and enqueues a single-game compression or decompression job into
/// the shared activity queue. Runs immediately if the queue is idle, or waits as
/// `Queued for compressing` behind active downloads/compressions.
pub fn enqueue_root(
    app: &AppHandle,
    path: &str,
    compress: bool,
) -> Result<CompressionStatus, String> {
    let state = app.state::<AppState>();
    let entries = crate::modules::library::use_cases::listing::entries(&state)
        .map_err(|err| err.to_string())?;
    let target = targets::resolve_target(&entries, path)
        .ok_or_else(|| "Selected folder is not an installed game.".to_string())?;
    if playing_target(app, &target) {
        return Err("Close this game before changing its compression.".into());
    }
    if !adapters::afsc::volume_supported(&target.root) {
        return Err("Game compression requires an APFS drive.".into());
    }
    let root_str = target.root.to_string_lossy().into_owned();
    let cover_url = target
        .app_id
        .as_deref()
        .map(crate::modules::library::adapters::steam::catalog::cover_url);
    let item = QueuedDownload {
        app_id: format!("compress:{root_str}"),
        title: target.title,
        cover_url,
        paused: false,
        repair: false,
        compress: false,
        kind: if compress {
            QueueTaskKind::Compress
        } else {
            QueueTaskKind::Decompress
        },
        target_root: Some(root_str),
        steam_app_id: target.app_id,
        platform: None,
    };
    download_queue::enqueue(app, item)?;
    Ok(status(&state.repo))
}

/// Runs one queued single-game compression or decompression job, emitting live
/// progress to both `steam-download-progress` (Downloads activity sidebar) and
/// `game-compression-progress` (query cache refresh).
pub fn run_queued_root(
    app: &AppHandle,
    task_key: &str,
    title: &str,
    root: &Path,
    compress: bool,
    cancel: &AtomicBool,
) -> Option<DownloadOutcome> {
    let state = app.state::<AppState>();
    let direction = if compress {
        Direction::Compress
    } else {
        Direction::Decompress
    };
    let step_message = if compress {
        "Compressing game files"
    } else {
        "Decompressing game files"
    };

    // Guard against launching the game while waiting in queue.
    if let Ok(entries) = crate::modules::library::use_cases::listing::entries(&state) {
        if let Some(target) = targets::resolve_target(&entries, &root.to_string_lossy()) {
            if playing_target(app, &target) {
                let err = "Close this game before changing its compression.".to_string();
                let _ = app.emit(
                    "steam-download-progress",
                    json!({ "key": task_key, "label": title, "done": true, "error": err }),
                );
                return None;
            }
        }
    }

    let mut current = CompressionStatus {
        enabled: false,
        running: true,
        compressing: compress,
        games_total: 1,
        current_title: Some(title.to_string()),
        compressed_roots: tracked_roots(&state.repo).into_iter().collect(),
        ..Default::default()
    };
    publish(app, &current);
    let _ = app.emit(
        "steam-download-progress",
        json!({
            "key": task_key,
            "label": title,
            "done": false,
            "progress": {
                "phase": "Compressing",
                "component": title,
                "message": step_message,
                "downloadedBytes": 0,
                "totalBytes": 0,
            }
        }),
    );

    let shown = Mutex::new((current.clone(), None::<Instant>));
    let result = {
        let _folder = FOLDER.lock();
        adapters::apply_root(root, direction, cancel, &|done, total| {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut guard = shown.lock();
            let first = guard.1.is_none();
            if first || guard.1.is_some_and(|at| at.elapsed() >= EMIT_EVERY) || done == total {
                guard.0.bytes_done = done;
                guard.0.bytes_total = total;
                guard.1 = Some(Instant::now());
                publish(app, &guard.0);
                let _ = app.emit(
                    "steam-download-progress",
                    json!({
                        "key": task_key,
                        "label": title,
                        "done": false,
                        "progress": {
                            "phase": "Compressing",
                            "component": title,
                            "message": step_message,
                            "downloadedBytes": done,
                            "totalBytes": total,
                        }
                    }),
                );
            }
        })
    };

    if cancel.load(Ordering::Relaxed) {
        current.running = false;
        current.current_title = None;
        current.compressed_roots = tracked_roots(&state.repo).into_iter().collect();
        publish(app, &current);
        let _ = app.emit(
            "steam-download-progress",
            json!({ "key": task_key, "label": title, "done": true, "stopped": true }),
        );
        return Some(DownloadOutcome::Cancelled);
    }

    match result {
        Ok((totals, first_err)) => {
            if totals.changed_files == 0 && totals.failed_files > 0 {
                let err_msg = first_err
                    .unwrap_or_else(|| "Could not compress files in this game folder.".to_string());
                current.running = false;
                current.current_title = None;
                current.error = Some(err_msg.clone());
                current.compressed_roots = tracked_roots(&state.repo).into_iter().collect();
                publish(app, &current);
                let _ = app.emit(
                    "steam-download-progress",
                    json!({ "key": task_key, "label": title, "done": true, "error": err_msg }),
                );
                return None;
            }
            let saved = totals.saved();
            current.saved_bytes = saved;
            current.games_done = 1;
            if let Ok(roots) = record_root(&state.repo, root, compress) {
                current.compressed_roots = roots;
            }
            current.running = false;
            current.current_title = None;
            publish(app, &current);
            crate::modules::storage::use_cases::disk::invalidate();
            crate::modules::storage::use_cases::roots::forget_measurements();
            let ready_msg = if compress {
                if saved > 0 {
                    format!("Compressed · Saved {}", format_saved(saved))
                } else {
                    "Compressed".to_string()
                }
            } else {
                "Decompressed".to_string()
            };
            let _ = app.emit(
                "steam-download-progress",
                json!({
                    "key": task_key,
                    "label": title,
                    "done": true,
                    "progress": {
                        "phase": "Ready",
                        "component": title,
                        "message": ready_msg,
                    }
                }),
            );
            Some(DownloadOutcome::Completed)
        }
        Err(error) => {
            current.running = false;
            current.current_title = None;
            current.error = Some(error.clone());
            current.compressed_roots = tracked_roots(&state.repo).into_iter().collect();
            publish(app, &current);
            let _ = app.emit(
                "steam-download-progress",
                json!({ "key": task_key, "label": title, "done": true, "error": error }),
            );
            None
        }
    }
}

/// Compresses or decompresses one title's folders for the download queue.
/// `progress(done, total)` reports bytes. Errors are logged, never fatal.
pub fn apply_to(
    roots: &[PathBuf],
    direction: Direction,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Totals {
    let mut sum = Totals::default();
    for root in roots {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let _folder = FOLDER.lock();
        match adapters::apply_root(root, direction, cancel, progress) {
            Ok((totals, _)) => sum.add(totals),
            Err(error) => eprintln!("[orbit] compression of {} stopped: {error}", root.display()),
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn per_game_roots_are_tracked_independently_and_legacy_settings_stay_readable() {
        let dir = std::env::temp_dir().join(format!("orbit-job-roots-{}", uuid::Uuid::new_v4()));
        let game = dir.join("GameA");
        std::fs::create_dir_all(&game).unwrap();
        let canonical = game.canonicalize().unwrap();
        let repo = GameRepository::open_in_memory().unwrap();

        // Legacy setting shape without `compressedRoots` keeps reading cleanly.
        repo.set_setting(COMPRESSION.key, &json!({ "enabled": true }))
            .unwrap();
        assert!(tracked_roots(&repo).is_empty());

        let tracked = record_root(&repo, &game, true).unwrap();
        assert_eq!(tracked, vec![canonical.to_string_lossy().into_owned()]);
        assert_eq!(status(&repo).compressed_roots, tracked);
        assert!(!status(&repo).enabled);

        record_root(&repo, &game, false).unwrap();
        assert!(tracked_roots(&repo).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
