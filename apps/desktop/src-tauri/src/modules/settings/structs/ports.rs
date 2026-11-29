//! Data the settings ports exchange.
use crate::modules::settings::ports::settings_store::SettingsStore;
use serde::{de::DeserializeOwned, Serialize};
use std::marker::PhantomData;

/// One stored setting: its key and the shape of its value.
pub struct Setting<T> {
    pub key: &'static str,
    shape: PhantomData<fn() -> T>,
}

impl<T: Serialize + DeserializeOwned> Setting<T> {
    pub const fn new(key: &'static str) -> Self {
        Self {
            key,
            shape: PhantomData,
        }
    }

    /// The stored value. Errors when the store fails or the value has another shape.
    pub fn load(&self, store: &dyn SettingsStore) -> Result<Option<T>, String> {
        store
            .read_value(self.key)?
            .map(|value| serde_json::from_value(value).map_err(|err| err.to_string()))
            .transpose()
    }

    /// The stored value; one with another shape reads as unset.
    pub fn load_lossy(&self, store: &dyn SettingsStore) -> Result<Option<T>, String> {
        Ok(store
            .read_value(self.key)?
            .and_then(|value| serde_json::from_value(value).ok()))
    }

    /// The stored value, or `None` when it is unset, unreadable or malformed.
    pub fn get(&self, store: &dyn SettingsStore) -> Option<T> {
        self.load_lossy(store).ok().flatten()
    }

    pub fn get_or_default(&self, store: &dyn SettingsStore) -> T
    where
        T: Default,
    {
        self.get(store).unwrap_or_default()
    }

    pub fn save(&self, store: &dyn SettingsStore, value: &T) -> Result<(), String> {
        let value = serde_json::to_value(value).map_err(|err| err.to_string())?;
        store.write_value(self.key, &value)
    }
}
