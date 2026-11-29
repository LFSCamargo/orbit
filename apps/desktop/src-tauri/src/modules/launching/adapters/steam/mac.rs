//! Plays a game through Steam for Mac.
use anyhow::{bail, Result};

/// Steam for Mac starts fully hidden; only the game shows. It is quit again
/// when the session ends (`crate::modules::clients::adapters::steam::mac::client`).
pub fn run_game(app_id: &str) -> Result<()> {
    let url = format!("steam://rungameid/{app_id}");
    #[cfg(target_os = "macos")]
    {
        crate::modules::clients::adapters::steam::mac::client::set_playing(true);
        if let Err(error) = crate::modules::clients::adapters::steam::mac::client::open_url(&url) {
            crate::modules::clients::adapters::steam::mac::client::set_playing(false);
            bail!(error);
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    crate::modules::launching::use_cases::launcher::open_url(&url)
}
