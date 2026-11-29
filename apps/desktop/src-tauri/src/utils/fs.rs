//! Bounded file reads shared by every importer and provider.
use std::fs;
use std::io::Read;
use std::path::Path;

/// Why [`remove_inside`] refused or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveError {
    /// The path resolves outside the root, or is the root itself.
    Outside,
    /// The path's folder could not be resolved, or it has no name.
    Unresolved,
    Io(String),
}

/// Deletes `target` only when it resolves inside `root` and is not `root`
/// itself. Only the parent folder is resolved, so a symlink is unlinked and
/// never followed. Returns the bytes freed (0 for a missing path or a link).
/// `root` must already be canonical.
pub fn remove_inside(target: &Path, root: &Path) -> Result<u64, RemoveError> {
    let Ok(meta) = fs::symlink_metadata(target) else {
        return Ok(0);
    };
    let parent = target
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .ok_or(RemoveError::Unresolved)?;
    let name = target.file_name().ok_or(RemoveError::Unresolved)?;
    let resolved = parent.join(name);
    if !resolved.starts_with(root) || resolved == root {
        return Err(RemoveError::Outside);
    }
    let io = |err: std::io::Error| RemoveError::Io(err.to_string());
    if meta.file_type().is_symlink() {
        fs::remove_file(&resolved).map_err(io)?;
        return Ok(0);
    }
    if meta.is_dir() {
        let bytes = crate::utils::size::path_size_bytes(&resolved).unwrap_or(0);
        fs::remove_dir_all(&resolved).map_err(io)?;
        return Ok(u64::try_from(bytes).unwrap_or(0));
    }
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::fs::MetadataExt;
        meta.blocks().saturating_mul(512).max(meta.len())
    };
    #[cfg(not(unix))]
    let bytes = meta.len();
    fs::remove_file(&resolved).map_err(io)?;
    Ok(bytes)
}

/// A regular file's text, or `None` when it is missing, not a file, not UTF-8
/// or longer than `limit` bytes. At most `limit + 1` bytes are ever read.
pub fn read_text_capped(path: &Path, limit: u64) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(limit + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= limit).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_small_regular_files() {
        let dir = std::env::temp_dir().join(format!("orbit-fs-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        fs::write(&file, "12345").unwrap();
        assert_eq!(read_text_capped(&file, 5).as_deref(), Some("12345"));
        assert!(read_text_capped(&file, 4).is_none());
        assert!(read_text_capped(&dir, 1024).is_none());
        assert!(read_text_capped(&dir.join("missing"), 1024).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
