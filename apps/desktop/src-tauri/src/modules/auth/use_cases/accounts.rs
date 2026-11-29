//! Listing accounts and signing out, for every provider through the auth port.
use crate::modules::auth::adapters::{all, get};
use crate::modules::auth::structs::ports::{AccountStatus, AuthContext};

pub fn list(ctx: &AuthContext<'_>) -> Result<Vec<AccountStatus>, String> {
    all().iter().map(|provider| provider.status(ctx)).collect()
}

/// Forgets `provider`'s saved sign-in. Only Settings → Sign out calls this.
pub fn sign_out(provider: &str, ctx: &AuthContext<'_>) -> Result<(), String> {
    get(provider)?.sign_out(ctx)
}
