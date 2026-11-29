use crate::modules::library::use_cases::filtering::{self, LibraryFilter, Sort, View};
use crate::modules::library::use_cases::listing::{
    self,
    merge::{self as library, EntryState, LibraryEntry},
};
use crate::modules::library::use_cases::pagination::{self, Page, PageRequest};
use crate::modules::library::use_cases::search;
use crate::AppState;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryQuery {
    pub query: Option<String>,
    pub view: Option<String>,
    pub sort: Option<String>,
    pub platform: Option<String>,
    pub cursor: Option<usize>,
    pub limit: Option<usize>,
    /// Adds unsaved Game Pass cloud titles (Library and Search only).
    pub include_cloud_catalog: Option<bool>,
}
#[tauri::command]
pub async fn list_library_entries(
    app: AppHandle,
    query: LibraryQuery,
) -> Result<Page<LibraryEntry>, String> {
    let hydrate = app.clone();
    let page = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let term = query.query.unwrap_or_default();
        search::validate_query(&term)?;
        let include_cloud_catalog = query.include_cloud_catalog.unwrap_or(false);
        let filter = LibraryFilter {
            term: &term,
            view: View::parse(query.view.as_deref()),
            platform: query.platform.as_deref(),
            include_cloud_catalog,
        };
        let mut entries: Vec<_> = listing::entries_with_options(&state, include_cloud_catalog)?
            .into_iter()
            .filter(|entry| filter.keeps(entry))
            .collect();
        filtering::sort(&mut entries, Sort::parse(query.sort.as_deref()));
        Ok(pagination::page(
            entries,
            PageRequest::new(query.cursor, query.limit),
        ))
    })
    .await
    .map_err(|_| "Library read stopped".to_string())?;
    crate::modules::library::adapters::steam::catalog::sync::hydrate_if_needed(&hydrate);
    page
}

#[tauri::command]
pub async fn get_library_entry(
    app: AppHandle,
    entry_id: String,
) -> Result<Option<LibraryEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        Ok(listing::entries(&state)?
            .into_iter()
            .find(|e| library::entry_matches(e, &entry_id)))
    })
    .await
    .map_err(|_| "Library read stopped".to_string())?
}

#[tauri::command]
pub async fn update_library_entry(
    app: AppHandle,
    entry_id: String,
    patch: EntryState,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let entry = listing::entries(&state)?
            .into_iter()
            .find(|e| e.id == entry_id)
            .ok_or("Game not found")?;
        if patch
            .preferred_installation_id
            .as_ref()
            .is_some_and(|id| !entry.installations.iter().any(|i| &i.id == id))
        {
            return Err("Installation does not belong to this game".into());
        }
        let mut saved = state
            .repo
            .library_states()
            .map_err(|e| e.to_string())?
            .remove(&entry_id)
            .unwrap_or_default();
        if patch.favorite.is_some() {
            saved.favorite = patch.favorite;
        }
        if patch.hidden.is_some() {
            saved.hidden = patch.hidden;
        }
        if patch.preferred_installation_id.is_some() {
            saved.preferred_installation_id = patch.preferred_installation_id;
        }
        state
            .repo
            .save_library_state(&entry_id, &saved)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| "Library save stopped".to_string())?
}

#[tauri::command]
pub async fn delete_library_entry(app: AppHandle, entry_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if state.sessions.is_launching() {
            return Err("Wait for the game launch to finish or cancel it first".into());
        }
        let entry = listing::entries(&state)?
            .into_iter()
            .find(|e| e.id == entry_id)
            .ok_or("Game not found")?;
        if let Some(active) = state.sessions.get_active() {
            if entry
                .installations
                .iter()
                .any(|install| install.game_id == active.game_id)
            {
                return Err("Stop the active game before removing it from Orbit".into());
            }
        }
        for install in entry.installations {
            state
                .repo
                .delete_game(&install.game_id)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await
    .map_err(|_| "Library delete stopped".to_string())?
}

/// Measures each installed copy of one title from its real game folder.
/// Walks the folders off the main thread; repeat calls reuse the measurement.
#[tauri::command]
pub async fn get_install_sizes(
    app: AppHandle,
    entry_id: String,
    refresh: bool,
) -> Result<Vec<crate::modules::storage::use_cases::roots::InstallSize>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if refresh {
            crate::modules::storage::use_cases::roots::forget_measurements();
        }
        let entry = listing::entries(&state)?
            .into_iter()
            .find(|e| e.id == entry_id)
            .ok_or("Game not found")?;
        let sizes = crate::modules::storage::use_cases::roots::measure_entry(&entry);
        for size in &sizes {
            let Some(install) = entry
                .installations
                .iter()
                .find(|item| item.id == size.installation_id)
            else {
                continue;
            };
            let bytes = i64::try_from(size.size_bytes).unwrap_or(i64::MAX);
            // Saved rows keep the size across restarts; catalog-only rows have no row.
            let _ = state.repo.set_install_size(&install.game_id, bytes);
        }
        Ok(sizes)
    })
    .await
    .map_err(|_| "Size check stopped".to_string())?
}
