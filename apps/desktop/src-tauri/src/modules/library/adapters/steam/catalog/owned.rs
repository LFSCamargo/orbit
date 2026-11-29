//! The owned-games list: parsing, persistence and merging snapshots.
use super::*;

pub fn parse_owned_games(body: &str) -> Result<Vec<SteamCatalogEntry>, String> {
    if body.len() > OWNED_LIMIT {
        return Err("Steam library could not be read".into());
    }
    let value: Value =
        serde_json::from_str(body).map_err(|_| "Steam library could not be read".to_string())?;
    let Some(games) = value
        .get("response")
        .and_then(|response| response.get("games"))
        .and_then(Value::as_array)
    else {
        return if value
            .pointer("/response/game_count")
            .and_then(Value::as_u64)
            == Some(0)
        {
            Ok(Vec::new())
        } else {
            Err(
                "Steam did not return an owned-library snapshot; your saved library was kept"
                    .into(),
            )
        };
    };
    Ok(games
        .iter()
        .filter_map(parse_owned_game)
        .take(2_000)
        .collect())
}

pub fn parse_stored_library(value: Option<Value>) -> Vec<SteamCatalogEntry> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(parse_stored_item)
        .take(2_000)
        .collect()
}

pub fn serialize_library(entries: &[SteamCatalogEntry]) -> Value {
    json!(entries)
}

/// Local ticket lists are partial hints. Only an authenticated API snapshot can
/// authoritatively replace ownership; an empty local cache must not erase it.
pub fn merge_owned_ids(existing: &[SteamCatalogEntry], ids: &[String]) -> Vec<SteamCatalogEntry> {
    let mut merged: Vec<_> = existing.iter().take(2_000).cloned().collect();
    let mut seen: HashSet<String> = merged.iter().map(|entry| entry.app_id.clone()).collect();
    for id in ids.iter().take(2_000) {
        if merged.len() >= 2_000 {
            break;
        }
        if valid_app_id(id) && seen.insert(id.clone()) {
            if let Some(entry) = SteamCatalogEntry::from_app_id(id) {
                merged.push(entry);
            }
        }
    }
    merged
}

/// Local tickets plus an optional GetOwnedGames payload. An empty or failed
/// API snapshot must not wipe IDs Steam already wrote to disk.
pub fn apply_owned_snapshot(
    existing: &[SteamCatalogEntry],
    local_ids: &[String],
    fetched: Option<&[SteamCatalogEntry]>,
) -> Vec<SteamCatalogEntry> {
    apply_owned_snapshot_with_local(existing, local_ids, &[], fetched)
}

/// Merge local `localconfig.vdf` IDs, local `packageinfo.vdf` + `appinfo.vdf`
/// game entries (carrying real titles and app types), and an optional
/// `GetOwnedGames` API snapshot without wiping saved metadata or playtimes.
/// Complexity: O(existing + local_ids + local_entries + fetched).
pub fn apply_owned_snapshot_with_local(
    existing: &[SteamCatalogEntry],
    local_ids: &[String],
    local_entries: &[SteamCatalogEntry],
    fetched: Option<&[SteamCatalogEntry]>,
) -> Vec<SteamCatalogEntry> {
    let mut base = merge_owned_ids(existing, local_ids);
    if !local_entries.is_empty() {
        base = merge_additive(&base, local_entries);
    }
    let Some(fetched) = fetched.filter(|games| !games.is_empty()) else {
        return base;
    };
    let mut merged = merge_api_snapshot(&base, fetched.to_vec());
    let seen: HashSet<String> = merged.iter().map(|entry| entry.app_id.clone()).collect();
    for entry in base {
        if merged.len() >= 2_000 {
            break;
        }
        if seen.contains(&entry.app_id) {
            continue;
        }
        merged.push(entry);
    }
    merged
}

/// Additively merge discovered catalog entries into `existing`, filling missing
/// titles and app types while never discarding saved metadata, playtimes, or
/// previously stored entries. O(existing + incoming).
pub(super) fn merge_additive(
    existing: &[SteamCatalogEntry],
    incoming: &[SteamCatalogEntry],
) -> Vec<SteamCatalogEntry> {
    let mut merged: Vec<_> = existing.iter().take(2_000).cloned().collect();
    let mut positions: HashMap<String, usize> = merged
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.app_id.clone(), index))
        .collect();
    for candidate in incoming.iter().take(2_000) {
        if !valid_app_id(&candidate.app_id) {
            continue;
        }
        if let Some(&index) = positions.get(&candidate.app_id) {
            let saved = &mut merged[index];
            if is_placeholder_title(&saved.title, &saved.app_id)
                && !is_placeholder_title(&candidate.title, &candidate.app_id)
            {
                saved.title = candidate.title.clone();
            }
            if saved.app_type.is_none() {
                saved.app_type = candidate.app_type.clone();
            }
            // A local appinfo read knows which build installs here, so its
            // size replaces one saved before the platform was known.
            if candidate.mac_build.is_some() {
                saved.mac_build = candidate.mac_build;
                saved.install_size_bytes =
                    candidate.install_size_bytes.or(saved.install_size_bytes);
            } else if saved.install_size_bytes.is_none() {
                saved.install_size_bytes = candidate.install_size_bytes;
            }
            if candidate.mac_install_size_bytes.is_some() {
                saved.mac_install_size_bytes = candidate.mac_install_size_bytes;
            }
            if candidate.windows_install_size_bytes.is_some() {
                saved.windows_install_size_bytes = candidate.windows_install_size_bytes;
            }
            if candidate.playtime_seconds > saved.playtime_seconds {
                saved.playtime_seconds = candidate.playtime_seconds;
            }
            saved.last_played_at =
                crate::modules::clients::adapters::steam::common::playtime::later_stamp(
                    saved.last_played_at.clone(),
                    candidate.last_played_at.clone(),
                );
            continue;
        }
        if merged.len() >= 2_000 {
            break;
        }
        positions.insert(candidate.app_id.clone(), merged.len());
        merged.push(candidate.clone());
    }
    merged
}

pub fn merge_api_snapshot(
    existing: &[SteamCatalogEntry],
    fetched: Vec<SteamCatalogEntry>,
) -> Vec<SteamCatalogEntry> {
    let by_id: HashMap<_, _> = existing
        .iter()
        .map(|entry| (entry.app_id.as_str(), entry))
        .collect();
    fetched
        .into_iter()
        .map(|mut entry| {
            if let Some(saved) = by_id.get(entry.app_id.as_str()) {
                if is_placeholder_title(&entry.title, &entry.app_id)
                    && !is_placeholder_title(&saved.title, &saved.app_id)
                {
                    entry.title = saved.title.clone();
                }
                entry.description = entry.description.or_else(|| saved.description.clone());
                entry.cover_url = entry.cover_url.or_else(|| saved.cover_url.clone());
                entry.hero_url = entry.hero_url.or_else(|| saved.hero_url.clone());
                entry.last_hydrated_at = saved.last_hydrated_at.clone();
                entry.minimum_requirements = saved.minimum_requirements.clone();
                entry.recommended_requirements = saved.recommended_requirements.clone();
                entry.proton_tier = saved.proton_tier.clone();
                entry.app_type = saved.app_type.clone().or(entry.app_type);
                entry.controller_support = saved
                    .controller_support
                    .clone()
                    .or(entry.controller_support);
                entry.install_size_bytes = entry.install_size_bytes.or(saved.install_size_bytes);
                entry.mac_build = entry.mac_build.or(saved.mac_build);
                entry.mac_install_size_bytes = entry
                    .mac_install_size_bytes
                    .or(saved.mac_install_size_bytes);
                entry.windows_install_size_bytes = entry
                    .windows_install_size_bytes
                    .or(saved.windows_install_size_bytes);
                entry.playtime_seconds = entry.playtime_seconds.max(saved.playtime_seconds);
                entry.last_played_at =
                    crate::modules::clients::adapters::steam::common::playtime::later_stamp(
                        entry.last_played_at,
                        saved.last_played_at.clone(),
                    );
            }
            entry
        })
        .collect()
}

pub(super) fn parse_owned_game(game: &Value) -> Option<SteamCatalogEntry> {
    let app_id = game.get("appid").and_then(Value::as_u64)?.to_string();
    if !valid_app_id(&app_id) {
        return None;
    }
    let title = game
        .get("name")
        .and_then(Value::as_str)
        .and_then(|name| clean_title(&app_id, name))
        .unwrap_or_else(|| placeholder_title(&app_id));
    Some(SteamCatalogEntry {
        app_id,
        title,
        playtime_seconds: json_minutes(game, "playtime_forever"),
        last_played_at: json_unix(game, "rtime_last_played")
            .and_then(crate::modules::clients::adapters::steam::common::playtime::unix_to_rfc3339),
        ..SteamCatalogEntry::default()
    })
}

pub(super) fn json_minutes(game: &Value, key: &str) -> i64 {
    game.get(key)
        .and_then(Value::as_u64)
        .or_else(|| {
            game.get(key)
                .and_then(Value::as_str)
                .and_then(|value| value.parse().ok())
        })
        .map(|minutes| i64::try_from(minutes).unwrap_or(0).saturating_mul(60))
        .unwrap_or(0)
}

pub(super) fn json_unix(game: &Value, key: &str) -> Option<i64> {
    game.get(key)
        .and_then(Value::as_i64)
        .or_else(|| {
            game.get(key)
                .and_then(Value::as_u64)
                .and_then(|value| i64::try_from(value).ok())
        })
        .or_else(|| {
            game.get(key)
                .and_then(Value::as_str)
                .and_then(|value| value.parse().ok())
        })
        .filter(|value| *value > 0)
}

pub(super) fn parse_stored_item(item: Value) -> Option<SteamCatalogEntry> {
    match item {
        Value::String(app_id) => SteamCatalogEntry::from_app_id(&app_id),
        Value::Number(number) => SteamCatalogEntry::from_app_id(&number.to_string()),
        Value::Object(_) => {
            let parsed: SteamCatalogEntry = serde_json::from_value(item).ok()?;
            let app_id = parsed.app_id;
            if !valid_app_id(&app_id) {
                return None;
            }
            Some(SteamCatalogEntry {
                install_size_bytes: parsed.install_size_bytes.filter(|bytes| *bytes > 0),
                title: clean_title(&app_id, &parsed.title)
                    .unwrap_or_else(|| placeholder_title(&app_id)),
                description: parsed
                    .description
                    .and_then(|text| clean_html_description(&text)),
                cover_url: parsed.cover_url.filter(|url| steamgrid::sgdb_cdn_url(url)),
                hero_url: parsed.hero_url.filter(|url| url.starts_with("https://")),
                last_hydrated_at: parsed.last_hydrated_at,
                minimum_requirements: parsed
                    .minimum_requirements
                    .and_then(|text| clean_html_description(&text)),
                recommended_requirements: parsed
                    .recommended_requirements
                    .and_then(|text| clean_html_description(&text)),
                proton_tier: parsed
                    .proton_tier
                    .filter(|tier| parse_proton_tier(&json!({ "tier": tier })).is_some()),
                // Stored rows are untrusted: only the three known values.
                controller_support: parsed
                    .controller_support
                    .filter(|value| matches!(value.as_str(), "full" | "partial" | "none")),
                playtime_seconds: parsed.playtime_seconds.max(0),
                last_played_at: parsed
                    .last_played_at
                    .filter(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).is_ok()),
                app_type: parsed.app_type.as_deref().and_then(steam_app_types::clean),
                mac_build: parsed.mac_build,
                mac_install_size_bytes: parsed.mac_install_size_bytes.filter(|bytes| *bytes > 0),
                windows_install_size_bytes: parsed
                    .windows_install_size_bytes
                    .filter(|bytes| *bytes > 0),
                app_id,
            })
        }
        _ => None,
    }
}
