//! Xbox Cloud Gaming's `StreamProvider` adapter.
use std::path::Path;

use crate::modules::auth::adapters::xbox::account::session_dir;
use crate::modules::streaming::ports::stream_provider::StreamProvider;
use crate::modules::streaming::structs::adapters::Xcloud;
use crate::modules::streaming::structs::ports::{IceCandidate, StreamState};

use super::session;

impl StreamProvider for Xcloud {
    fn id(&self) -> &'static str {
        "xcloud"
    }

    fn start(&self, data_dir: &Path, title_id: &str) -> Result<(), String> {
        session::start(&session_dir(data_dir), title_id)
    }

    fn state(&self, data_dir: &Path) -> Result<StreamState, String> {
        session::state(&session_dir(data_dir))
    }

    fn answer(&self, offer: &str) -> Result<String, String> {
        session::sdp(offer)
    }

    fn exchange_ice(&self, candidates: &[IceCandidate]) -> Result<Vec<IceCandidate>, String> {
        session::ice(candidates)
    }

    fn keepalive(&self) -> Result<bool, String> {
        session::keepalive()
    }

    fn stop(&self) {
        session::stop();
    }
}
