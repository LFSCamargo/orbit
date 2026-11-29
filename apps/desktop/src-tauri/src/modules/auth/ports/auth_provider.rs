//! The auth port: every account a provider signs in with, in one shape.
use crate::modules::auth::structs::ports::{AccountStatus, AuthContext};

pub trait AuthProvider: Send + Sync {
    /// Stable id: `steam`, `xbox`.
    fn id(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn status(&self, ctx: &AuthContext<'_>) -> Result<AccountStatus, String>;
    /// Forgets the saved sign-in. Only Settings → Sign out calls this.
    fn sign_out(&self, ctx: &AuthContext<'_>) -> Result<(), String>;
}
