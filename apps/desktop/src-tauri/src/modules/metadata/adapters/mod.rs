//! Artwork source adapters and the registry. A new source adds a file here,
//! its declaration in `structs/adapters.rs`, and an entry in [`artwork_sources`].
pub mod rawg;
pub mod steam_store;
pub mod steamgriddb;
pub mod thegamesdb;
use crate::database::GameRepository;
use crate::modules::settings::use_cases::general::{
    rawg_api_key, steamgriddb_api_key, thegamesdb_api_key,
};

use crate::modules::metadata::ports::artwork_source::ArtworkSource;
use crate::modules::metadata::structs::adapters::RawgArtwork;
use crate::modules::metadata::structs::adapters::SteamGridDbArtwork;
use crate::modules::metadata::structs::adapters::SteamStoreArtwork;
use crate::modules::metadata::structs::adapters::TheGamesDbArtwork;

pub fn artwork_sources(repo: &GameRepository) -> Vec<Box<dyn ArtworkSource>> {
    vec![
        Box::new(SteamGridDbArtwork {
            key: steamgriddb_api_key(repo),
        }),
        Box::new(TheGamesDbArtwork {
            key: thegamesdb_api_key(repo),
        }),
        Box::new(RawgArtwork {
            key: rawg_api_key(repo),
        }),
        Box::new(SteamStoreArtwork),
    ]
}
