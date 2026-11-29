//! Which library entries a query shows, and in what order.
use crate::modules::library::adapters::xbox::library::is_unsaved;
use crate::modules::library::use_cases::listing::merge::LibraryEntry;
use crate::modules::library::use_cases::search;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Installed,
    Favorites,
    All,
}

impl View {
    /// Installed games unless the query names another view.
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("installed") {
            "installed" => Self::Installed,
            "favorites" => Self::Favorites,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// The listing order (by sort title).
    Title,
    RecentlyPlayed,
    Playtime,
}

impl Sort {
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("recently-played") => Self::RecentlyPlayed,
            Some("playtime") => Self::Playtime,
            _ => Self::Title,
        }
    }
}

pub struct LibraryFilter<'a> {
    pub term: &'a str,
    pub view: View,
    /// `None` or `"all"` keeps every platform.
    pub platform: Option<&'a str>,
    /// Unsaved Game Pass cloud titles (Library and Search only).
    pub include_cloud_catalog: bool,
}

impl LibraryFilter<'_> {
    pub fn keeps(&self, entry: &LibraryEntry) -> bool {
        (self.include_cloud_catalog || !is_unsaved(entry))
            && !entry.game.hidden
            && search::matches(&entry.game.title, self.term)
            && match self.view {
                View::Installed => !entry.installations.is_empty(),
                View::Favorites => entry.game.favorite,
                View::All => true,
            }
            && self.platform.is_none_or(|platform| {
                platform == "all"
                    || entry
                        .installations
                        .iter()
                        .any(|installation| installation.platform.as_str() == platform)
            })
    }
}

/// Reorders `entries`; `Sort::Title` keeps the listing order. O(n log n).
pub fn sort(entries: &mut [LibraryEntry], sort: Sort) {
    match sort {
        Sort::RecentlyPlayed => entries.sort_by(|a, b| {
            b.game
                .last_played_at
                .cmp(&a.game.last_played_at)
                .then(a.id.cmp(&b.id))
        }),
        Sort::Playtime => {
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.game.total_playtime_seconds))
        }
        Sort::Title => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_words_map_to_views_and_sorts() {
        assert_eq!(View::parse(None), View::Installed);
        assert_eq!(View::parse(Some("favorites")), View::Favorites);
        assert_eq!(View::parse(Some("everything")), View::All);
        assert_eq!(Sort::parse(Some("playtime")), Sort::Playtime);
        assert_eq!(Sort::parse(Some("recently-played")), Sort::RecentlyPlayed);
        assert_eq!(Sort::parse(None), Sort::Title);
    }
}
