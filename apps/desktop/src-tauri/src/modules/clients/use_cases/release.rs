//! Releasing the game clients Orbit started and no longer needs.
use std::path::Path;

use crate::modules::clients::adapters::get;

/// Quits the idle copies of one client; an unknown id is logged and ignored.
pub fn release_idle(client: &str, keep: Option<&Path>) {
    match get(client) {
        Ok(client) => client.release_idle(keep),
        Err(error) => eprintln!("[orbit] {error}"),
    }
}
