//! Xbox and Xbox Cloud Gaming settings.
use crate::modules::settings::structs::ports::Setting;

/// The Xbox store market the cloud catalog is read in (`en-US`, `pt-BR`).
pub const MARKET: Setting<String> = Setting::new("xbox-market");
