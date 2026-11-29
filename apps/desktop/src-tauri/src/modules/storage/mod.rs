//! Networking and storage: installing, updating and uninstalling games.
//!
//! - `ports/game_installer.rs`: `GameInstaller`, one adapter per provider that installs.
//! - `structs/ports.rs`: reports; `structs/adapters.rs`: the installers.
//! - `adapters/`: Steam (downloads, repair, uninstall, upkeep) and the registry.
//! - `use_cases/`: the download queue, install locations and roots, disk, network.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;
