//! Placing graphics DLLs in a Wine prefix: copies (never links), builtin detection, overrides.
use anyhow::{Context, Result};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub(crate) const GRAPHICS_DLLS: [&str; 6] = [
    "d3d10.dll",
    "d3d10core.dll",
    "d3d11.dll",
    "d3d12.dll",
    "d3d12core.dll",
    "dxgi.dll",
];

/// Remove native (non-builtin) graphics DLLs left in `system32` or `syswow64`
/// by an earlier DXVK run so Wine and builtin backends (D3DMetal, DXMT) do not
/// find stray native PE files in the prefix.
pub(crate) fn remove_native_graphics_dlls(prefix: &Path) {
    for dir in ["drive_c/windows/system32", "drive_c/windows/syswow64"] {
        let folder = prefix.join(dir);
        for name in GRAPHICS_DLLS {
            let path = folder.join(name);
            if path.is_file() && !is_wine_builtin(&path) {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

pub(crate) fn is_wine_builtin(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 256];
    let Ok(read) = file.read(&mut header) else {
        return false;
    };
    header[..read]
        .windows(b"Wine builtin DLL".len())
        .any(|window| window == b"Wine builtin DLL")
        || header[..read]
            .windows(b"Wine placeholder DLL".len())
            .any(|window| window == b"Wine placeholder DLL")
}

/// Builtin translation DLLs must be found before Wine's own `dxgi`/`d3d1x`, or
/// the game silently runs on wined3d. WINEDLLPATH is searched after Wine's
/// builtins; Orbit Wine searches this variable first (scripts/runtimes/wine/patches).
pub(crate) fn ahead_of_wine_builtins(libraries: &Path) -> BTreeMap<String, String> {
    BTreeMap::from([(
        "WINEDLLPATH_PREPEND".into(),
        libraries.to_string_lossy().into_owned(),
    )])
}

pub(crate) fn selected(selections: &BTreeMap<String, String>, id: &str) -> Result<PathBuf> {
    selections.get(id).map(PathBuf::from).with_context(|| {
        format!(
            "The {id} component is not installed. Install it from Compatibility components first"
        )
    })
}

pub(crate) fn link_dlls(
    prefix: &Path,
    source_dir: &Path,
    dlls: &[&str],
    layouts: &[(&str, &str)],
) -> Result<()> {
    let system32 = prefix.join("drive_c/windows/system32");
    let syswow64 = prefix.join("drive_c/windows/syswow64");
    let mut linked = 0usize;
    for dll in dlls {
        for (wide, narrow) in layouts {
            for (architecture, destination) in [(wide, &system32), (narrow, &syswow64)] {
                let source = source_dir.join(format!("{architecture}/{dll}"));
                if source.is_file() {
                    place(destination, &source, dll)?;
                    linked += 1;
                }
            }
        }
    }
    if linked == 0 {
        anyhow::bail!(
            "The component at {} has no DLLs to install. Reinstall it or choose another version",
            source_dir.display()
        );
    }
    Ok(())
}

pub(crate) fn link_named(prefix: &Path, source: &Path, name: &str) -> Result<()> {
    if !source.is_file() {
        return Ok(());
    }
    place(&prefix.join("drive_c/windows/system32"), source, name)
}

/// A copy, never a symlink: Wine rewrites system32 when it updates a prefix,
/// and a link would let it overwrite the shared component (it replaced GPTK's
/// DLLs with Wine stubs). APFS clones the copy, so it costs no space.
pub(crate) fn place(destination: &Path, source: &Path, name: &str) -> Result<()> {
    fs::create_dir_all(destination)?;
    let target = destination.join(name);
    if target.symlink_metadata().is_ok() {
        fs::remove_file(&target)?;
    }
    fs::copy(source, &target)?;
    Ok(())
}
