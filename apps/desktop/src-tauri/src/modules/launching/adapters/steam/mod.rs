//! Steam launch adapters: Steam for Windows hosts the Wine session
//! (`host`, `play`), Steam for Mac runs macOS titles (`mac`), and
//! `hooks` runs Steam's work around every session.
pub mod helper_priority;
pub mod hooks;
pub mod host;
pub mod mac;
pub mod play;
pub mod play_config;
