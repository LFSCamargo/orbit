//! Astris plays Nintendo Switch `.nsp` and `.xci` files.
use crate::modules::compatibility::structs::adapters::Astris;
use std::path::{Path, PathBuf};

use crate::modules::compatibility::ports::emulator::Emulator;

pub const PROCESS_NAME: &str = "Astris";
const APP: &str = "/Applications/Astris.app";

impl Emulator for Astris {
    fn process_name(&self) -> &'static str {
        PROCESS_NAME
    }

    fn app_path(&self) -> Option<PathBuf> {
        Some(PathBuf::from(APP)).filter(|path| path.is_dir())
    }

    fn opens(&self, path: &Path) -> bool {
        crate::utils::macos_apps::is_switch_rom(path)
    }
}
