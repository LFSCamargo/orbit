//! GPTK's D3DMetal: Direct3D 11/12 on Metal from Apple's Game Porting Toolkit.
use crate::modules::compatibility::structs::adapters::D3dMetal;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};

use crate::modules::compatibility::adapters::wine::settings::GraphicsBackend;
use crate::modules::compatibility::helpers::dll_links::ahead_of_wine_builtins;
use crate::modules::compatibility::helpers::dll_links::link_named;
use crate::modules::compatibility::helpers::dll_links::remove_native_graphics_dlls;
use crate::modules::compatibility::helpers::dll_links::selected;
use crate::modules::compatibility::ports::graphics_layer::GraphicsLayer;
use crate::modules::compatibility::structs::ports::GraphicsLinks;

impl GraphicsLayer for D3dMetal {
    fn serves(&self, backend: GraphicsBackend) -> bool {
        backend == GraphicsBackend::D3dmetal
    }

    fn apply(&self, prefix: &Path, selections: &BTreeMap<String, String>) -> Result<GraphicsLinks> {
        let payload = selected(selections, "gptk")?;
        let libraries = [
            payload.join("redist/lib/wine"),
            payload.join("lib/wine"),
            payload.join("wine"),
        ]
        .into_iter()
        .find(|path| path.join("x86_64-windows/d3d11.dll").is_file())
        .context("The Game Porting Toolkit has no D3DMetal libraries. Reimport the evaluation environment")?;
        remove_native_graphics_dlls(prefix);
        for name in ["d3d11", "dxgi", "d3d12", "d3d12core", "d3d10"] {
            let source = libraries.join(format!("x86_64-windows/{name}.dll"));
            if source.is_file() {
                link_named(prefix, &source, &format!("{name}.dll"))?;
            }
        }
        let mut env = crate::modules::compatibility::adapters::wine::runtime::gptk_bridge_env(
            &payload, &libraries,
        );
        env.extend(ahead_of_wine_builtins(&libraries));
        let mut overrides = "d3d11=b;d3d10=b;d3d10core=b;d3d12=b;d3d12core=b;dxgi=b".to_string();
        if let Some(dlss) =
            crate::modules::compatibility::adapters::wine::runtime::install_d3dmetal_dlss(
                prefix, &libraries, &mut env,
            )?
        {
            overrides.push_str(dlss);
        }
        Ok(GraphicsLinks {
            overrides,
            dll_path: Some(libraries.to_string_lossy().into_owned()),
            env,
        })
    }
}
