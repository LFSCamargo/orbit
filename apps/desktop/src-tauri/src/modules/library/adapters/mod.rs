//! Library adapters, one folder per provider, and the registry that is the
//! single dispatch point from a stored `GameProvider` to its `Provider`.
//! Adding a provider: a `GameProvider` variant, a folder here, its declaration
//! in `structs/adapters.rs`, and one arm in [`adapter`] and [`all`].
pub mod astris;
pub mod manual;
pub mod native;
pub mod steam;
pub mod xbox;

use crate::models::GameProvider;
use crate::modules::library::ports::provider::Provider;
use crate::modules::library::structs::adapters::{
    AstrisProvider, ManualProvider, NativeProvider, SteamProvider, XboxProvider,
};

pub fn adapter(id: &GameProvider) -> &'static dyn Provider {
    match id {
        GameProvider::Astris => &AstrisProvider,
        GameProvider::Steam => &SteamProvider,
        GameProvider::Native => &NativeProvider,
        GameProvider::Manual => &ManualProvider,
        GameProvider::Xcloud => &XboxProvider,
    }
}

/// Every provider, in Settings → Import order.
pub fn all() -> [&'static dyn Provider; 5] {
    [
        &AstrisProvider,
        &SteamProvider,
        &NativeProvider,
        &ManualProvider,
        &XboxProvider,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: [GameProvider; 5] = [
        GameProvider::Astris,
        GameProvider::Steam,
        GameProvider::Native,
        GameProvider::Manual,
        GameProvider::Xcloud,
    ];

    #[test]
    fn every_provider_has_its_own_adapter() {
        for id in EVERY {
            assert_eq!(adapter(&id).id(), id);
        }
        let listed: Vec<GameProvider> = all().iter().map(|p| p.id()).collect();
        assert_eq!(listed, EVERY.to_vec());
    }
}
