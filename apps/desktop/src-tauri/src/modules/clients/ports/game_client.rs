//! The client port: a game launcher's own client that Orbit starts in the
//! background (Steam for Mac, Steam for Windows; later Epic or the MS Store).
use std::path::Path;

pub trait GameClient: Send + Sync {
    /// Stable id: `steam-mac`, `steam-windows`.
    fn id(&self) -> &'static str;
    /// Quits the copies of this client Orbit started and nothing uses. A
    /// client the person opened, and the one hosting `keep`, keep running.
    fn release_idle(&self, keep: Option<&Path>);
}
