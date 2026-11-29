//! Compatibility adapters and the registries: graphics layers in [`layers`],
//! emulators in [`all`]. A new one adds a folder here, its declaration in
//! `structs/adapters.rs`, and an entry in its registry.
pub mod astris;
pub mod dxmt;
pub mod dxvk;
pub mod gptk;
pub mod wine;
pub mod wine_builtin;
use crate::modules::compatibility::ports::emulator::Emulator;
use crate::modules::compatibility::ports::graphics_layer::GraphicsLayer;

pub fn layers() -> [&'static dyn GraphicsLayer; 4] {
    [
        &crate::modules::compatibility::structs::adapters::Dxvk,
        &crate::modules::compatibility::structs::adapters::Dxmt,
        &crate::modules::compatibility::structs::adapters::D3dMetal,
        &crate::modules::compatibility::structs::adapters::WineBuiltin,
    ]
}

pub fn all() -> [&'static dyn Emulator; 1] {
    [&crate::modules::compatibility::structs::adapters::Astris]
}
