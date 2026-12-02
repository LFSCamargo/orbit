//! Bounded Steam appmanifest reader for user-selected library roots.
use crate::modules::clients::adapters::steam::common::install::find_game_executable;
use crate::utils::fs::read_text_capped;
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};
pub(crate) const MANIFEST_LIMIT: u64 = 256 * 1024;

/// `steamapps/appmanifest_<id>.acf`, the file Steam keeps for one installed app.
pub fn manifest_path(steamapps: &Path, app_id: &str) -> PathBuf {
    steamapps.join(format!("appmanifest_{app_id}.acf"))
}

/// A non-empty field of an appmanifest.
fn field(content: &str, key: &str) -> Option<String> {
    super::vdf::field(content, key).filter(|value| !value.is_empty())
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamInstall {
    pub app_id: String,
    pub title: String,
    pub install_dir: PathBuf,
    pub size_on_disk: Option<i64>,
}
#[derive(Debug, Clone, Default)]
pub struct SteamInstallIndex {
    pub by_id: std::collections::HashMap<String, SteamInstall>,
}
pub(crate) fn install_from_manifest(
    steamapps: &Path,
    app_id: &str,
    fallback_title: &str,
) -> Option<SteamInstall> {
    install_with_executable(steamapps, app_id, fallback_title).map(|(install, _)| install)
}

pub(crate) fn install_with_executable(
    steamapps: &Path,
    app_id: &str,
    fallback_title: &str,
) -> Option<(SteamInstall, PathBuf)> {
    let manifest = manifest_path(steamapps, app_id);
    let manifest = manifest.canonicalize().ok()?;
    if !manifest.starts_with(steamapps.canonicalize().ok()?) {
        return None;
    }
    let content = read_text_capped(&manifest, MANIFEST_LIMIT)?;
    if field(&content, "appid").as_deref() != Some(app_id) || app_id == "228980" {
        return None;
    }
    let installdir = field(&content, "installdir")?;
    if !safe_installdir(&installdir) {
        return None;
    }
    let title = field(&content, "name").unwrap_or_else(|| fallback_title.to_string());
    if is_redistributable(&title) {
        return None;
    }
    // `installdir` is already lexically safe (no `..`, not absolute), so
    // `common/<installdir>` cannot escape by string. The folder itself may be a
    // symlink into a shared library — GameHub points each container's
    // `steamapps/common/<game>` at `~/GameHub/steamapps/common/<game>` — so the
    // canonical target legitimately resolves outside this `steamapps`. Only
    // require that it resolves to a real directory holding the game.
    let install_dir = steamapps.join("common").join(&installdir);
    let canonical = install_dir.canonicalize().ok()?;
    if !canonical.is_dir() {
        return None;
    }
    let executable = find_game_executable(&canonical)?;
    let size_on_disk = field(&content, "SizeOnDisk").and_then(|value| value.parse().ok());
    Some((
        SteamInstall {
            app_id: app_id.to_string(),
            title,
            install_dir: canonical,
            size_on_disk,
        },
        executable,
    ))
}

/// The validated `installdir` of one app's manifest, wherever that manifest
/// lives (a container's Steam keeps its own copy of a library game's manifest).
pub(crate) fn installdir_in(manifest: &Path, app_id: &str) -> Option<String> {
    let metadata = fs::metadata(manifest).ok()?;
    if !metadata.is_file() || metadata.len() > MANIFEST_LIMIT {
        return None;
    }
    let mut content = String::new();
    fs::File::open(manifest)
        .ok()?
        .take(MANIFEST_LIMIT)
        .read_to_string(&mut content)
        .ok()?;
    if field(&content, "appid").as_deref() != Some(app_id) {
        return None;
    }
    let installdir = field(&content, "installdir")?;
    let title = field(&content, "name").unwrap_or_default();
    (safe_installdir(&installdir) && !is_redistributable(&title)).then_some(installdir)
}

fn safe_installdir(value: &str) -> bool {
    let path = Path::new(value);
    !value.is_empty()
        && value.len() <= 200
        && !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn is_redistributable(title: &str) -> bool {
    title.to_ascii_lowercase().contains("steamworks")
}

/// Sizes Steam records for one installed app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ManifestSizes {
    pub size_on_disk: Option<i64>,
    pub bytes_to_download: Option<i64>,
}

/// Reads `SizeOnDisk` and `BytesToDownload` from an appmanifest without
/// walking the game folder. Bounded to `MANIFEST_LIMIT` bytes.
pub(crate) fn manifest_sizes(manifest: &Path) -> ManifestSizes {
    let Some(content) = read_text_capped(manifest, MANIFEST_LIMIT) else {
        return ManifestSizes::default();
    };
    let number = |key: &str| {
        field(&content, key)
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| *value > 0)
    };
    ManifestSizes {
        size_on_disk: number("SizeOnDisk"),
        bytes_to_download: number("BytesToDownload"),
    }
}

#[cfg(test)]
mod manifest_size_tests {
    use super::*;

    #[test]
    fn reads_steam_sizes_from_an_appmanifest() {
        let dir = std::env::temp_dir().join(format!("orbit-manifest-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let manifest = dir.join("appmanifest_570.acf");
        fs::write(
            &manifest,
            "\"AppState\"\n{\n\t\"appid\"\t\t\"570\"\n\t\"SizeOnDisk\"\t\t\"4096\"\n\t\"BytesToDownload\"\t\t\"2048\"\n}\n",
        )
        .unwrap();
        assert_eq!(
            manifest_sizes(&manifest),
            ManifestSizes {
                size_on_disk: Some(4096),
                bytes_to_download: Some(2048),
            }
        );
        assert_eq!(
            manifest_sizes(&dir.join("missing.acf")),
            ManifestSizes::default()
        );
        let _ = fs::remove_dir_all(dir);
    }
}
