//! FIFO queue for Steam game downloads. SteamCMD runs one download at a time;
//! the rest wait in order. The queue is saved in settings so it survives a
//! restart; restored items come back paused so nothing starts on its own.
//! Losing the network stops the running title and holds the queue; the
//! network monitor resumes it once the Mac is back online.
use crate::modules::settings::use_cases::storage::{DOWNLOAD_QUEUE, DOWNLOAD_SIZES};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::database::GameRepository;
use crate::models::GamePlatform;
use crate::modules::clients::adapters::steam::common::install::valid_app_id;
use crate::modules::clients::adapters::steam::windows::DownloadOutcome;
use crate::AppState;

pub const QUEUE_EVENT: &str = "download-queue-changed";
/// Upper bound so a corrupted settings row cannot grow the queue without limit.
const QUEUE_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QueueTaskKind {
    #[default]
    Download,
    Compress,
    Decompress,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedDownload {
    pub app_id: String,
    pub title: String,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub paused: bool,
    /// Repair Installation: Steam validates the installed files.
    #[serde(default)]
    pub repair: bool,
    /// Opt-in: compress the game folder once the download + install finish.
    #[serde(default)]
    pub compress: bool,
    /// Whether this entry downloads a game or runs standalone compression/decompression.
    #[serde(default)]
    pub kind: QueueTaskKind,
    /// Canonical game folder path for standalone `Compress`/`Decompress` queue entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_root: Option<String>,
    /// Optional Steam app id for artwork on standalone compression rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<String>,
    /// Target build platform (`macos` or `windows`); `None` falls back to
    /// automatic native-first selection for legacy persisted queue rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<GamePlatform>,
}

fn is_valid_item(item: &QueuedDownload) -> bool {
    match item.kind {
        QueueTaskKind::Download => valid_app_id(&item.app_id),
        QueueTaskKind::Compress | QueueTaskKind::Decompress => {
            item.app_id.starts_with("compress:")
                && item.target_root.as_deref().is_some_and(|root| {
                    let path = std::path::Path::new(root);
                    path.is_absolute()
                        && !path
                            .components()
                            .any(|part| matches!(part, std::path::Component::ParentDir))
                })
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadQueue {
    pub active: Option<QueuedDownload>,
    pub pending: VecDeque<QueuedDownload>,
    /// The Mac is offline: nothing starts until the network is back.
    #[serde(default)]
    pub waiting_for_network: bool,
}

impl DownloadQueue {
    fn position(&self, app_id: &str) -> Option<usize> {
        self.pending.iter().position(|item| item.app_id == app_id)
    }

    fn is_active(&self, app_id: &str) -> bool {
        self.active
            .as_ref()
            .is_some_and(|item| item.app_id == app_id)
    }

    /// Adds a title at the back. A paused copy already waiting is resumed in
    /// place instead of duplicated. Returns false when nothing changed.
    pub fn enqueue(&mut self, item: QueuedDownload) -> bool {
        if self.is_active(&item.app_id) {
            return false;
        }
        if let Some(index) = self.position(&item.app_id) {
            let waiting = &mut self.pending[index];
            let mut changed = waiting.paused;
            waiting.paused = false;
            if item.platform.is_some() && waiting.platform != item.platform {
                waiting.platform = item.platform;
                changed = true;
            }
            if waiting.compress != item.compress {
                waiting.compress = item.compress;
                changed = true;
            }
            if waiting.kind != item.kind {
                waiting.kind = item.kind;
                changed = true;
            }
            return changed;
        }
        if self.pending.len() >= QUEUE_LIMIT {
            return false;
        }
        self.pending.push_back(QueuedDownload {
            paused: false,
            ..item
        });
        true
    }

    /// Drops a waiting title. The active one is stopped through `cancel`.
    pub fn remove(&mut self, app_id: &str) -> bool {
        match self.position(app_id) {
            Some(index) => self.pending.remove(index).is_some(),
            None => false,
        }
    }

    /// Moves a waiting title to the front and clears its pause.
    pub fn move_to_front(&mut self, app_id: &str) -> bool {
        let Some(index) = self.position(app_id) else {
            return false;
        };
        let Some(mut item) = self.pending.remove(index) else {
            return false;
        };
        item.paused = false;
        self.pending.push_front(item);
        true
    }

    fn is_runnable_item(&self, item: &QueuedDownload) -> bool {
        !item.paused && (!self.waiting_for_network || item.kind != QueueTaskKind::Download)
    }

    /// Starts the first title that can run now. Local compression tasks can run
    /// even when the Mac is offline; Steam downloads wait for the network.
    pub fn take_next(&mut self) -> Option<QueuedDownload> {
        if self.active.is_some() {
            return None;
        }
        let index = self
            .pending
            .iter()
            .position(|item| self.is_runnable_item(item))?;
        let item = self.pending.remove(index)?;
        self.active = Some(item.clone());
        Some(item)
    }

    /// Clears the active slot. A paused title goes back to the front; one
    /// stopped by the network goes back unpaused, to resume on its own.
    pub fn finish_active(&mut self, outcome: Option<DownloadOutcome>) {
        let Some(mut item) = self.active.take() else {
            return;
        };
        match outcome {
            Some(DownloadOutcome::Paused) => {
                item.paused = true;
                self.pending.push_front(item);
            }
            Some(DownloadOutcome::Offline) => self.pending.push_front(item),
            _ => {}
        }
    }

    pub fn has_runnable(&self) -> bool {
        self.pending.iter().any(|item| self.is_runnable_item(item))
    }

    /// Something is downloading or will once the network allows it.
    pub fn has_work(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|item| item.kind == QueueTaskKind::Download)
            || self
                .pending
                .iter()
                .any(|item| !item.paused && item.kind == QueueTaskKind::Download)
    }

    /// Records the network state. Returns true when it changed.
    pub fn set_online(&mut self, online: bool) -> bool {
        let changed = self.waiting_for_network == online;
        self.waiting_for_network = !online;
        changed
    }

    /// The persisted form: everything still to do, all paused.
    fn saved(&self) -> Vec<QueuedDownload> {
        self.active
            .iter()
            .chain(self.pending.iter())
            .map(|item| QueuedDownload {
                paused: true,
                ..item.clone()
            })
            .collect()
    }

    fn restore(items: Vec<QueuedDownload>) -> Self {
        let mut queue = Self::default();
        for item in items.into_iter().filter(is_valid_item).take(QUEUE_LIMIT) {
            if queue.position(&item.app_id).is_none() {
                queue.pending.push_back(QueuedDownload {
                    paused: true,
                    ..item
                });
            }
        }
        queue
    }
}

static QUEUE: Mutex<DownloadQueue> = Mutex::new(DownloadQueue {
    active: None,
    pending: VecDeque::new(),
    waiting_for_network: false,
});
static WORKER: AtomicBool = AtomicBool::new(false);
static COMPRESSION_CANCEL: AtomicBool = AtomicBool::new(false);

/// Restores the saved queue once at startup.
pub fn restore(repo: &GameRepository) {
    let items = DOWNLOAD_QUEUE.get_or_default(repo);
    let mut queue = QUEUE.lock();
    let waiting = queue.waiting_for_network;
    *queue = DownloadQueue::restore(items);
    queue.waiting_for_network = waiting;
}

pub fn snapshot() -> DownloadQueue {
    QUEUE.lock().clone()
}

pub fn enqueue(app: &AppHandle, item: QueuedDownload) -> Result<(), String> {
    if !is_valid_item(&item) {
        return Err(match item.kind {
            QueueTaskKind::Download => "Steam app id must be a number".into(),
            QueueTaskKind::Compress | QueueTaskKind::Decompress => {
                "Invalid game folder for compression".into()
            }
        });
    }
    let changed = QUEUE.lock().enqueue(item);
    if changed {
        changed_queue(app);
    }
    ensure_worker(app);
    Ok(())
}

pub fn remove(app: &AppHandle, app_id: &str) {
    let (active_kind, removed_pending) = {
        let mut queue = QUEUE.lock();
        if queue.is_active(app_id) {
            (queue.active.as_ref().map(|item| item.kind), false)
        } else {
            (None, queue.remove(app_id))
        }
    };
    match active_kind {
        Some(QueueTaskKind::Download) => {
            COMPRESSION_CANCEL.store(true, Ordering::SeqCst);
            crate::modules::storage::adapters::steam::download::cancel_download();
        }
        Some(QueueTaskKind::Compress | QueueTaskKind::Decompress) => {
            COMPRESSION_CANCEL.store(true, Ordering::SeqCst);
        }
        None if removed_pending => {
            changed_queue(app);
        }
        None => {}
    }
}

/// Runs a waiting title next. A running download is paused and waits behind it.
pub fn start_now(app: &AppHandle, app_id: &str) {
    let (moved, pause_download) = {
        let mut queue = QUEUE.lock();
        let moved = queue.move_to_front(app_id);
        let pause_download = moved
            && queue
                .active
                .as_ref()
                .is_some_and(|item| item.kind == QueueTaskKind::Download);
        (moved, pause_download)
    };
    if !moved {
        return;
    }
    changed_queue(app);
    if pause_download {
        crate::modules::storage::adapters::steam::download::pause_download();
    }
    ensure_worker(app);
}

pub fn pause_active() {
    crate::modules::storage::adapters::steam::download::pause_download();
}

pub fn has_work() -> bool {
    QUEUE.lock().has_work()
}

/// Called by the network monitor when the Mac goes offline or comes back.
/// Offline stops the running title (it waits at the front, unpaused);
/// online starts the queue again. Steam resumes from its partial download.
pub fn network_changed(app: &AppHandle, online: bool) {
    let (changed, active) = {
        let mut queue = QUEUE.lock();
        (queue.set_online(online), queue.active.is_some())
    };
    if !changed {
        return;
    }
    changed_queue(app);
    if online {
        ensure_worker(app);
    } else if active {
        crate::modules::storage::adapters::steam::download::stop_for_network();
    }
}

pub fn is_queued(app_id: &str) -> bool {
    let queue = QUEUE.lock();
    queue.is_active(app_id) || queue.position(app_id).is_some()
}

/// Download sizes SteamCMD reported, keyed by app id.
pub fn download_sizes(repo: &GameRepository) -> std::collections::HashMap<String, i64> {
    DOWNLOAD_SIZES.get_or_default(repo)
}

pub fn forget_download_size(repo: &GameRepository, app_id: &str) {
    let mut sizes = download_sizes(repo);
    if sizes.remove(app_id).is_some() {
        let _ = DOWNLOAD_SIZES.save(repo, &sizes);
    }
}

fn record_download_size(repo: &GameRepository, app_id: &str, bytes: i64) {
    let mut sizes = download_sizes(repo);
    sizes.insert(app_id.to_string(), bytes);
    let _ = DOWNLOAD_SIZES.save(repo, &sizes);
}

fn changed_queue(app: &AppHandle) {
    let queue = snapshot();
    let state = app.state::<AppState>();
    let _ = DOWNLOAD_QUEUE.save(&*state.repo, &queue.saved());
    let _ = app.emit(QUEUE_EVENT, &queue);
}

fn ensure_worker(app: &AppHandle) {
    if !QUEUE.lock().has_runnable() {
        return;
    }
    if WORKER
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || run_worker(&app));
}

/// Drains runnable titles one at a time. O(n) over the queue per item.
fn run_worker(app: &AppHandle) {
    loop {
        let next = QUEUE.lock().take_next();
        let Some(item) = next else {
            // Steam for Mac stays only while a macOS download or game needs it.
            crate::modules::clients::use_cases::release::release_idle("steam-mac", None);
            WORKER.store(false, Ordering::SeqCst);
            // An enqueue may have landed between the take and the store.
            if QUEUE.lock().has_runnable()
                && WORKER
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                continue;
            }
            return;
        };
        changed_queue(app);
        let outcome = run_one(app, &item);
        QUEUE.lock().finish_active(outcome);
        changed_queue(app);
    }
}

fn run_one(app: &AppHandle, item: &QueuedDownload) -> Option<DownloadOutcome> {
    COMPRESSION_CANCEL.store(false, Ordering::SeqCst);
    if matches!(
        item.kind,
        QueueTaskKind::Compress | QueueTaskKind::Decompress
    ) {
        let root = item.target_root.as_deref()?;
        return crate::modules::compression::use_cases::job::run_queued_root(
            app,
            &item.app_id,
            &item.title,
            std::path::Path::new(root),
            item.kind == QueueTaskKind::Compress,
            &COMPRESSION_CANCEL,
        );
    }
    let state = app.state::<AppState>();
    let key = format!("steam:{}", item.app_id);
    // A macOS build comes from Steam for Mac, which a running Windows game
    // does not use. Orbit runs one container Steam client at a time; starting
    // the download's client would stop the one a running game needs.
    let native = match crate::modules::storage::adapters::steam::mac_download::resolve_native(
        &state.repo,
        &item.app_id,
        item.platform.clone(),
    ) {
        Ok(native) => native,
        Err(error) => {
            let _ = app.emit(
                "steam-download-progress",
                json!({ "key": key, "label": item.title, "done": true, "error": error }),
            );
            return None;
        }
    };
    let busy = state.sessions.get_active().is_some() || state.sessions.is_launching();
    let result = if busy && !native {
        Err("Close your game first. Downloads use Steam, which the game is using now.".into())
    } else {
        if !native {
            state.steam_library_sync.cancel();
        }
        crate::modules::storage::adapters::steam::upkeep::before_download(app, item);
        let result = crate::modules::storage::adapters::steam::download::download(
            app,
            &state.repo,
            &item.app_id,
            &item.title,
            native,
        );
        if !matches!(result, Ok(DownloadOutcome::Completed)) {
            let _ = crate::modules::storage::adapters::steam::upkeep::after_download(
                app,
                item,
                false,
                native,
                &COMPRESSION_CANCEL,
            );
        }
        result
    };
    match result {
        Ok(DownloadOutcome::Completed) => {
            if let Some(bytes) =
                crate::modules::storage::adapters::steam::download::last_download_total()
            {
                record_download_size(&state.repo, &item.app_id, bytes);
            }
            let registered = if native {
                crate::modules::storage::adapters::steam::mac_download::register(
                    &state.repo,
                    &item.app_id,
                )
            } else {
                crate::modules::storage::adapters::steam::download::register_download(
                    &state.repo,
                    &item.app_id,
                )
            };
            match registered {
                Ok(game_id) if !item.repair => {
                    select_installed_preference(&state.repo, &item.app_id, &game_id);
                }
                Ok(_) => {}
                Err(error) => {
                    eprintln!(
                        "[orbit] could not register download {}: {error}",
                        item.app_id
                    );
                }
            }
            let cancelled = crate::modules::storage::adapters::steam::upkeep::after_download(
                app,
                item,
                true,
                native,
                &COMPRESSION_CANCEL,
            );
            crate::modules::storage::use_cases::disk::invalidate();
            crate::modules::storage::use_cases::roots::forget_measurements();
            let _ = app.emit("steam-library-updated", ());
            if cancelled {
                let _ = app.emit(
                    "steam-download-progress",
                    json!({ "key": key, "label": item.title, "done": true, "stopped": true }),
                );
                Some(DownloadOutcome::Cancelled)
            } else {
                crate::modules::storage::adapters::steam::upkeep::emit_ready(app, item);
                Some(DownloadOutcome::Completed)
            }
        }
        Ok(outcome) => {
            let _ = app.emit(
                "steam-download-progress",
                json!({ "key": key, "label": item.title, "done": true, "stopped": true }),
            );
            Some(outcome)
        }
        // Steam fails in many ways when the network drops mid-step; while
        // offline that is a stop to resume, not an error to show.
        Err(_) if !crate::modules::storage::use_cases::network::online() => {
            let _ = app.emit(
                "steam-download-progress",
                json!({ "key": key, "label": item.title, "done": true, "stopped": true }),
            );
            Some(DownloadOutcome::Offline)
        }
        Err(error) => {
            let _ = app.emit(
                "steam-download-progress",
                json!({ "key": key, "label": item.title, "done": true, "error": error }),
            );
            None
        }
    }
}

/// Points `steam:<app_id>` at the newly downloaded installation so downloading
/// Windows alongside a broken macOS build (or vice versa) makes Play launch
/// the version the person just installed. O(1) lookup and write.
fn select_installed_preference(repo: &GameRepository, app_id: &str, game_id: &str) {
    let Ok(Some(game)) = repo.get_game(game_id) else {
        return;
    };
    let install_id = crate::modules::library::use_cases::listing::merge::installation_id(&game);
    let entry_id = format!("steam:{app_id}");
    let mut saved = repo
        .library_states()
        .ok()
        .and_then(|mut states| states.remove(&entry_id))
        .unwrap_or_default();
    saved.preferred_installation_id = Some(install_id);
    if let Err(error) = repo.save_library_state(&entry_id, &saved) {
        eprintln!("[orbit] could not save preferred installation for {app_id}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(app_id: &str) -> QueuedDownload {
        QueuedDownload {
            app_id: app_id.into(),
            title: format!("Game {app_id}"),
            cover_url: None,
            paused: false,
            repair: false,
            compress: false,
            kind: QueueTaskKind::Download,
            target_root: None,
            steam_app_id: None,
            platform: None,
        }
    }

    fn compress_item(root: &str, title: &str) -> QueuedDownload {
        QueuedDownload {
            app_id: format!("compress:{root}"),
            title: title.into(),
            cover_url: None,
            paused: false,
            repair: false,
            compress: false,
            kind: QueueTaskKind::Compress,
            target_root: Some(root.into()),
            steam_app_id: Some("3764200".into()),
            platform: None,
        }
    }

    fn ids(queue: &DownloadQueue) -> Vec<&str> {
        queue
            .pending
            .iter()
            .map(|item| item.app_id.as_str())
            .collect()
    }

    #[test]
    fn runs_titles_in_the_order_they_were_added() {
        let mut queue = DownloadQueue::default();
        assert!(queue.enqueue(item("10")));
        assert!(queue.enqueue(item("20")));
        assert!(!queue.enqueue(item("10")));
        assert_eq!(queue.take_next().unwrap().app_id, "10");
        assert!(queue.take_next().is_none(), "one download at a time");
        assert!(
            !queue.enqueue(item("10")),
            "the active title is not queued twice"
        );
        queue.finish_active(Some(DownloadOutcome::Completed));
        assert_eq!(queue.take_next().unwrap().app_id, "20");
    }

    #[test]
    fn removes_and_reorders_waiting_titles() {
        let mut queue = DownloadQueue::default();
        for id in ["1", "2", "3"] {
            queue.enqueue(item(id));
        }
        assert!(queue.move_to_front("3"));
        assert_eq!(ids(&queue), ["3", "1", "2"]);
        assert!(queue.remove("1"));
        assert!(!queue.remove("1"));
        assert_eq!(ids(&queue), ["3", "2"]);
    }

    #[test]
    fn a_paused_download_waits_at_the_front_until_resumed() {
        let mut queue = DownloadQueue::default();
        queue.enqueue(item("1"));
        queue.enqueue(item("2"));
        queue.take_next();
        queue.finish_active(Some(DownloadOutcome::Paused));
        assert_eq!(ids(&queue), ["1", "2"]);
        assert!(queue.pending[0].paused);
        assert_eq!(
            queue.take_next().unwrap().app_id,
            "2",
            "paused titles are skipped"
        );
        queue.finish_active(Some(DownloadOutcome::Completed));
        assert!(!queue.has_runnable());
        assert!(queue.enqueue(item("1")), "enqueueing again resumes it");
        assert_eq!(queue.take_next().unwrap().app_id, "1");
    }

    #[test]
    fn cancelled_and_failed_downloads_leave_the_queue() {
        let mut queue = DownloadQueue::default();
        queue.enqueue(item("1"));
        queue.take_next();
        queue.finish_active(Some(DownloadOutcome::Cancelled));
        queue.enqueue(item("2"));
        queue.take_next();
        queue.finish_active(None);
        assert!(queue.active.is_none());
        assert!(queue.pending.is_empty());
    }

    #[test]
    fn going_offline_holds_the_queue_and_requeues_the_active_title_unpaused() {
        let mut queue = DownloadQueue::default();
        queue.enqueue(item("1"));
        queue.enqueue(item("2"));
        queue.take_next();
        assert!(queue.set_online(false));
        assert!(!queue.set_online(false), "no change the second time");
        queue.finish_active(Some(DownloadOutcome::Offline));
        assert_eq!(ids(&queue), ["1", "2"]);
        assert!(!queue.pending[0].paused, "it resumes on its own");
        assert!(queue.take_next().is_none(), "nothing starts offline");
        assert!(!queue.has_runnable());
        assert!(queue.has_work(), "the probe keeps watching");
        assert!(queue.set_online(true));
        assert_eq!(queue.take_next().unwrap().app_id, "1");
    }

    #[test]
    fn paused_titles_alone_are_not_work_for_the_network_probe() {
        let mut queue = DownloadQueue::default();
        assert!(!queue.has_work());
        queue.enqueue(item("1"));
        queue.take_next();
        queue.finish_active(Some(DownloadOutcome::Paused));
        assert!(!queue.has_work());
    }

    #[test]
    fn a_restored_queue_is_paused_valid_and_unique() {
        let mut queue = DownloadQueue::default();
        queue.enqueue(item("1"));
        queue.enqueue(item("2"));
        queue.take_next();
        let mut saved = queue.saved();
        saved.push(item("../9"));
        saved.push(item("2"));
        let restored = DownloadQueue::restore(saved);
        assert_eq!(ids(&restored), ["1", "2"]);
        assert!(restored.pending.iter().all(|item| item.paused));
        assert!(restored.active.is_none());
    }

    #[test]
    fn switching_a_waiting_titles_platform_updates_the_queue_entry() {
        let mut queue = DownloadQueue::default();
        let mut mac_item = item("620");
        mac_item.platform = Some(GamePlatform::Macos);
        assert!(queue.enqueue(mac_item));
        assert_eq!(queue.pending[0].platform, Some(GamePlatform::Macos));

        let mut win_item = item("620");
        win_item.platform = Some(GamePlatform::Windows);
        assert!(
            queue.enqueue(win_item),
            "re-enqueueing with a different platform updates the waiting row"
        );
        assert_eq!(queue.pending.len(), 1);
        assert_eq!(queue.pending[0].platform, Some(GamePlatform::Windows));
    }

    #[test]
    fn compression_tasks_queue_alongside_downloads_and_run_even_when_offline() {
        let mut queue = DownloadQueue::default();
        let mut dl = item("570");
        dl.compress = true;
        assert!(queue.enqueue(dl));
        assert!(queue.enqueue(compress_item(
            "/Volumes/HDD/Orbit Games/steamapps/common/GameA",
            "Game A"
        )));
        assert_eq!(queue.pending.len(), 2);
        assert!(queue.pending[0].compress);
        assert_eq!(queue.pending[1].kind, QueueTaskKind::Compress);

        // Going offline holds the Steam download, but local compression can still run.
        queue.set_online(false);
        assert!(queue.has_runnable());
        let next = queue.take_next().unwrap();
        assert_eq!(next.kind, QueueTaskKind::Compress);
        queue.finish_active(Some(DownloadOutcome::Completed));
        assert!(queue.take_next().is_none(), "download waits for network");

        queue.set_online(true);
        let dl_next = queue.take_next().unwrap();
        assert_eq!(dl_next.app_id, "570");
        assert!(dl_next.compress);
    }
}
