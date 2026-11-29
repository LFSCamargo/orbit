use crate::database::GameRepository;
use crate::modules::metadata::adapters as registry;
use crate::modules::metadata::adapters::thegamesdb;
use crate::modules::metadata::structs::ports::ArtworkQuery;
use crate::modules::metadata::structs::ports::ArtworkSearchHit;
use crate::modules::metadata::structs::ports::SourceFilter;
use crate::utils::future::join_all;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkSearchResults {
    pub hits: Vec<ArtworkSearchHit>,
    pub warnings: Vec<String>,
}

pub const ARTWORK_SLOTS: [&str; 4] = ["cover", "hero", "icon", "logo"];

/// Query every configured provider independently; one provider cannot starve the others.
pub async fn search(
    repo: &GameRepository,
    query: &str,
    slot: &str,
    game_id: Option<&str>,
    source: &str,
) -> Result<ArtworkSearchResults, String> {
    let query = query.trim();
    if query.is_empty() || query.len() > 200 {
        return Err("Enter a game title (up to 200 characters)".into());
    }
    if !ARTWORK_SLOTS.contains(&slot) {
        return Err("Unknown artwork slot".into());
    }
    let filter = SourceFilter::parse(source)?;
    let game = game_id
        .map(|id| repo.get_game(id))
        .transpose()
        .map_err(|e| e.to_string())?
        .flatten();
    let app_id = game
        .as_ref()
        .filter(|g| thegamesdb::normalize_title(&g.title) == thegamesdb::normalize_title(query))
        .and_then(crate::modules::metadata::use_cases::enrichment::resolve_steam_app_id);
    let platform_ids = game
        .as_ref()
        .map(|g| thegamesdb::platform_ids(&g.provider, &g.platform))
        .unwrap_or_default();
    let query = ArtworkQuery {
        title: query,
        slot,
        steam_app_id: app_id.as_deref(),
        platform_ids: &platform_ids,
        filter,
    };
    let sources = registry::artwork_sources(repo);
    let answering: Vec<_> = sources
        .iter()
        .filter(|source| source.answers(&query))
        .collect();
    let results = join_all(
        answering
            .iter()
            .map(|source| source.search(&query))
            .collect(),
    )
    .await;
    let mut output = ArtworkSearchResults {
        hits: vec![],
        warnings: vec![],
    };
    for result in results {
        match result {
            Ok(mut hits) => output.hits.append(&mut hits),
            Err(message) => output.warnings.push(message),
        }
    }
    let mut seen = std::collections::HashSet::new();
    output.hits.retain(|hit| seen.insert(hit.image_url.clone()));
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_artwork_slot_is_searchable() {
        assert_eq!(ARTWORK_SLOTS, ["cover", "hero", "icon", "logo"]);
    }
}
