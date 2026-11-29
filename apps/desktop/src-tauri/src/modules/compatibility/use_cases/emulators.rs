//! Which emulator plays a game file.
use crate::modules::compatibility::adapters::all;
use crate::modules::compatibility::ports::emulator::Emulator;
use std::path::Path;

/// The emulator that plays `path`, if any.
pub fn for_file(path: &Path) -> Option<&'static dyn Emulator> {
    all().into_iter().find(|emulator| emulator.opens(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_roms_open_in_astris_and_other_files_in_none() {
        assert_eq!(
            for_file(Path::new("/Games/Zelda.nsp")).map(|e| e.process_name()),
            Some("Astris")
        );
        assert!(for_file(Path::new("/Games/notes.txt")).is_none());
    }
}
