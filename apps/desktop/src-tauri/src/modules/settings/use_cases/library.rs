//! Library settings.
use crate::modules::settings::structs::ports::Setting;

/// Look up metadata and artwork for newly imported games. On by default.
pub const AUTO_ENRICH_ON_IMPORT: Setting<bool> = Setting::new("autoEnrichOnImport");
