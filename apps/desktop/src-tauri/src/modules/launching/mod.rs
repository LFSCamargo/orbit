//! Launching games and tracking their sessions.
//!
//! - `ports/session.rs`: `WineHost`, `SessionHooks`, `LaunchReporter`.
//! - `structs/ports.rs`: hosts and launches; `structs/adapters.rs`: the adapters.
//! - `adapters/`: Steam and Xbox launch adapters and the hooks registry.
//! - `use_cases/`: the launcher, sessions, hooks, process monitoring, fixes and progress.
pub mod adapters;
pub mod ports;
pub mod structs;
pub mod use_cases;

pub use use_cases::context::LaunchContext;
pub use use_cases::launcher::launch_game;
pub use use_cases::process_monitor::{
    is_process_running, list_process_pids_by_name, terminate_pid,
};
pub use use_cases::session::SessionManager;
