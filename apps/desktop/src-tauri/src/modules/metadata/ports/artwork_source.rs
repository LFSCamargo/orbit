//! The artwork port: one search query, answered by every source that can.
use crate::modules::metadata::structs::ports::{ArtworkQuery, ArtworkSearchHit};
use async_trait::async_trait;

#[async_trait]
pub trait ArtworkSource: Send + Sync {
    /// Whether this source takes part in `query`; a source that does not is skipped.
    fn answers(&self, query: &ArtworkQuery<'_>) -> bool;

    /// Hits, or a message the picker shows as a warning.
    async fn search(&self, query: &ArtworkQuery<'_>) -> Result<Vec<ArtworkSearchHit>, String>;
}

#[cfg(test)]
mod tests {
    use crate::modules::metadata::structs::ports::{ArtworkQuery, SourceFilter};

    fn query(slot: &'static str, filter: SourceFilter) -> ArtworkQuery<'static> {
        ArtworkQuery {
            title: "Portal",
            slot,
            steam_app_id: None,
            platform_ids: &[],
            filter,
        }
    }

    #[test]
    fn logo_and_steamgriddb_queries_skip_general_sources() {
        assert!(query("cover", SourceFilter::All).wants_general_art());
        assert!(query("hero", SourceFilter::Other).wants_general_art());
        assert!(!query("logo", SourceFilter::All).wants_general_art());
        assert!(!query("cover", SourceFilter::SteamGridDb).wants_general_art());
        assert_eq!(SourceFilter::parse("other"), Ok(SourceFilter::Other));
        assert!(SourceFilter::parse("web").is_err());
    }
}
