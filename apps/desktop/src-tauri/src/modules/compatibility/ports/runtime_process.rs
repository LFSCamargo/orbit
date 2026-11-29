//! The process port: a running game Orbit owns and can poll or stop.
use anyhow::Result;

/// New engines return an owned handle; externally managed native/emulator launches
/// retain their existing session policy until their adapters can own a process.
pub trait RuntimeProcess: Send {
    fn pid(&self) -> u32;
    fn poll(&mut self) -> Result<Option<i32>>;
    fn stop(&mut self) -> Result<()>;
}
