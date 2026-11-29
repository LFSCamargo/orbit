//! Data the compatibility ports exchange.
use std::collections::BTreeMap;

#[derive(Default)]
pub struct GraphicsLinks {
    pub overrides: String,
    pub dll_path: Option<String>,
    pub env: BTreeMap<String, String>,
}
