//! The compression adapters. Each one's port implementation lives in `adapters/`.
use crate::modules::compression::adapters::common::Encoder;

/// APFS/HFS+ transparent compression (decmpfs, LZFSE in the resource fork).
pub struct Afsc;

/// One thread's AFSC state: its reusable LZFSE encoder and buffers.
pub struct AfscWorker(pub(crate) Encoder);
