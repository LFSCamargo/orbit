//! Copy graphics PE files into the container system32. Unix bridges stay on
//! WINEDLLPATH so Apple's GPTK layout is not flattened.
use crate::modules::compatibility::adapters::layers;
use crate::modules::compatibility::structs::ports::GraphicsLinks;
use anyhow::{Context, Result};
use std::{collections::BTreeMap, path::Path};

use crate::modules::compatibility::adapters::wine::settings::GraphicsBackend;

pub fn apply(
    prefix: &Path,
    backend: GraphicsBackend,
    selections: &BTreeMap<String, String>,
) -> Result<GraphicsLinks> {
    layers()
        .into_iter()
        .find(|layer| layer.serves(backend))
        .with_context(|| format!("No graphics layer serves {backend:?}"))?
        .apply(prefix, selections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn dxvk_container_installs_selected_d3d12_runtime() {
        let root = std::env::temp_dir().join(format!("orbit-dx12-{}", uuid::Uuid::new_v4()));
        let prefix = root.join("prefix");
        let dxvk = root.join("dxvk");
        let vkd3d = root.join("vkd3d");
        fs::create_dir_all(dxvk.join("x64")).unwrap();
        fs::write(dxvk.join("x64/dxgi.dll"), b"dxgi").unwrap();
        for arch in ["x64", "x86"] {
            fs::create_dir_all(vkd3d.join(arch)).unwrap();
            for dll in ["d3d12.dll", "d3d12core.dll"] {
                fs::write(vkd3d.join(arch).join(dll), arch).unwrap();
            }
        }
        let selections = BTreeMap::from([
            ("dxvk".into(), dxvk.to_string_lossy().into_owned()),
            ("vkd3d-proton".into(), vkd3d.to_string_lossy().into_owned()),
        ]);
        let layer = apply(&prefix, GraphicsBackend::Dxvk, &selections).unwrap();
        assert!(layer.overrides.contains("d3d12=n;d3d12core=n"));
        for (dir, arch) in [("system32", "x64"), ("syswow64", "x86")] {
            for dll in ["d3d12.dll", "d3d12core.dll"] {
                assert_eq!(
                    fs::read_to_string(prefix.join("drive_c/windows").join(dir).join(dll)).unwrap(),
                    arch
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn links_d3dmetal_pe_files_and_keeps_the_unix_bridge_path() {
        let root = std::env::temp_dir().join(format!("orbit-gfx-{}", uuid::Uuid::new_v4()));
        let payload = root.join("gptk");
        let libraries = payload.join("redist/lib/wine");
        fs::create_dir_all(libraries.join("x86_64-windows")).unwrap();
        fs::create_dir_all(libraries.join("x86_64-unix")).unwrap();
        for name in ["d3d11", "dxgi", "d3d12"] {
            fs::write(libraries.join(format!("x86_64-windows/{name}.dll")), b"PE").unwrap();
            fs::write(libraries.join(format!("x86_64-unix/{name}.so")), b"so").unwrap();
        }
        fs::write(
            libraries.join("x86_64-windows/nvngx-on-metalfx.dll"),
            b"nvngx",
        )
        .unwrap();
        fs::write(libraries.join("x86_64-windows/nvapi64.dll"), b"nvapi").unwrap();
        fs::write(
            libraries.join("x86_64-unix/nvngx-on-metalfx.so"),
            b"metalfx bridge",
        )
        .unwrap();
        // Regression: containers never exported Apple's redist/lib/external
        // bridge, so CrossOver-class Wine ran D3DMetal without it.
        let shared = payload.join("redist/lib/external/libd3dshared.dylib");
        fs::create_dir_all(shared.parent().unwrap()).unwrap();
        fs::write(&shared, b"dylib").unwrap();
        let framework = payload.join("redist/lib/external/D3DMetal.framework/D3DMetal");
        fs::create_dir_all(framework.parent().unwrap()).unwrap();
        fs::write(&framework, b"metal").unwrap();
        let prefix = root.join("prefix");
        let links = apply(
            &prefix,
            GraphicsBackend::D3dmetal,
            &BTreeMap::from([("gptk".into(), payload.to_string_lossy().into_owned())]),
        )
        .unwrap();
        let installed = prefix.join("drive_c/windows/system32/d3d11.dll");
        assert!(installed.is_file());
        assert!(!installed
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        // Regression: Wine's prefix update wrote its stubs through a symlink
        // into the GPTK component.
        fs::write(&installed, b"wine stub").unwrap();
        assert_eq!(
            fs::read(libraries.join("x86_64-windows/d3d11.dll")).unwrap(),
            b"PE"
        );
        assert_eq!(
            links.dll_path.as_deref(),
            Some(libraries.to_string_lossy().as_ref())
        );
        assert_eq!(
            links
                .env
                .get("CX_APPLEGPTK_LIBD3DSHARED_PATH")
                .map(String::as_str),
            shared.to_str()
        );
        assert_eq!(
            links.env.get("D3DMETAL_FRAMEWORK_PATH").map(String::as_str),
            framework.to_str()
        );
        // Regression: Wine's own builtins won, so RE2 ran on wined3d.
        let prepend = links.env["WINEDLLPATH_PREPEND"].clone();
        assert!(prepend.contains(libraries.to_str().unwrap()));
        assert!(prepend.contains(".orbit/d3dmetal-dlss"));
        assert!(!links.env.contains_key("D3DM_VENDOR_ID"));
        assert!(!links.env.contains_key("D3DM_DEVICE_ID"));
        assert!(!links.env.contains_key("D3DM_DEVICE_DESCRIPTION"));
        assert!(links.overrides.contains("nvngx=b"));
        assert!(links.overrides.contains("nvapi64=b"));
        assert_eq!(
            fs::read(prefix.join("drive_c/windows/system32/nvngx.dll")).unwrap(),
            b"nvngx"
        );
        assert_eq!(
            fs::read(prefix.join("drive_c/windows/system32/nvapi64.dll")).unwrap(),
            b"nvapi"
        );
        assert_eq!(
            fs::read(prefix.join(".orbit/d3dmetal-dlss/x86_64-windows/nvngx.dll")).unwrap(),
            b"nvngx"
        );
        let staged_unix = prefix.join(".orbit/d3dmetal-dlss/x86_64-unix/nvngx.so");
        assert_eq!(fs::read(&staged_unix).unwrap(), b"metalfx bridge");
        #[cfg(unix)]
        assert!(staged_unix
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn d3dmetal_removes_stray_native_dxvk_dlls_and_keeps_wine_builtins() {
        let root = std::env::temp_dir().join(format!("orbit-gfx-clean-{}", uuid::Uuid::new_v4()));
        let payload = root.join("gptk");
        let libraries = payload.join("redist/lib/wine");
        fs::create_dir_all(libraries.join("x86_64-windows")).unwrap();
        let builtin = b"MZ\x90\x00Wine builtin DLL\x00";
        for name in ["d3d11", "dxgi", "d3d12", "d3d12core", "d3d10"] {
            fs::write(
                libraries.join(format!("x86_64-windows/{name}.dll")),
                builtin,
            )
            .unwrap();
        }
        let prefix = root.join("prefix");
        let system32 = prefix.join("drive_c/windows/system32");
        let syswow64 = prefix.join("drive_c/windows/syswow64");
        fs::create_dir_all(&system32).unwrap();
        fs::create_dir_all(&syswow64).unwrap();
        // Stray native DXVK DLLs from an earlier run.
        fs::write(system32.join("d3d10core.dll"), b"MZ native dxvk").unwrap();
        fs::write(syswow64.join("d3d11.dll"), b"MZ native dxvk 32").unwrap();
        fs::write(syswow64.join("d3d10core.dll"), b"MZ native dxvk 32").unwrap();
        // Wine's own 32-bit builtin dxgi.dll must stay.
        fs::write(syswow64.join("dxgi.dll"), builtin).unwrap();

        apply(
            &prefix,
            GraphicsBackend::D3dmetal,
            &BTreeMap::from([("gptk".into(), payload.to_string_lossy().into_owned())]),
        )
        .unwrap();

        assert!(!system32.join("d3d10core.dll").exists());
        assert!(!syswow64.join("d3d11.dll").exists());
        assert!(!syswow64.join("d3d10core.dll").exists());
        assert!(syswow64.join("dxgi.dll").is_file());
        assert_eq!(fs::read(system32.join("d3d11.dll")).unwrap(), builtin);
        let _ = fs::remove_dir_all(root);
    }
}
