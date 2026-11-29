//! Cloud game streaming.
//!
//! - `ports/stream_provider.rs`: `StreamProvider`, one WebRTC-signalled stream.
//! - `structs/ports.rs`: stream state and ICE candidates; `structs/adapters.rs`: the services.
//! - `adapters/`: `xcloud` (Xbox Cloud Gaming) and the registry.
pub mod adapters;
pub mod ports;
pub mod structs;
