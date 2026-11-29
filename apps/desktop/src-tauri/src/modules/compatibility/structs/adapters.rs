//! The compatibility adapters. Each one's port implementation lives in `adapters/`.
use std::path::PathBuf;
use std::process::Child;

use crate::modules::compatibility::adapters::wine::detection::WineInstallation;

/// DXVK: Direct3D 9–11 over Vulkan (MoltenVK).
pub struct Dxvk;

/// DXMT: Direct3D 10–11 over Metal.
pub struct Dxmt;

/// Apple's D3DMetal from the Game Porting Toolkit.
pub struct D3dMetal;

/// Wine's own builtin Direct3D (wined3d).
pub struct WineBuiltin;

/// The Astris Nintendo Switch emulator.
pub struct Astris;

/// Wine, the runtime that plays Windows games.
pub struct WineAdapter;

/// A game Wine is running.
pub struct WineProcess {
    pub(crate) child: Child,
    pub(crate) waiter: Option<Child>,
    pub(crate) runtime: WineInstallation,
    pub(crate) prefix: PathBuf,
    /// The launch's session (see `session_reaper`); `None` when the process
    /// was not started through `process::detached`.
    pub(crate) session: Option<i32>,
    pub(crate) shared: bool,
    pub(crate) code: Option<i32>,
    pub(crate) finished: bool,
}
