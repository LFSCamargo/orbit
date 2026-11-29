//! Game clients Orbit drives in the background (Steam for Mac, Steam for
//! Windows; Epic and the MS Store plug in the same way).
//!
//! - `ports/game_client.rs`: `GameClient`, releasing a client nothing uses.
//! - `structs/adapters.rs`: the clients.
//! - `adapters/steam`: Steam for Mac and for Windows, plus the Steam formats and
//!   prefixes other modules' Steam adapters share; the registry is in `adapters/mod.rs`.
//! - `use_cases/`: releasing idle clients.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;
