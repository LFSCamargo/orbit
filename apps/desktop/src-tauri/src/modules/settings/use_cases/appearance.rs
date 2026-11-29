//! Appearance settings: the app icon.
//!
//! Dev builds keep their own choice, so a dev Orbit sharing the library
//! database never changes the installed Orbit's icon.
use crate::modules::settings::ports::settings_store::SettingsStore;
use crate::modules::settings::structs::ports::Setting;
use crate::themes::app_icons::{self, AppIcon};

pub const APP_ICON: Setting<String> = Setting::new("appIcon");
pub const DEV_APP_ICON: Setting<String> = Setting::new("appIconDev");

fn setting(dev: bool) -> &'static Setting<String> {
    if dev {
        &DEV_APP_ICON
    } else {
        &APP_ICON
    }
}

/// The chosen icon, or Classic.
pub fn selected_app_icon(store: &dyn SettingsStore, dev: bool) -> AppIcon {
    app_icons::resolve(setting(dev).get(store).as_deref())
}

/// Saves `id` when this build offers it.
pub fn select_app_icon(store: &dyn SettingsStore, dev: bool, id: &str) -> Result<AppIcon, String> {
    let icon = app_icons::find(id).ok_or_else(|| format!("Orbit has no app icon called {id}"))?;
    setting(dev).save(store, &icon.id.to_string())?;
    Ok(icon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::settings::structs::adapters::MemorySettings;

    #[test]
    fn a_new_install_shows_the_default_icon() {
        let store = MemorySettings::default();
        assert_eq!(selected_app_icon(&store, false).id, "classic");
        assert_eq!(selected_app_icon(&store, true).id, "classic");
    }

    #[test]
    fn choosing_an_icon_saves_it() {
        let store = MemorySettings::default();
        assert_eq!(select_app_icon(&store, false, "relic").unwrap().id, "relic");
        assert_eq!(selected_app_icon(&store, false).id, "relic");
    }

    #[test]
    fn dev_and_production_choices_are_kept_apart() {
        let store = MemorySettings::default();
        select_app_icon(&store, true, "pixel").unwrap();
        assert_eq!(selected_app_icon(&store, false).id, "classic");
        select_app_icon(&store, true, "classic").unwrap();
        select_app_icon(&store, true, "pixel").unwrap();
        select_app_icon(&store, false, "crimson").unwrap();
        assert_eq!(selected_app_icon(&store, true).id, "pixel");
    }

    #[test]
    fn unknown_icons_are_refused_and_change_nothing() {
        let store = MemorySettings::default();
        select_app_icon(&store, false, "glass").unwrap();
        assert!(select_app_icon(&store, false, "nope").is_err());
        assert!(select_app_icon(&store, true, "").is_err());
        assert_eq!(selected_app_icon(&store, false).id, "glass");
    }
}
