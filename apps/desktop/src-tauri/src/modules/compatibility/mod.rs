//! Compatibility: what runs Windows games and emulated titles.
//!
//! - `ports/`: `GraphicsLayer` (Direct3D), `Emulator`, `RuntimeProcess`.
//! - `structs/ports.rs`: graphics links; `structs/adapters.rs`: the adapters.
//! - `adapters/`: DXVK, DXMT, GPTK (D3DMetal), Wine builtin, Astris, and Wine
//!   itself (Orbit Wine, detection, prefixes, containers, processes, settings).
//! - `use_cases/`: applying graphics, picking an emulator, component versions.
//! - `helpers/`: placing graphics DLLs in a prefix.
pub mod adapters;
pub mod helpers;
pub mod ports;
pub mod structs;
pub mod use_cases;
