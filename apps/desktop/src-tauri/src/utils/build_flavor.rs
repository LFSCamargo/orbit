//! Which kind of Orbit build this is.

/// A dev build: `tauri dev` (debug) or `bun run install:macos:dev` (a release
/// build made with `ORBIT_DEV_MODE=1`, see build.rs). Dev builds wear the
/// "DEV MODE" app icons and never update themselves from the release feed.
pub const DEV_MODE: bool = cfg!(orbit_dev_mode);
