//! The streaming port: one cloud stream, signalled over WebRTC by Orbit's player.
use std::path::Path;

use crate::modules::streaming::structs::ports::{IceCandidate, StreamState};

pub trait StreamProvider: Send + Sync {
    /// Stable id: `xcloud`.
    fn id(&self) -> &'static str;
    /// Requests a stream of `title_id` with the account saved under `data_dir`.
    fn start(&self, data_dir: &Path, title_id: &str) -> Result<(), String>;
    fn state(&self, data_dir: &Path) -> Result<StreamState, String>;
    /// The service's answer to the player's SDP offer.
    fn answer(&self, offer: &str) -> Result<String, String>;
    /// Sends the player's ICE candidates and returns the service's.
    fn exchange_ice(&self, candidates: &[IceCandidate]) -> Result<Vec<IceCandidate>, String>;
    /// Keeps the stream alive; false once it has ended.
    fn keepalive(&self) -> Result<bool, String>;
    fn stop(&self);
}
