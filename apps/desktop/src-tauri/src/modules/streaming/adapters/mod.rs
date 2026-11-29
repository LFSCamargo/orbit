//! Streaming adapters and the registry. A new service adds a folder here,
//! its declaration in `structs/adapters.rs`, and an entry in [`all`].
pub mod xcloud;

use crate::modules::streaming::ports::stream_provider::StreamProvider;
use crate::modules::streaming::structs::adapters::Xcloud;

pub fn all() -> [&'static dyn StreamProvider; 1] {
    [&Xcloud]
}

pub fn get(id: &str) -> Result<&'static dyn StreamProvider, String> {
    all()
        .into_iter()
        .find(|provider| provider.id() == id)
        .ok_or_else(|| format!("Unknown streaming service: {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xcloud_is_registered() {
        assert!(get("xcloud").is_ok());
        assert!(get("geforce-now").is_err());
    }
}
