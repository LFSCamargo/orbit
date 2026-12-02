//! Transparent compression on APFS.
pub mod afsc;
pub mod common;

use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::modules::compression::structs::adapters::Afsc;
use crate::modules::compression::use_cases::tree::{self, Direction, Totals};

pub fn apply_root(
    root: &Path,
    direction: Direction,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<(Totals, Option<String>), String> {
    if !afsc::volume_supported(root) {
        return Err("Game compression requires an APFS drive.".into());
    }
    tree::apply_with_report(root, direction, &Afsc, cancel, progress)
}

#[cfg(test)]
pub fn codec() -> &'static dyn crate::modules::compression::ports::codec::Codec {
    &Afsc
}
