//! Compatibility settings: the global Windows compatibility settings, active
//! component versions, the Orbit Wine choice and per-game crash fallbacks.
use std::collections::HashMap;

use crate::modules::compatibility::adapters::wine::settings::CompatibilitySettings;
use crate::modules::compatibility::use_cases::components::selections::{
    ActiveComponents, ComponentViews,
};

use crate::modules::settings::structs::ports::Setting;

pub const GLOBAL: Setting<CompatibilitySettings> =
    Setting::new("windows-compatibility-settings-v1");
pub const ACTIVE_COMPONENTS: Setting<ActiveComponents> =
    Setting::new("windows-compatibility-active-components-v1");
pub const COMPONENT_VIEWS: Setting<ComponentViews> =
    Setting::new("windows-compatibility-component-views-v1");
/// The Orbit Wine build Play uses; unset means the newest installed.
pub const ORBIT_WINE_PIN: Setting<Option<String>> = Setting::new("orbit-wine-version-v1");
/// An Orbit Wine update the person chose to skip.
pub const ORBIT_WINE_SKIP: Setting<String> = Setting::new("orbit-wine-update-skipped-v1");
/// The Wine binary picked in Compatibility.
pub const WINE_RUNTIME: Setting<String> = Setting::new("wine-runtime");
/// App id → crash fallback step (see `launching::fixes`).
pub const CRASH_FALLBACKS: Setting<HashMap<String, u8>> = Setting::new("game-crash-fallbacks-v1");
