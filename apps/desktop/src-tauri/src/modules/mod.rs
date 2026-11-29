//! Feature modules. Each domain module owns its ports (traits) and adapters
//! (one per provider or source), so the core never matches on a provider:
//! `auth`, `library`, `metadata`, `compatibility`, `storage`, `settings`,
//! plus `launching`, `streaming`, `themes` and `platform`. `clients` holds
//! the Steam client integrations several modules' adapters share.
pub mod auth;
pub mod clients;
pub mod compatibility;
pub mod compression;
pub mod launching;
pub mod library;
pub mod metadata;
pub mod settings;
pub mod storage;
pub mod streaming;
