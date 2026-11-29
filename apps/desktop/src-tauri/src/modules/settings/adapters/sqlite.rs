//! The app's settings live in the library database's `settings` table.
use serde_json::Value;

use crate::database::GameRepository;
use crate::modules::settings::ports::settings_store::SettingsStore;

impl SettingsStore for GameRepository {
    fn read_value(&self, key: &str) -> Result<Option<Value>, String> {
        self.get_setting(key).map_err(|err| err.to_string())
    }

    fn write_value(&self, key: &str, value: &Value) -> Result<(), String> {
        self.set_setting(key, value).map_err(|err| err.to_string())
    }
}
