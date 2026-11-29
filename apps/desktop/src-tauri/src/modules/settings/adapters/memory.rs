//! Settings held in memory, for tests.
use serde_json::Value;

use crate::modules::settings::ports::settings_store::SettingsStore;
use crate::modules::settings::structs::adapters::MemorySettings;

impl SettingsStore for MemorySettings {
    fn read_value(&self, key: &str) -> Result<Option<Value>, String> {
        Ok(self.0.borrow().get(key).cloned())
    }

    fn write_value(&self, key: &str, value: &Value) -> Result<(), String> {
        self.0.borrow_mut().insert(key.to_string(), value.clone());
        Ok(())
    }
}
