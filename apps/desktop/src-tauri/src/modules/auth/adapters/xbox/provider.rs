use crate::modules::auth::ports::auth_provider::AuthProvider;
use crate::modules::auth::structs::adapters::XboxAuth;
use crate::modules::auth::structs::ports::AccountStatus;
use crate::modules::auth::structs::ports::AuthContext;

use super::account;

impl AuthProvider for XboxAuth {
    fn id(&self) -> &'static str {
        "xbox"
    }

    fn label(&self) -> &'static str {
        "Xbox"
    }

    fn status(&self, ctx: &AuthContext<'_>) -> Result<AccountStatus, String> {
        let saved = account::account(&account::session_dir(ctx.data_dir));
        Ok(AccountStatus {
            provider: self.id(),
            label: self.label(),
            signed_in: saved.is_some(),
            account_name: saved.map(|saved| saved.gamertag),
        })
    }

    fn sign_out(&self, ctx: &AuthContext<'_>) -> Result<(), String> {
        account::sign_out(&account::session_dir(ctx.data_dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::GameRepository;

    #[test]
    fn a_missing_xbox_session_reads_as_signed_out() {
        let repo = GameRepository::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!("orbit-xbox-auth-{}", uuid::Uuid::new_v4()));
        let ctx = AuthContext {
            repo: &repo,
            data_dir: &dir,
        };
        let status = XboxAuth.status(&ctx).unwrap();
        assert!(!status.signed_in);
        assert_eq!(status.account_name, None);
        XboxAuth.sign_out(&ctx).unwrap();
    }
}
