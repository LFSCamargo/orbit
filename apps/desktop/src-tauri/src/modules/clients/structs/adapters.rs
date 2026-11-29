//! The client adapters. Each one's port implementation lives in `adapters/`.

/// The Steam for Mac app Orbit starts hidden for downloads and macOS games.
pub struct SteamMac;

/// The Steam for Windows clients in Orbit's Wine prefixes.
pub struct SteamWindows;
