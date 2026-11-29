use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

use crate::modules::library::adapters::manual::importer::import_manual_path;
use crate::modules::library::ports::source::GameImporter;
use crate::modules::library::structs::adapters::AstrisImporter;
use crate::modules::library::structs::adapters::NativeAppImporter;
use crate::modules::library::structs::adapters::SteamImporter;
use crate::modules::library::structs::adapters::SteamWindowsImporter;
use crate::modules::library::use_cases::sync::LibrarySyncService;
use crate::modules::metadata::use_cases::artwork_fallback as import_artwork;
use crate::modules::metadata::use_cases::enrichment::MetadataEnrichmentService;
use crate::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImporterStatus {
    pub id: String,
    pub detected: bool,
    pub label: String,
    pub experimental: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub imported: usize,
    pub enriched: usize,
    pub provider: String,
}

#[tauri::command]
pub async fn detect_importers() -> Result<Vec<ImporterStatus>, String> {
    let mut statuses = Vec::new();
    for provider in crate::modules::library::adapters::all() {
        let Some(detector) = provider.detector() else {
            continue;
        };
        statuses.push(ImporterStatus {
            id: provider.id().as_str().into(),
            detected: detector.detect().await.unwrap_or(false),
            label: provider.label().into(),
            experimental: false,
        });
    }
    Ok(statuses)
}

#[tauri::command]
pub async fn scan_steam_library(app: AppHandle) -> Result<ScanResult, String> {
    let games = tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(SteamImporter::new(None).discover_games())
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    finalize_scan(&app, games, "steam").await
}

#[tauri::command]
pub async fn scan_astris_folder(app: AppHandle, folder: String) -> Result<ScanResult, String> {
    let games = tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(
            AstrisImporter::new(vec![PathBuf::from(folder)]).discover_games(),
        )
        .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    finalize_scan(&app, games, "astris").await
}

#[tauri::command]
pub async fn scan_native_apps(app: AppHandle) -> Result<ScanResult, String> {
    let games = tauri::async_runtime::spawn_blocking(move || {
        tauri::async_runtime::block_on(NativeAppImporter::new().discover_games())
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    finalize_scan(&app, games, "native").await
}

#[tauri::command]
pub async fn scan_steam_installations(app: AppHandle) -> Result<ScanResult, String> {
    let scan_app = app.clone();
    let games = tauri::async_runtime::spawn_blocking(move || {
        let state = scan_app.state::<AppState>();
        let runtime =
            crate::modules::clients::adapters::steam::windows::play_wine_binary(&state.repo)
                .unwrap_or_default();
        let paths = crate::modules::storage::use_cases::locations::merge_library_paths(
            &crate::modules::auth::adapters::steam::account::preferences(&state.repo)?
                .additional_library_paths,
        );
        let owned =
            crate::modules::library::adapters::steam::windows_library::stored_entries(&state.repo)?
                .into_iter()
                .map(|entry| (entry.app_id, entry.title))
                .collect();
        SteamWindowsImporter::new()
            .with_runtime(runtime)
            .with_library_paths(paths)
            .with_owned(
                owned,
                crate::modules::clients::adapters::steam::windows::wine_steam_root(),
            )
            .imported_games()
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|_| "Windows game discovery stopped".to_string())??;
    finalize_scan(&app, games, "steam").await
}

#[tauri::command]
pub async fn import_game_path(app: AppHandle, path: String) -> Result<ScanResult, String> {
    let game = tauri::async_runtime::spawn_blocking(move || {
        import_manual_path(PathBuf::from(path).as_path()).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    finalize_scan(&app, vec![game], "manual").await
}

async fn finalize_scan(
    app: &AppHandle,
    games: Vec<crate::models::ImportedGame>,
    provider: &str,
) -> Result<ScanResult, String> {
    // O(n) single-pass upsert and batch candidate selection off the Tokio async worker.
    let prep_app = app.clone();
    let (upsert, candidates, auto_enrich) = tauri::async_runtime::spawn_blocking(move || {
        let state = prep_app.state::<AppState>();
        let upsert = LibrarySyncService::upsert_imported(&state.repo, &games)
            .map_err(|err| err.to_string())?;
        let new_ids: HashSet<&String> = upsert.new_game_ids.iter().collect();
        let all_by_id: HashMap<String, crate::models::Game> = state
            .repo
            .list_games()
            .unwrap_or_default()
            .into_iter()
            .map(|g| (g.id.clone(), g))
            .collect();
        let candidates: Vec<String> = upsert
            .game_ids
            .iter()
            .filter(|id| {
                new_ids.contains(id)
                    || all_by_id.get(*id).is_some_and(|game| {
                        import_artwork::needs_artwork(&game.artwork)
                            || crate::modules::metadata::use_cases::enrichment::needs_steam_square(
                                game,
                            )
                    })
            })
            .cloned()
            .collect();
        let auto_enrich = MetadataEnrichmentService::auto_enrich_enabled(&state.repo);
        Ok::<_, String>((upsert, candidates, auto_enrich))
    })
    .await
    .map_err(|err| err.to_string())??;

    let mut enriched = 0usize;
    if !candidates.is_empty() && auto_enrich {
        let state = app.state::<AppState>();
        enriched = MetadataEnrichmentService::enrich_games(
            &state.repo,
            &state.metadata_cache,
            &candidates,
        )
        .await
        .unwrap_or_else(|err| {
            eprintln!("[orbit] auto-enrich after {provider} import failed: {err}");
            0
        });
    }

    let fallback_app = app.clone();
    let game_ids = upsert.game_ids;
    tauri::async_runtime::spawn_blocking(move || {
        let state = fallback_app.state::<AppState>();
        for id in &game_ids {
            if let Err(err) = import_artwork::ensure_import_artwork(&state.repo, id) {
                eprintln!("[orbit] fallback artwork for {id} failed: {err}");
            }
        }
    })
    .await
    .map_err(|err| err.to_string())?;

    Ok(ScanResult {
        imported: upsert.imported,
        enriched,
        provider: provider.into(),
    })
}
