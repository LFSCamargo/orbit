use crate::modules::auth::ports::auth_provider::AuthProvider;
use crate::modules::auth::structs::adapters::SteamAuth;
use crate::modules::auth::structs::ports::AccountStatus;
use crate::modules::auth::structs::ports::AuthContext;

use super::account;

impl AuthProvider for SteamAuth {
    fn id(&self) -> &'static str {
        "steam"
    }

    fn label(&self) -> &'static str {
        "Steam"
    }

    fn status(&self, ctx: &AuthContext<'_>) -> Result<AccountStatus, String> {
        let status = account::status(ctx.repo)?;
        Ok(AccountStatus {
            provider: self.id(),
            label: self.label(),
            signed_in: status.signed_in,
            account_name: status.account_name,
        })
    }

    fn sign_out(&self, ctx: &AuthContext<'_>) -> Result<(), String> {
        account::disconnect(ctx.repo, ctx.data_dir)
    }
}
