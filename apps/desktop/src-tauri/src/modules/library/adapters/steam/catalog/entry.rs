//! Per-entry questions: installed, stale, missing metadata, artwork URLs.
use super::*;

/// Extra-library installs are not always in GetOwnedGames.
/// Hydrate still needs a catalog row so store copy can replace importer stubs.
pub fn include_installed(
    mut entries: Vec<SteamCatalogEntry>,
    installed: &HashSet<String>,
) -> Vec<SteamCatalogEntry> {
    let have: HashSet<String> = entries.iter().map(|entry| entry.app_id.clone()).collect();
    for id in installed {
        if entries.len() >= 2_000 {
            break;
        }
        if have.contains(id) {
            continue;
        }
        if let Some(entry) = SteamCatalogEntry::from_app_id(id) {
            entries.push(entry);
        }
    }
    entries
}

pub fn catalog_needs_hydrate(entries: &[SteamCatalogEntry]) -> bool {
    entries.iter().any(|entry| {
        is_placeholder_title(&entry.title, &entry.app_id)
            || is_stale(entry)
            || entry.app_type.is_none()
    })
}

pub fn is_stale(entry: &SteamCatalogEntry) -> bool {
    let Some(stamp) = entry.last_hydrated_at.as_deref() else {
        return true;
    };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(stamp) else {
        return true;
    };
    chrono::Utc::now()
        .signed_duration_since(parsed.with_timezone(&chrono::Utc))
        .num_days()
        >= FRESHNESS_DAYS
}

pub fn needs_metadata(entry: &SteamCatalogEntry, can_fetch_art: bool) -> bool {
    is_stale(entry)
        || is_placeholder_title(&entry.title, &entry.app_id)
        || is_thin_description(entry.description.as_deref())
        || entry.controller_support.is_none()
        || (can_fetch_art && !has_square_cover(entry))
}

pub(super) fn has_square_cover(entry: &SteamCatalogEntry) -> bool {
    entry
        .cover_url
        .as_deref()
        .is_some_and(steamgrid::sgdb_cdn_url)
}

pub fn cover_url(app_id: &str) -> String {
    format!("{CDN}/{app_id}/library_600x900_2x.jpg")
}

pub fn hero_url(app_id: &str) -> String {
    format!("{CDN}/{app_id}/library_hero.jpg")
}

pub fn logo_url(app_id: &str) -> String {
    format!("{CDN}/{app_id}/logo.png")
}
