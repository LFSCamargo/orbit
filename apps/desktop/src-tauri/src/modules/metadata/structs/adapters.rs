//! The metadata adapters. Each one's port implementation lives in `adapters/`.

/// SteamGridDB grids, heroes, logos and icons. Needs an API key.
pub struct SteamGridDbArtwork {
    pub key: Option<String>,
}

/// TheGamesDB box art and fan art. Needs an API key.
pub struct TheGamesDbArtwork {
    pub key: Option<String>,
}

/// RAWG and Wikimedia screenshots and box art. Works without a key (Wikimedia only).
pub struct RawgArtwork {
    pub key: Option<String>,
}

/// Steam Store images for a game with a known Steam app id.
pub struct SteamStoreArtwork;
