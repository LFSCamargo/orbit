//! The Direct3D port: one way to provide Direct3D in a Wine prefix.
use crate::modules::compatibility::adapters::wine::settings::GraphicsBackend;
use crate::modules::compatibility::structs::ports::GraphicsLinks;
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

/// One way to provide Direct3D in a Wine prefix (DXVK, DXMT, GPTK's
/// D3DMetal, or Wine's own builtin). Adapters live in their component folders.
pub trait GraphicsLayer: Send + Sync {
    fn serves(&self, backend: GraphicsBackend) -> bool;
    /// Links the layer's DLLs into `prefix` and returns the overrides and
    /// environment the launch needs. `selections` maps component ids to payloads.
    fn apply(&self, prefix: &Path, selections: &BTreeMap<String, String>) -> Result<GraphicsLinks>;
}
