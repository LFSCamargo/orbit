//! Single background metadata job; ownership and account changes always win.
use crate::modules::library::adapters::steam::catalog::SteamCatalogEntry;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tauri::{AppHandle, Emitter, Manager};

struct Job(Arc<AtomicBool>);
impl Job {
    fn claim(busy: &Arc<AtomicBool>) -> Option<Self> {
        busy.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Self(busy.clone()))
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// O(n) indexed merge, capped by the 2,000-entry catalog contract.
fn merge_metadata(
    current: Vec<SteamCatalogEntry>,
    hydrated: Vec<SteamCatalogEntry>,
) -> Vec<SteamCatalogEntry> {
    let mut by_id: HashMap<_, _> = hydrated
        .into_iter()
        .map(|entry| (entry.app_id.clone(), entry))
        .collect();
    let mut merged: Vec<_> = current
        .into_iter()
        .map(|mut entry| {
            if let Some(details) = by_id.remove(&entry.app_id) {
                entry.title = details.title;
                entry.description = details.description;
                entry.cover_url = details.cover_url;
                entry.hero_url = details.hero_url;
                entry.minimum_requirements = details.minimum_requirements;
                entry.recommended_requirements = details.recommended_requirements;
                entry.proton_tier = details.proton_tier;
                entry.app_type = details.app_type;
                entry.controller_support = details.controller_support.or(entry.controller_support);
                entry.last_hydrated_at = details.last_hydrated_at;
            }
            entry
        })
        .collect();
    for leftover in by_id.into_values() {
        if merged.len() >= 2_000 {
            break;
        }
        if crate::modules::library::adapters::steam::catalog::is_placeholder_title(
            &leftover.title,
            &leftover.app_id,
        ) && crate::modules::library::adapters::steam::catalog::is_thin_description(
            leftover.description.as_deref(),
        ) {
            continue;
        }
        merged.push(leftover);
    }
    merged
}

pub fn schedule(
    app: AppHandle,
    mut entries: Vec<SteamCatalogEntry>,
    key: Option<String>,
    installed: HashSet<String>,
    favorites: HashSet<String>,
    force: bool,
    account: Option<String>,
) {
    let state = app.state::<crate::AppState>();
    if state.sessions.get_active().is_some() || state.sessions.is_launching() {
        return;
    }
    let Some(job) = Job::claim(&state.steam_catalog_job) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let _job = job;
        if !crate::modules::library::adapters::steam::catalog::hydrate(
            &mut entries,
            key.as_deref(),
            &installed,
            &favorites,
            force,
        )
        .await
        {
            return;
        }
        let cloned = app.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            let state = cloned.state::<crate::AppState>();
            if state.sessions.get_active().is_some() || state.sessions.is_launching() {
                return Ok(false);
            }
            if crate::modules::auth::adapters::steam::account::stored_account(&state.repo)?
                != account
            {
                return Ok(false);
            }
            let current =
                crate::modules::library::adapters::steam::windows_library::stored_entries(
                    &state.repo,
                )?;
            crate::modules::library::adapters::steam::windows_library::save_library(
                &state.repo,
                &merge_metadata(current, entries),
            )?;
            Ok::<_, String>(true)
        })
        .await;
        match result {
            Ok(Ok(true)) => {
                if let Err(error) = app.emit("steam-library-updated", ()) {
                    eprintln!("Steam library notification failed: {error}");
                }
            }
            Ok(Ok(false)) => {}
            _ => {
                if let Err(error) = app.emit("steam-library-error", "Steam library details could not be saved. Your owned library is still available.") { eprintln!("Steam library notification failed: {error}"); }
            }
        }
    });
}

/// Fills the owned catalog's missing store metadata in the background without blocking IPC.
pub fn hydrate_if_needed(app: &AppHandle) {
    let state = tauri::Manager::state::<crate::AppState>(app);
    if state.steam_catalog_job.load(Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = tauri::Manager::state::<crate::AppState>(&app);
        if state.steam_catalog_job.load(Ordering::Relaxed) {
            return;
        }
        let Ok(account) =
            crate::modules::auth::adapters::steam::account::stored_account(&state.repo)
        else {
            return;
        };
        let Ok(entries) =
            crate::modules::library::adapters::steam::windows_library::stored_entries(&state.repo)
        else {
            return;
        };
        let paths = crate::modules::auth::adapters::steam::account::preferences(&state.repo)
            .map(|prefs| prefs.additional_library_paths)
            .unwrap_or_default();
        let installed =
            crate::modules::clients::adapters::steam::windows::installed_app_ids(&entries, &paths);
        let entries = crate::modules::library::adapters::steam::catalog::include_installed(
            entries, &installed,
        );
        if !crate::modules::library::adapters::steam::catalog::catalog_needs_hydrate(&entries) {
            return;
        }
        let key = crate::modules::settings::use_cases::general::steamgriddb_api_key(&state.repo);
        schedule(
            app.clone(),
            entries,
            key,
            installed,
            Default::default(),
            false,
            account,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn background_metadata_never_restores_removed_games_or_old_playtime() {
        let mut current = SteamCatalogEntry::from_app_id("1593500").unwrap();
        current.playtime_seconds = 600;
        let mut hydrated = current.clone();
        hydrated.playtime_seconds = 0;
        hydrated.description = Some("New details".into());
        let removed = SteamCatalogEntry::from_app_id("570").unwrap();
        let merged = merge_metadata(vec![current], vec![hydrated, removed]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].playtime_seconds, 600);
        assert_eq!(merged[0].description.as_deref(), Some("New details"));
    }
    #[test]
    fn hydrated_extra_library_titles_are_kept_after_owned_snapshot_changes() {
        let current = SteamCatalogEntry::from_app_id("1593500").unwrap();
        let leftover = SteamCatalogEntry {
            app_id: "447040".into(),
            title: "Watch_Dogs 2".into(),
            description: Some(
                "Play as a brilliant young hacker, and make your own history in a vibrant, open world."
                    .into(),
            ),
            last_hydrated_at: Some(chrono::Utc::now().to_rfc3339()),
            ..SteamCatalogEntry::default()
        };
        let merged = merge_metadata(vec![current], vec![leftover]);
        assert!(merged.iter().any(|entry| entry.app_id == "447040"));
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn only_one_metadata_job_can_run_and_drop_releases_it() {
        let busy = Arc::new(AtomicBool::new(false));
        let first = Job::claim(&busy).unwrap();
        assert!(Job::claim(&busy).is_none());
        drop(first);
        assert!(Job::claim(&busy).is_some());
    }
}
