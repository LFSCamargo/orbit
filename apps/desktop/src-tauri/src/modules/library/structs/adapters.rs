//! The library adapters. Each one's port implementation lives in `adapters/`.
use std::path::PathBuf;

pub struct AstrisProvider;

pub struct SteamProvider;

pub struct NativeProvider;

pub struct ManualProvider;

pub struct XboxProvider;

pub struct SteamImporter {
    pub(crate) steam_root: Option<PathBuf>,
}

pub struct SteamWindowsImporter {
    pub(crate) runtime_path: PathBuf,
    pub(crate) library_paths: Vec<String>,
    /// Owned (app id, title) pairs and the Steam folder whose appinfo cache
    /// names their install folders, for installs that lost their manifest.
    pub(crate) owned: Vec<(String, String)>,
    pub(crate) steam_root: Option<PathBuf>,
}

pub struct AstrisImporter {
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) include_updates_and_dlc: bool,
}

pub struct NativeAppImporter {
    pub(crate) extra_paths: Vec<PathBuf>,
    pub(crate) include_all: bool,
}
