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

/// Atomically write sensitive data to `path` with mode `0600` (owner-only) on Unix,
/// refusing symlinks via `O_NOFOLLOW` so secret tokens are never briefly world-readable.
pub fn write_private_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    if path
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_symlink())
    {
        return Err("Refusing to write private file through a symlink".into());
    }
    let tmp_name = format!(
        ".{}.tmp-{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("secret"),
        uuid::Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    let write_result = (|| -> Result<(), String> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let mut file = options.open(&tmp_path).map_err(|err| err.to_string())?;
        file.write_all(bytes).map_err(|err| err.to_string())?;
        file.sync_all().map_err(|err| err.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    Ok(())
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

    #[cfg(unix)]
    #[test]
    fn writes_private_files_mode_0600_and_rejects_symlinks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("orbit-priv-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("token.json");
        write_private_file(&secret, b"secret-token").unwrap();
        let mode = fs::metadata(&secret).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(fs::read(&secret).unwrap(), b"secret-token");

        let link = dir.join("link.json");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        assert!(write_private_file(&link, b"overwrite").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
