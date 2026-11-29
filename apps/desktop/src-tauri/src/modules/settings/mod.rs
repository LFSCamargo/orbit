//! Settings, one use case per Settings section.
//!
//! - `ports/settings_store.rs`: `SettingsStore`, where values live.
//! - `structs/ports.rs`: `Setting<T>`, one typed key; `structs/adapters.rs`: the stores.
//! - `adapters/`: SQLite (the library database) and memory (tests).
//! - `use_cases/`: general, appearance, library, Steam, Xbox, compatibility, compression, storage.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;
