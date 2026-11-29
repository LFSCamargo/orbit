//! Account adapters and the registry. A new provider (Epic) adds a folder
//! here, its declaration in `structs/adapters.rs`, and an entry in [`all`].
pub mod steam;
pub mod xbox;
use crate::modules::auth::ports::auth_provider::AuthProvider;
use crate::modules::auth::structs::adapters::SteamAuth;
use crate::modules::auth::structs::adapters::XboxAuth;

pub fn all() -> [&'static dyn AuthProvider; 2] {
    [&SteamAuth, &XboxAuth]
}

pub fn get(id: &str) -> Result<&'static dyn AuthProvider, String> {
    all()
        .into_iter()
        .find(|provider| provider.id() == id)
        .ok_or_else(|| format!("Unknown account provider: {id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_have_unique_ids() {
        let ids: Vec<_> = all().iter().map(|provider| provider.id()).collect();
        assert_eq!(ids, ["steam", "xbox"]);
        assert!(get("steam").is_ok());
        assert!(get("epic").is_err());
    }
}
