//! Data the library ports exchange.
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// TheGamesDB platforms searched when neither the game nor its provider names one.
pub const ANY_METADATA_PLATFORM: &[i64] = &[1, 2, 4971];

/// How Orbit follows a game whose launch hands off to another app and leaves
/// Orbit without a pid of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessTracking {
    /// Matched case-insensitively against running process names.
    pub process_name: &'static str,
    /// The app is the game (an emulator): pids running before launch are told
    /// apart from the new one, and the session ends once none is left.
    pub app_is_game: bool,
}
