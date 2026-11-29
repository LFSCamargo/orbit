//! Filling catalog entries with store metadata, a few at a time.
use super::*;

pub fn hydrate_indices(
    entries: &[SteamCatalogEntry],
    installed: &HashSet<String>,
    favorites: &HashSet<String>,
    can_fetch_art: bool,
    force: bool,
) -> Vec<usize> {
    let mut chosen = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |want_installed: bool, want_favorite: bool| {
        for (index, entry) in entries.iter().enumerate() {
            if seen.contains(&index) || !(force || needs_metadata(entry, can_fetch_art)) {
                continue;
            }
            let is_installed = installed.contains(&entry.app_id);
            let is_favorite = favorites.contains(&entry.app_id);
            if is_installed != want_installed || (!want_installed && is_favorite != want_favorite) {
                continue;
            }
            chosen.push(index);
            seen.insert(index);
        }
    };
    push(true, false);
    push(false, true);
    push(false, false);
    chosen
}

/// Fill missing titles, longer store copy, and square SteamGridDB covers for
/// every owned title that still needs copy or is older than seven days.
/// Installed, then favorites, then the rest, in batches of 4.
pub async fn hydrate(
    entries: &mut [SteamCatalogEntry],
    sgdb_key: Option<&str>,
    installed: &HashSet<String>,
    favorites: &HashSet<String>,
    force: bool,
) -> bool {
    let mut changed = classify(entries).await;
    let can_fetch_art = sgdb_key.is_some();
    let targets = hydrate_indices(entries, installed, favorites, can_fetch_art, force);
    if targets.is_empty() {
        return changed;
    }
    let mut sgdb_usable = can_fetch_art;
    for chunk in targets.chunks(HYDRATE_CONCURRENCY) {
        let mut set = tokio::task::JoinSet::new();
        for &index in chunk {
            let app_id = entries[index].app_id.clone();
            let key = sgdb_key.map(str::to_string);
            let need_copy = force
                || is_placeholder_title(&entries[index].title, &app_id)
                || is_thin_description(entries[index].description.as_deref());
            let need_art = sgdb_usable && (force || !has_square_cover(&entries[index]));
            set.spawn(async move {
                let store = if need_copy {
                    Some(fetch_store_catalog(&app_id).await)
                } else {
                    None
                };
                let proton = if need_copy {
                    Some(fetch_proton_tier(&app_id).await)
                } else {
                    None
                };
                let art = if need_art {
                    match key.as_deref() {
                        Some(key) => Some(steamgrid::fetch_square_cover(key, &app_id).await),
                        None => None,
                    }
                } else {
                    None
                };
                (index, store, proton, art)
            });
        }
        let mut hits = Vec::with_capacity(chunk.len());
        while let Some(joined) = set.join_next().await {
            if let Ok(hit) = joined {
                hits.push(hit);
            }
        }
        for (index, store, proton, art) in hits {
            let Some(entry) = entries.get_mut(index) else {
                continue;
            };
            if let Some(Ok(value)) = store {
                apply_store_details(entry, &value);
            }
            if let Some(Ok(tier)) = proton {
                apply_proton_tier(entry, tier);
            }
            match art {
                Some(Ok(assets)) => {
                    apply_details(entry, assets.title, None);
                    if let Some(url) = assets.cover_url {
                        apply_cover(entry, url);
                    }
                }
                Some(Err(err)) if err.contains("invalid") => sgdb_usable = false,
                _ => {}
            }
            entry.last_hydrated_at = Some(chrono::Utc::now().to_rfc3339());
            changed = true;
        }
    }
    changed
}

/// Fill missing app types in one batched lookup. A failed lookup leaves them
/// unset so the next hydrate retries.
pub(super) async fn classify(entries: &mut [SteamCatalogEntry]) -> bool {
    let missing: Vec<String> = entries
        .iter()
        .filter(|entry| entry.app_type.is_none())
        .map(|entry| entry.app_id.clone())
        .collect();
    if missing.is_empty() {
        return false;
    }
    let Ok(types) = steam_app_types::fetch(&missing).await else {
        return false;
    };
    apply_app_types(entries, &types)
}

pub fn apply_app_types(entries: &mut [SteamCatalogEntry], types: &HashMap<String, String>) -> bool {
    let mut changed = false;
    for entry in entries.iter_mut().filter(|entry| entry.app_type.is_none()) {
        if let Some(kind) = types.get(&entry.app_id) {
            entry.app_type = Some(kind.clone());
            changed = true;
        }
    }
    changed
}
