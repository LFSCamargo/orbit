//! Wine's own Direct3D (wined3d), also what Auto falls back to.
use crate::modules::compatibility::structs::adapters::WineBuiltin;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::modules::compatibility::adapters::wine::settings::GraphicsBackend;
use crate::modules::compatibility::helpers::dll_links::remove_native_graphics_dlls;
use crate::modules::compatibility::ports::graphics_layer::GraphicsLayer;
use crate::modules::compatibility::structs::ports::GraphicsLinks;

impl GraphicsLayer for WineBuiltin {
    fn serves(&self, backend: GraphicsBackend) -> bool {
        matches!(backend, GraphicsBackend::Auto | GraphicsBackend::Wine)
    }

    fn apply(
        &self,
        prefix: &Path,
        _selections: &BTreeMap<String, String>,
    ) -> Result<GraphicsLinks> {
        remove_native_graphics_dlls(prefix);
        Ok(GraphicsLinks::default())
    }
}
