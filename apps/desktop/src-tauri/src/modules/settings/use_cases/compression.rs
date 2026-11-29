//! Compression settings.
use serde::{Deserialize, Serialize};

use crate::modules::settings::structs::ports::Setting;

/// Whether installed games are kept compressed. Off by default.
pub const COMPRESSION: Setting<Compression> = Setting::new("game-compression-v1");

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compression {
    pub enabled: bool,
}
