//! DXMT: Direct3D 10/11 on Metal, as Wine builtins or native DLLs.
use crate::modules::compatibility::structs::adapters::Dxmt;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::modules::compatibility::adapters::wine::settings::GraphicsBackend;
use crate::modules::compatibility::helpers::dll_links::ahead_of_wine_builtins;
use crate::modules::compatibility::helpers::dll_links::link_dlls;
use crate::modules::compatibility::helpers::dll_links::link_named;
use crate::modules::compatibility::helpers::dll_links::remove_native_graphics_dlls;
use crate::modules::compatibility::helpers::dll_links::selected;
use crate::modules::compatibility::ports::graphics_layer::GraphicsLayer;
use crate::modules::compatibility::structs::ports::GraphicsLinks;

impl GraphicsLayer for Dxmt {
    fn serves(&self, backend: GraphicsBackend) -> bool {
        backend == GraphicsBackend::Dxmt
    }

    fn apply(&self, prefix: &Path, selections: &BTreeMap<String, String>) -> Result<GraphicsLinks> {
        let source = selected(selections, "dxmt")?;
        if source.join("x86_64-windows/d3d11.dll").is_file() {
            remove_native_graphics_dlls(prefix);
            link_named(
                prefix,
                &source.join("x86_64-windows/winemetal.dll"),
                "winemetal.dll",
            )?;
            return Ok(GraphicsLinks {
                overrides: "d3d11=b;dxgi=b;d3d10core=b;winemetal=b".into(),
                dll_path: Some(source.to_string_lossy().into_owned()),
                env: ahead_of_wine_builtins(&source),
            });
        }
        link_dlls(
            prefix,
            &source,
            &["d3d11.dll", "dxgi.dll"],
            &[("x64", "x32")],
        )?;
        Ok(GraphicsLinks {
            overrides: "d3d11=n;dxgi=n".into(),
            ..Default::default()
        })
    }
}
