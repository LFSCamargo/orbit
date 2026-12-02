use super::{detection::WineInstallation, process};
use anyhow::{bail, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
    time::Duration,
};

pub fn game_directory(root: &Path, id: &str) -> Result<PathBuf> {
    if id.is_empty()
        || id.len() > 100
        || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        bail!("Invalid game identifier");
    }
    fs::create_dir_all(root)?;
    let root = root.canonicalize()?;
    let path = root.join(id);
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        bail!("Managed game directory cannot be a symlink");
    }
    fs::create_dir_all(&path)?;
    Ok(path)
}

pub fn prepare(
    dir: &Path,
    runtime: &WineInstallation,
    cancel: &AtomicBool,
    log: &Arc<Mutex<fs::File>>,
) -> Result<PathBuf> {
    let prefix = dir.join("prefix");
    if prefix
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        bail!("Managed prefix cannot be a symlink");
    }
    let marker = dir.join("runtime.json");
    if marker
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        bail!("Runtime marker cannot be a symlink");
    }
    if prefix_ready(&prefix) {
        let previous = read_marker(&marker)?;
        let recorded_stamp = read_stamp(&dir.join(WINE_INF_STAMP_FILE));
        let same_runtime = previous.as_ref().is_some_and(|previous| {
            previous.path == runtime.path && previous.version == runtime.version
        });
        if same_runtime && !needs_wine_inf_refresh(runtime, recorded_stamp.as_deref(), &prefix) {
            return Ok(prefix);
        }
        refresh_wine_inf_prefix(runtime, &prefix, cancel, log)?;
        fs::write(&marker, serde_json::to_vec(runtime)?)?;
        write_stamp(
            &dir.join(WINE_INF_STAMP_FILE),
            wine_inf_stamp(runtime).as_deref(),
        )?;
        return Ok(prefix);
    }
    if prefix.exists() {
        let _ = super::runtime::stop_prefix(runtime, &prefix);
        reset_incomplete(&prefix, &marker)?;
    }
    let result = (|| -> Result<()> {
        wineboot(runtime, &prefix, &["wineboot", "-i"], cancel, log)?;
        if !prefix_ready(&prefix) {
            bail!("Wine environment setup failed. See runtime diagnostics");
        }
        fs::write(&marker, serde_json::to_vec(runtime)?)?;
        write_stamp(
            &dir.join(WINE_INF_STAMP_FILE),
            wine_inf_stamp(runtime).as_deref(),
        )?;
        Ok(())
    })();
    if let Err(error) = result {
        if prefix.exists() && super::runtime::stop_prefix(runtime, &prefix).is_ok() {
            let _ = fs::remove_dir_all(&prefix);
            let _ = fs::remove_file(&marker);
            let _ = fs::remove_file(dir.join(WINE_INF_STAMP_FILE));
        }
        return Err(error);
    }
    Ok(prefix)
}

pub fn accept_shared(requested: &Path, allowed: &Path) -> Result<PathBuf> {
    let requested = requested
        .canonicalize()
        .context("Steam for Windows is not ready. Sign in from Settings → Steam.")?;
    let allowed = allowed
        .canonicalize()
        .context("Steam for Windows is not ready. Sign in from Settings → Steam.")?;
    if requested != allowed {
        bail!("This game can only launch in Orbit's Steam for Windows environment");
    }
    if !prefix_ready(&requested) {
        bail!("Sign in with Steam before playing so Windows Steam can finish setting up");
    }
    Ok(requested)
}

fn prefix_ready(prefix: &Path) -> bool {
    prefix.is_dir() && prefix.join("system.reg").is_file()
}

fn read_marker(marker: &Path) -> Result<Option<WineInstallation>> {
    if !marker.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&fs::read(marker).context(
        "Prefix setup was interrupted. Remove the incomplete environment before retrying",
    )?)?))
}

fn reset_incomplete(prefix: &Path, marker: &Path) -> Result<()> {
    fs::remove_dir_all(prefix).context("Could not reset the incomplete Windows environment")?;
    let _ = fs::remove_file(marker);
    Ok(())
}

const WINE_INF_STAMP_FILE: &str = ".wine-inf-stamp";
const MAX_REGISTRY_SCAN_BYTES: u64 = 32 * 1024 * 1024;
const REGISTRY_CHUNK_BYTES: usize = 64 * 1024;
const MAX_STAMP_BYTES: u64 = 256;

fn wine_root(executable: &Path) -> Option<&Path> {
    executable.parent().and_then(Path::parent)
}

fn wine_inf_metadata(runtime: &WineInstallation) -> Option<fs::Metadata> {
    let inf = wine_root(Path::new(&runtime.path))?.join("share/wine/wine.inf");
    fs::metadata(inf).ok()
}

pub(crate) fn wine_inf_stamp(runtime: &WineInstallation) -> Option<String> {
    let meta = wine_inf_metadata(runtime)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    Some(format!("{modified}:{}", meta.len()))
}

pub(crate) fn runtime_has_winegstreamer(runtime: &WineInstallation) -> bool {
    wine_root(Path::new(&runtime.path))
        .is_some_and(|root| root.join("lib/wine/x86_64-unix/winegstreamer.so").is_file())
}

// Streaming ASCII case-insensitive search bounded by MAX_REGISTRY_SCAN_BYTES and O(1) memory.
pub(crate) fn prefix_has_winegstreamer_registry(prefix: &Path) -> bool {
    use std::io::Read;

    let needle = b"winegstreamer.dll";
    let overlap = needle.len() - 1;
    let Ok(mut file) = fs::File::open(prefix.join("system.reg")) else {
        return false;
    };
    let mut buf = vec![0u8; overlap + REGISTRY_CHUNK_BYTES];
    let mut carried = 0usize;
    let mut remaining = MAX_REGISTRY_SCAN_BYTES;
    while remaining > 0 {
        let limit = REGISTRY_CHUNK_BYTES.min(remaining as usize);
        let Ok(read) = file.read(&mut buf[carried..carried + limit]) else {
            return false;
        };
        if read == 0 {
            return false;
        }
        remaining -= read as u64;
        let total = carried + read;
        buf[carried..total].make_ascii_lowercase();
        if buf[..total].windows(needle.len()).any(|win| win == needle) {
            return true;
        }
        if total >= overlap {
            buf.copy_within(total - overlap..total, 0);
            carried = overlap;
        } else {
            carried = total;
        }
    }
    false
}

pub(crate) fn needs_wine_inf_refresh(
    runtime: &WineInstallation,
    recorded_stamp: Option<&str>,
    prefix: &Path,
) -> bool {
    let current = wine_inf_stamp(runtime);
    if recorded_stamp != current.as_deref() {
        return true;
    }
    runtime_has_winegstreamer(runtime) && !prefix_has_winegstreamer_registry(prefix)
}

pub(crate) fn cloned_seed_needs_refresh(
    runtime: &WineInstallation,
    seed: &Path,
    cloned_prefix: &Path,
) -> bool {
    if !Path::new(&runtime.path).is_file() {
        return false;
    }
    if runtime_has_winegstreamer(runtime) && !prefix_has_winegstreamer_registry(cloned_prefix) {
        return true;
    }
    let Some(expected) = wine_inf_stamp(runtime) else {
        return false;
    };
    if seed
        .parent()
        .and_then(|dir| read_stamp(&dir.join(WINE_INF_STAMP_FILE)))
        .is_some_and(|recorded| recorded == expected)
    {
        return false;
    }
    let Some(inf_mtime) = wine_inf_metadata(runtime)
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
    else {
        return false;
    };
    read_stamp(&cloned_prefix.join(".update-timestamp")).and_then(|value| value.parse::<u64>().ok())
        != Some(inf_mtime)
}

pub(crate) fn base_needs_refresh(base_dir: &Path, runtime: &WineInstallation) -> bool {
    if !Path::new(&runtime.path).is_file() {
        return false;
    }
    let prefix = base_dir.join("prefix");
    let Ok(previous) = read_marker(&base_dir.join("runtime.json")) else {
        return true;
    };
    let same_runtime = previous.as_ref().is_some_and(|previous| {
        previous.path == runtime.path && previous.version == runtime.version
    });
    if !same_runtime {
        return true;
    }
    let recorded = read_stamp(&base_dir.join(WINE_INF_STAMP_FILE));
    needs_wine_inf_refresh(runtime, recorded.as_deref(), &prefix)
}

pub(crate) fn refresh_wine_inf_prefix(
    runtime: &WineInstallation,
    prefix: &Path,
    cancel: &AtomicBool,
    log: &Arc<Mutex<fs::File>>,
) -> Result<()> {
    let timestamp = prefix.join(".update-timestamp");
    if timestamp.symlink_metadata().is_ok() {
        fs::remove_file(&timestamp)?;
    }
    if Path::new(&runtime.path).is_file() {
        if let Err(err) = super::runtime::stop_prefix(runtime, prefix) {
            if let Ok(mut file) = log.lock() {
                use std::io::Write;
                drop(writeln!(
                    file,
                    "warning: stop_prefix before wineboot -u: {err:#}"
                ));
            }
        }
        wineboot(runtime, prefix, &["wineboot", "-u"], cancel, log)?;
        if !prefix_ready(prefix) {
            bail!("Wine environment setup failed. See runtime diagnostics");
        }
    }
    Ok(())
}

fn read_stamp(path: &Path) -> Option<String> {
    use std::io::Read;

    let file = fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take(MAX_STAMP_BYTES).read_to_string(&mut text).ok()?;
    let trimmed = text.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn write_stamp(path: &Path, stamp: Option<&str>) -> Result<()> {
    match stamp {
        Some(value) => fs::write(path, value)?,
        None if path.symlink_metadata().is_ok() => fs::remove_file(path)?,
        None => {}
    }
    Ok(())
}

pub(crate) fn wineboot(
    runtime: &WineInstallation,
    prefix: &Path,
    args: &[&str],
    cancel: &AtomicBool,
    log: &Arc<Mutex<fs::File>>,
) -> Result<()> {
    let mut boot = process::spawn_logged(
        process::command(Path::new(&runtime.path), prefix).args(args),
        log,
    )?;
    let _ = process::wait_bounded(&mut boot, Duration::from_secs(120), cancel)?;
    let mut wait = process::spawn_logged(
        process::command(Path::new(&runtime.server_path), prefix).arg("-w"),
        log,
    )?;
    let _ = process::wait_bounded(&mut wait, Duration::from_secs(30), cancel)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn test_script(path: &Path, body: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn existing_prefix_updates_when_wine_inf_changes_or_winegstreamer_is_missing() {
        let root = std::env::temp_dir().join(format!("orbit-prefix-{}", uuid::Uuid::new_v4()));
        let wine_dir = root.join("wine");
        let inf = wine_dir.join("share/wine/wine.inf");
        let calls = root.join("calls.log");
        fs::create_dir_all(inf.parent().unwrap()).unwrap();
        fs::write(&inf, b"[Version]\n").unwrap();
        let gst = wine_dir.join("lib/wine/x86_64-unix/winegstreamer.so");
        fs::create_dir_all(gst.parent().unwrap()).unwrap();
        fs::write(&gst, b"so").unwrap();
        test_script(&wine_dir.join("bin/wineserver"), "exit 0");
        test_script(
            &wine_dir.join("bin/wine"),
            &format!(
                "echo \"$1:$2\" >> '{}'; mkdir -p \"$WINEPREFIX/drive_c/windows/system32\"; if [ -f \"$WINEPREFIX/.force-gst\" ]; then echo '\"winegstreamer.dll\"' > \"$WINEPREFIX/system.reg\"; else echo '[reg]' > \"$WINEPREFIX/system.reg\"; fi",
                calls.display()
            ),
        );
        let runtime = WineInstallation {
            version: "26.3.0-3".into(),
            path: wine_dir.join("bin/wine").to_string_lossy().into_owned(),
            server_path: wine_dir
                .join("bin/wineserver")
                .to_string_lossy()
                .into_owned(),
        };
        let dir = root.join("base");
        let cancel = AtomicBool::new(false);
        let log = Arc::new(Mutex::new(fs::File::create(root.join("log")).unwrap()));

        let prepared = prepare(&dir, &runtime, &cancel, &log).unwrap();
        // Mark subsequent runs to write winegstreamer.dll, simulating a repaired build/boot.
        fs::write(prepared.join(".force-gst"), b"1").unwrap();
        // Because system.reg still lacked winegstreamer.dll, preparing again must run wineboot -u.
        prepare(&dir, &runtime, &cancel, &log).unwrap();
        let after_heal = fs::read_to_string(&calls).unwrap();
        assert_eq!(after_heal.lines().count(), 2);

        // Unchanged runtime and healthy system.reg should not run wineboot again.
        prepare(&dir, &runtime, &cancel, &log).unwrap();
        assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 2);

        // Changing wine.inf size/timestamp must trigger wineboot -u even with identical version & path.
        fs::write(&inf, b"[Version]\n[RegisterDlls]\nwinegstreamer.dll\n").unwrap();
        prepare(&dir, &runtime, &cancel, &log).unwrap();
        assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 3);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn registry_scan_finds_winegstreamer_across_chunk_boundary_and_mixed_case() {
        let root = std::env::temp_dir().join(format!("orbit-reg-scan-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let mut bytes = vec![b' '; REGISTRY_CHUNK_BYTES - 7];
        bytes.extend_from_slice(b"\"WINEGSTREAMER.DLL\"");
        bytes.extend_from_slice(&vec![b'\n'; 1024]);
        fs::write(root.join("system.reg"), bytes).unwrap();
        assert!(prefix_has_winegstreamer_registry(&root));

        fs::write(root.join("system.reg"), b"[Software\\Wine]\n").unwrap();
        assert!(!prefix_has_winegstreamer_registry(&root));
        fs::remove_dir_all(root).unwrap();
    }
}
