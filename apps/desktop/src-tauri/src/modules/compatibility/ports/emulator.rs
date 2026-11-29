//! Emulators Orbit opens game files with. `Emulator` is the port; each
//! emulator is an adapter listed in [`all`].
use std::path::{Path, PathBuf};

pub trait Emulator: Send + Sync {
    /// The macOS process Orbit follows and moves onto its screen.
    fn process_name(&self) -> &'static str;
    /// The installed app, when there is one.
    fn app_path(&self) -> Option<PathBuf>;
    /// Whether this emulator plays `path` (by file type).
    fn opens(&self, path: &Path) -> bool;
}
