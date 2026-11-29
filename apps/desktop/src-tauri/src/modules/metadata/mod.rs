//! Metadata and artwork.
//!
//! - `ports/artwork_source.rs`: `ArtworkSource`, the artwork search port.
//! - `structs/ports.rs`: queries and hits; `structs/adapters.rs`: the sources.
//! - `adapters/`: SteamGridDB, TheGamesDB, RAWG (with Wikimedia), the Steam Store, and the registry.
//! - `use_cases/`: artwork search and fallback, metadata enrichment.
//! - `helpers/`: the artwork cache and metadata merging.
pub mod adapters;
pub mod helpers;
pub mod ports;
pub mod structs;
pub mod use_cases;
