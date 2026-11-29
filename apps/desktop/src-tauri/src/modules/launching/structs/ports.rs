//! Data the launching ports exchange.
use crate::database::GameRepository;
use crate::models::Game;
use crate::modules::compatibility::adapters::wine::WineProfile;
use crate::modules::compatibility::ports::runtime_process::RuntimeProcess;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use tauri::AppHandle;

/// The client a hosted session runs in (a Wine prefix and the Wine that runs it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionHost {
    pub wine: PathBuf,
    pub prefix: PathBuf,
}

pub struct WineLaunch<'a> {
    pub app: &'a AppHandle,
    pub repo: &'a GameRepository,
    pub game: &'a Game,
    /// Fully resolved (graphics, selections) profile.
    pub profile: WineProfile,
    pub cancel: &'a AtomicBool,
}

pub struct HostedLaunch {
    pub process: Box<dyn RuntimeProcess>,
    pub host: SessionHost,
}
