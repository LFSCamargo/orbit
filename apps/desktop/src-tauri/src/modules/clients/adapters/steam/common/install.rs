//! SteamCMD argument construction and progress parsing.
//! The account name is the only identity passed through, never a password.

use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Bounded search caps for game executable discovery.
const MAX_SEARCH_DEPTH: usize = 4;
const MAX_SEARCH_ENTRIES: usize = 2_000;

/// Helper/installer executable name fragments that should never be picked as
/// the primary game binary (e.g. RE Engine's `InstallerMessage.exe`, crash
/// reporters, redistributables, and uninstallers).
const SKIPPED_EXE_KEYWORDS: &[&str] = &[
    "uninstall",
    "installer",
    "crash",
    "setup",
    "redist",
    "prereq",
];

fn has_mz_header(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic).is_ok() && &magic == b"MZ"
}

pub fn valid_app_id(app_id: &str) -> bool {
    !app_id.is_empty()
        && app_id.len() <= 10
        && app_id.chars().all(|c| c.is_ascii_digit())
        && app_id != "0"
}

pub fn install_dir(session_dir: &Path, app_id: &str) -> Result<PathBuf, String> {
    if !valid_app_id(app_id) {
        return Err("Steam app id must be a number".into());
    }
    let dir = session_dir.join("games").join(app_id);
    if dir
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("Install directory escapes the Steam session folder".into());
    }
    Ok(dir)
}

/// Shallow search for a game executable. Hidden/AppleDouble sidecars (`._*`),
/// non-MZ files, and crash/installer/uninstall helpers are skipped.
/// Breadth-first, bounded to `MAX_SEARCH_ENTRIES` entries and `MAX_SEARCH_DEPTH`
/// levels: O(E) time, O(E) bounded storage. A root executable is selected before
/// descending into subfolders; within a directory, the largest valid MZ
/// executable wins (tie-broken lexicographically).
pub fn find_game_executable(root: &Path) -> Option<PathBuf> {
    let mut directories = VecDeque::from([(root.to_path_buf(), 0usize)]);
    let mut seen = 0usize;
    while let Some((directory, depth)) = directories.pop_front() {
        if depth >= MAX_SEARCH_DEPTH || seen >= MAX_SEARCH_ENTRIES {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        let mut best: Option<(u64, PathBuf)> = None;
        for entry in entries.take(MAX_SEARCH_ENTRIES - seen) {
            seen += 1;
            let Ok(entry) = entry else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            // Skip dotfiles and macOS AppleDouble metadata sidecars (`._*`) on
            // external exFAT/FAT drives before descending or matching `.exe`.
            if name.starts_with('.') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                directories.push_back((entry.path(), depth + 1));
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            if !name.ends_with(".exe")
                || SKIPPED_EXE_KEYWORDS.iter().any(|word| name.contains(word))
            {
                continue;
            }
            let path = entry.path();
            if !has_mz_header(&path) {
                continue;
            }
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            let is_better = best.as_ref().is_none_or(|(best_size, best_path)| {
                size > *best_size || (size == *best_size && path < *best_path)
            });
            if is_better {
                best = Some((size, path));
            }
        }
        if let Some((_, path)) = best {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn god_of_war_root_executable_is_not_hidden_by_large_crash_data() {
        let root = std::env::temp_dir().join(format!("orbit-gow-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join(".crashdata/content")).unwrap();
        for n in 0..450 {
            fs::write(root.join(format!(".crashdata/content/{n}.bin")), b"asset").unwrap();
        }
        fs::write(root.join("GoW.exe"), b"MZ").unwrap();
        assert_eq!(find_game_executable(&root), Some(root.join("GoW.exe")));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_the_shallow_game_executable_and_skips_uninstallers() {
        let root = std::env::temp_dir().join(format!("orbit-steam-exe-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::write(root.join("uninstall.exe"), b"MZno").unwrap();
        fs::write(root.join("bin").join("game.exe"), b"MZyes").unwrap();
        fs::write(root.join("UnityCrashHandler64.exe"), b"MZno").unwrap();
        let found = find_game_executable(&root).unwrap();
        assert!(found.ends_with("game.exe"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn skips_appledouble_sidecars_and_installer_helpers_and_prefers_main_game_exe() {
        // Regression: Resident Evil Requiem on an exFAT external drive has
        // `._*` AppleDouble sidecars (no MZ header) plus `CrashReport.exe` and
        // `InstallerMessage.exe`, both of which sorted ahead of `re9.exe`.
        let root = std::env::temp_dir().join(format!("orbit-re9-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let apple_double = [0x00, 0x05, 0x16, 0x07, 0x00, 0x02, 0x00, 0x00];
        fs::write(root.join("._CrashReport.exe"), apple_double).unwrap();
        fs::write(root.join("._InstallerMessage.exe"), apple_double).unwrap();
        fs::write(root.join("._re9.exe"), apple_double).unwrap();
        let mut crash = vec![0u8; 4096];
        crash[..2].copy_from_slice(b"MZ");
        fs::write(root.join("CrashReport.exe"), &crash).unwrap();
        let mut installer = vec![0u8; 1024];
        installer[..2].copy_from_slice(b"MZ");
        fs::write(root.join("InstallerMessage.exe"), &installer).unwrap();
        let mut game = vec![0u8; 8192];
        game[..2].copy_from_slice(b"MZ");
        fs::write(root.join("re9.exe"), &game).unwrap();

        assert_eq!(find_game_executable(&root), Some(root.join("re9.exe")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn skips_non_mz_executables_and_prefers_larger_valid_executable() {
        let root = std::env::temp_dir().join(format!("orbit-mz-exe-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a_stub.exe"), b"not-a-pe").unwrap();
        let mut helper = vec![0u8; 256];
        helper[..2].copy_from_slice(b"MZ");
        fs::write(root.join("a_helper.exe"), &helper).unwrap();
        let mut main_exe = vec![0u8; 4096];
        main_exe[..2].copy_from_slice(b"MZ");
        fs::write(root.join("z_game.exe"), &main_exe).unwrap();

        assert_eq!(find_game_executable(&root), Some(root.join("z_game.exe")));
        fs::remove_file(root.join("a_helper.exe")).unwrap();
        fs::remove_file(root.join("z_game.exe")).unwrap();
        assert_eq!(find_game_executable(&root), None);
        let _ = fs::remove_dir_all(root);
    }
}
