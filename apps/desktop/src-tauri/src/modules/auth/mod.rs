//! Accounts (Steam, Xbox; Epic plugs in the same way).
//!
//! - `ports/auth_provider.rs`: `AuthProvider`, the account port.
//! - `structs/ports.rs`: what the port exchanges; `structs/adapters.rs`: the adapters.
//! - `adapters/`: one folder per provider and the registry (`all`, `get`).
//! - `use_cases/`: listing accounts and signing out.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;
