//! Orbit and Orbit Dev share this advisory lock for the lifetime of a tracked game.
use anyhow::{bail, Context, Result};
use std::fs::{File, TryLockError};
use std::path::Path;

pub(super) fn acquire(directory: &Path) -> Result<File> {
    // Keep the inode in place after unlock so concurrent opens always contend on the same file.
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("game-session.lock"))
        .context("Could not open the game session lock")?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => bail!("A game session is already active in Orbit"),
        Err(TryLockError::Error(error)) => Err(error).context("Could not lock the game session"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_launchers_contend_until_the_game_session_ends() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        let first = acquire(&dir).unwrap();
        assert!(acquire(&dir)
            .unwrap_err()
            .to_string()
            .contains("already active"));
        drop(first);
        drop(acquire(&dir).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
