//! Session ports: a provider that hosts the Wine session itself, and hooks a
//! provider runs around every game session.
use crate::modules::launching::structs::ports::{HostedLaunch, SessionHost, WineLaunch};

use anyhow::Result;

/// The launch card for one launch.
pub trait LaunchReporter {
    /// Shows `step` (`id` or `id:detail`) and makes it the step a failure is reported against.
    fn step(&self, step: &str);
    /// Shows the launch as failed at the current step.
    fn failed(&self, message: &str);
}

pub trait WineHost: Send + Sync {
    fn launch(&self, launch: WineLaunch<'_>, reporter: &dyn LaunchReporter)
        -> Result<HostedLaunch>;
}

/// Work a provider does around every session, whatever provider the game is from.
pub trait SessionHooks: Send + Sync {
    /// Before a Wine game starts.
    fn before_wine_launch(&self) {}
    /// Every monitor tick (2 s) of a running session.
    fn on_tick(&self, _tick: u64, _host: Option<&SessionHost>) {}
    /// After any session ends.
    fn after_session(&self, _host: Option<&SessionHost>) {}
    /// A clearer message for a Wine game's non-zero exit code.
    fn exit_message(&self, _code: i32) -> Option<String> {
        None
    }
}
