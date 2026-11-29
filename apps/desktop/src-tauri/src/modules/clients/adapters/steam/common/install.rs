//! SteamCMD argument construction and progress parsing.
//! The account name is the only identity passed through, never a password.

use std::path::{Path, PathBuf};

use std::collections::VecDeque;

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

/// Shallow search for a game executable. Crash and uninstall helpers are skipped.
/// Breadth-first, at most 400 entries and four levels. O(E), O(E) bounded storage.
/// A root executable is selected before descending into asset/crash folders.
pub fn find_game_executable(root: &Path) -> Option<PathBuf> {
    let mut directories = VecDeque::from([(root.to_path_buf(), 0usize)]);
    let mut seen = 0usize;
    while let Some((directory, depth)) = directories.pop_front() {
        if depth >= 4 || seen >= 400 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(directory) else {
            continue;
        };
        let mut best: Option<PathBuf> = None;
        for entry in entries.take(400 - seen) {
            seen += 1;
            let Ok(entry) = entry else {
                continue;
            };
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
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !name.ends_with(".exe")
                || ["uninstall", "crash", "setup"]
                    .iter()
                    .any(|word| name.contains(word))
            {
                continue;
            }
            let path = entry.path();
            if best.as_ref().is_none_or(|previous| path < *previous) {
                best = Some(path);
            }
        }
        if best.is_some() {
            return best;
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
        fs::write(root.join("uninstall.exe"), b"no").unwrap();
        fs::write(root.join("bin").join("game.exe"), b"yes").unwrap();
        fs::write(root.join("UnityCrashHandler64.exe"), b"no").unwrap();
        let found = find_game_executable(&root).unwrap();
        assert!(found.ends_with("game.exe"));
        let _ = fs::remove_dir_all(root);
    }
}
