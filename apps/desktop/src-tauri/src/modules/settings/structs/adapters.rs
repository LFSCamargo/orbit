//! The settings adapters. Each one's port implementation lives in `adapters/`.

/// Settings held in memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemorySettings(
    pub(crate) std::cell::RefCell<std::collections::HashMap<String, serde_json::Value>>,
);
