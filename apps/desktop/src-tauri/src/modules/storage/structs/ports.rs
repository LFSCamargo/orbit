//! Data the storage ports exchange.
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UninstallReport {
    pub removed_bytes: i64,
    /// True when saves were asked to go but the prefix holds a Steam sign-in.
    pub kept_prefix: bool,
}

/// How an update started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStart {
    /// Orbit's download queue runs it and reports progress.
    Queued,
    /// The provider's own client, already open, does it.
    InClient,
}
