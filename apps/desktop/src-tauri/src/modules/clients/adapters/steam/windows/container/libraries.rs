//! The Steam libraries the container client sees, kept in step with Orbit's.
use super::*;

/// Put Valve's client back where the game and Orbit expect it.
pub(crate) fn restore_steam_exe(root: &Path) {
    let steam = root.join("steam.exe");
    let kept = root.join(KEPT_SUFFIX);
    if !steam.exists() && kept.is_file() {
        let _ = std::fs::rename(&kept, &steam);
    }
}

/// A container sees extra libraries through links in its own `C:` library, so
/// only that library is kept. Earlier builds appended the same drive library on
/// every launch, which Steam then reports as "not mounted".
/// Wine drives this container maps to install locations the person picked.
pub(crate) fn orbit_libraries(prefix: &Path) -> Vec<String> {
    crate::modules::storage::use_cases::locations::libraries()
        .iter()
        .filter_map(|library| {
            crate::modules::storage::adapters::steam::client_library::mapped_wine_drive(
                prefix, library,
            )
        })
        .collect()
}

pub(crate) fn repair_library_folders(root: &Path, keep: &[String]) {
    for file in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
        let path = root.join(file);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(repaired) = known_libraries(&text, keep) {
            let _ = std::fs::write(&path, repaired);
        }
    }
}

/// Keeps the main library and Orbit's install-location drives, once each;
/// drops every other drive library. O(libraries + keep).
pub(crate) fn known_libraries(text: &str, keep: &[String]) -> Option<String> {
    use crate::modules::storage::adapters::steam::client_library::library_key;
    let mut fields = steam_vdf::parse(text).ok()?;
    let (_, steam_vdf::Value::Object(libraries)) = fields.first_mut()? else {
        return None;
    };
    let keep: std::collections::HashSet<String> =
        keep.iter().map(|path| library_key(path)).collect();
    let mut seen = std::collections::HashSet::new();
    let before = libraries.len();
    libraries.retain(|(key, value)| match value {
        steam_vdf::Value::Object(entry) => entry.iter().any(|(name, path)| {
            name.eq_ignore_ascii_case("path")
                && matches!(path, steam_vdf::Value::Text(text)
                    if (is_main_library(text) || keep.contains(&library_key(text)))
                        && seen.insert(library_key(text)))
        }),
        // Non-library keys (contentstatsid and similar) stay.
        steam_vdf::Value::Text(_) => !key.chars().all(|c| c.is_ascii_digit()),
    });
    if libraries.len() == before {
        return None;
    }
    let mut index = 0;
    for (key, value) in libraries.iter_mut() {
        if matches!(value, steam_vdf::Value::Object(_)) {
            *key = index.to_string();
            index += 1;
        }
    }
    Some(steam_vdf::write(&fields))
}

pub(crate) fn is_main_library(path: &str) -> bool {
    path.replace("\\\\", "\\")
        .eq_ignore_ascii_case(r"C:\Program Files (x86)\Steam")
}
