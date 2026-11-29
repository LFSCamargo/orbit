//! Data the auth ports exchange.
use crate::database::GameRepository;
use serde::Serialize;
use std::path::Path;

/// One provider's account, as Settings shows it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub provider: &'static str,
    pub label: &'static str,
    pub signed_in: bool,
    /// Account name or gamertag; never a token.
    pub account_name: Option<String>,
}

pub struct AuthContext<'a> {
    pub repo: &'a GameRepository,
    /// Orbit's Application Support folder.
    pub data_dir: &'a Path,
}
