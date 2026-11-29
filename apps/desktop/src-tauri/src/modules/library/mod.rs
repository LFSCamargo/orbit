//! Library: every game Orbit knows, from every provider.
//!
//! - `ports/`: `provider::Provider` (every per-provider decision) and
//!   `source::GameImporter` (finding games).
//! - `structs/ports.rs`: what the ports exchange; `structs/adapters.rs`: the adapters.
//! - `adapters/`: one folder per provider (provider, importers, catalogs) and the registry.
//! - `use_cases/`: listing, search, filtering, pagination, sync, content and launch rules.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;
