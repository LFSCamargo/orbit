//! The settings port. A [`SettingsStore`] holds JSON values by key; a
//! [`Setting`] is one typed key read and written through any store.

use serde_json::Value;

/// Where settings live. `GameRepository` (SQLite) is the app's adapter;
/// `store::MemorySettings` backs tests.
pub trait SettingsStore {
    fn read_value(&self, key: &str) -> Result<Option<Value>, String>;
    fn write_value(&self, key: &str, value: &Value) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::settings::structs::adapters::MemorySettings;
    use crate::modules::settings::structs::ports::Setting;

    const COUNT: Setting<u32> = Setting::new("count");

    #[test]
    fn typed_settings_round_trip_and_tolerate_other_shapes() {
        let store = MemorySettings::default();
        assert_eq!(COUNT.load(&store), Ok(None));
        assert_eq!(COUNT.get_or_default(&store), 0);
        COUNT.save(&store, &7).unwrap();
        assert_eq!(COUNT.get(&store), Some(7));
        store
            .write_value("count", &serde_json::json!("seven"))
            .unwrap();
        assert!(COUNT.load(&store).is_err());
        assert_eq!(COUNT.load_lossy(&store), Ok(None));
        assert_eq!(COUNT.get(&store), None);
    }
}
