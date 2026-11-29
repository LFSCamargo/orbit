//! The library as the person sees it: every installed copy and owned title
//! merged into one entry per game, with saved favorites and hidden state.
pub mod merge;

use crate::modules::library::use_cases::listing::merge::{self as library, LibraryEntry};
use crate::AppState;

/// Every library entry, sorted by title. O(n log n) over games and catalog titles.
pub fn entries(state: &AppState) -> Result<Vec<LibraryEntry>, String> {
    crate::modules::library::adapters::steam::windows_library::ensure_owned_snapshot(&state.repo)?;
    let mut games = state.repo.list_games().map_err(|e| e.to_string())?;
    let stubs = library::placeholder_game_ids(&games);
    let catalog =
        crate::modules::library::adapters::steam::windows_library::stored_entries(&state.repo)?;
    let states = state.repo.library_states().map_err(|e| e.to_string())?;
    let cloud = crate::modules::library::adapters::xbox::library::catalog_library_entries(
        &state.metadata_cache,
        &state.repo,
        &mut games,
    );
    let mut result = library::merge(games, catalog);
    result.extend(cloud);
    result.sort_by(|a, b| {
        a.game
            .sort_title
            .cmp(&b.game.sort_title)
            .then(a.id.cmp(&b.id))
    });
    let paths = crate::modules::storage::use_cases::locations::merge_library_paths(
        &crate::modules::auth::adapters::steam::account::preferences(&state.repo)?
            .additional_library_paths,
    );
    library::attach_windows_installs(
        &mut result,
        &crate::modules::clients::adapters::steam::common::library_paths::index(&paths),
    );
    library::apply_playtimes(
        &mut result,
        &crate::modules::library::adapters::steam::windows_library::play_records(),
    );
    crate::modules::storage::use_cases::roots::apply_measured(&mut result);
    library::apply_download_sizes(
        &mut result,
        &crate::modules::storage::use_cases::queue::download_sizes(&state.repo),
    );
    for entry in &mut result {
        if let Some(saved) = states.get(&entry.id) {
            if let Some(favorite) = saved.favorite {
                entry.game.favorite = favorite;
            }
            if let Some(hidden) = saved.hidden {
                entry.game.hidden = hidden;
            }
            entry.preferred_installation_id = saved.preferred_installation_id.clone();
        }
    }
    let _ = library::persist_overlay_copy(&state.repo, &stubs, &result);
    Ok(result)
}
