//! Compression settings.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::modules::settings::structs::ports::Setting;

/// Whether installed games are kept compressed, plus individually compressed
/// game folders so Steam updates preserve per-game compression cleanly.
pub const COMPRESSION: Setting<Compression> = Setting::new("game-compression-v1");

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compression {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub compressed_roots: BTreeSet<String>,
}
