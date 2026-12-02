//! DXVK: Direct3D 9–11 on Vulkan (MoltenVK), as native DLLs in the prefix.
use crate::modules::compatibility::structs::adapters::Dxvk;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::modules::compatibility::adapters::wine::settings::GraphicsBackend;
use crate::modules::compatibility::helpers::dll_links::link_dlls;
use crate::modules::compatibility::helpers::dll_links::selected;
use crate::modules::compatibility::ports::graphics_layer::GraphicsLayer;
use crate::modules::compatibility::structs::ports::GraphicsLinks;

impl GraphicsLayer for Dxvk {
    fn serves(&self, backend: GraphicsBackend) -> bool {
        backend == GraphicsBackend::Dxvk
    }

    fn apply(&self, prefix: &Path, selections: &BTreeMap<String, String>) -> Result<GraphicsLinks> {
        link_dlls(
            prefix,
            &selected(selections, "dxvk")?,
            &["d3d11.dll", "d3d10core.dll", "dxgi.dll"],
            &[("x64", "x32"), ("x86_64-windows", "i386-windows")],
        )?;
        let mut overrides = String::from("d3d11=n;dxgi=n;d3d10core=n");
        if let Some(source) = selections.get("vkd3d-proton") {
            // Fixed-size DLL and architecture lists keep setup independent of library size.
            link_dlls(
                prefix,
                Path::new(source),
                &["d3d12.dll", "d3d12core.dll"],
                &[("x64", "x86"), ("x86_64-windows", "i386-windows")],
            )?;
            overrides.push_str(";d3d12=n;d3d12core=n");
        }
        Ok(GraphicsLinks {
            overrides,
            ..Default::default()
        })
    }
}
