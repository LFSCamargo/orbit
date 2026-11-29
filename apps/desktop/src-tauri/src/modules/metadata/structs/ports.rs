//! Data the metadata ports exchange.
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkSearchHit {
    pub id: String,
    pub title: String,
    pub preview_url: String,
    pub image_url: String,
    pub source: String,
}

/// Which sources the picker asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFilter {
    All,
    SteamGridDb,
    /// Everything except SteamGridDB.
    Other,
}

impl SourceFilter {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "all" => Ok(Self::All),
            "steamgriddb" => Ok(Self::SteamGridDb),
            "other" => Ok(Self::Other),
            _ => Err("Unknown artwork source".into()),
        }
    }
}

pub struct ArtworkQuery<'a> {
    pub title: &'a str,
    /// `cover`, `hero`, `icon` or `logo`.
    pub slot: &'a str,
    /// The game's Steam app id when the query is its own title.
    pub steam_app_id: Option<&'a str>,
    /// TheGamesDB platforms of the game being edited.
    pub platform_ids: &'a [i64],
    pub filter: SourceFilter,
}

impl ArtworkQuery<'_> {
    /// Box art and screenshot sources have no transparent logos.
    pub fn wants_general_art(&self) -> bool {
        self.filter != SourceFilter::SteamGridDb && self.slot != "logo"
    }
}
