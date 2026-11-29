//! Game compression.
//!
//! - `ports/codec.rs`: `Codec` (compresses one file in place) and its `CodecWorker`.
//! - `structs/ports.rs`: a file's outcome; `structs/adapters.rs`: the codecs.
//! - `adapters/`: `afsc` (APFS/HFS+ decmpfs with LZFSE) and the registry.
//! - `use_cases/`: compression jobs, folder walks and targets.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;
