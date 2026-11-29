//! While a cloud stream plays, Orbit asks macOS for an activity (Settings →
//! Xbox → Cloud settings):
//! - Prioritize the stream: user-initiated and latency-critical, so macOS
//!   does not coalesce Orbit's timers (the 16 ms input loop) or nap the
//!   WebView that decodes the video.
//! - Keep the display awake: controller input read by the WebView is not user
//!   activity to macOS, so the display could sleep mid-game.
//!
//! Pausing behind Orbit's menu, stopping or closing the stream releases it.
use std::sync::Mutex;

use objc2_foundation::NSActivityOptions;

use super::app_nap::{self, Awake};

/// The activity options for these settings; `None` holds nothing.
fn activity_options(prioritize: bool, keep_display_awake: bool) -> Option<NSActivityOptions> {
    let mut options = NSActivityOptions::empty();
    if prioritize {
        options |= NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
            | NSActivityOptions::LatencyCritical;
    }
    if keep_display_awake {
        options |= NSActivityOptions::IdleDisplaySleepDisabled
            | NSActivityOptions::IdleSystemSleepDisabled;
    }
    (!options.is_empty()).then_some(options)
}

struct Held(#[allow(dead_code)] Awake);
// SAFETY: the activity token is an opaque NSObject that is only ended (in
// `Awake`'s Drop); NSProcessInfo's begin/endActivity are thread-safe.
unsafe impl Send for Held {}

static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// Holds the stream's activity while `playing`, or releases it. Replaces any
/// earlier one, so changed settings apply on the next play or resume.
pub fn set_stream_activity(playing: bool, prioritize: bool, keep_display_awake: bool) {
    let next = playing
        .then(|| activity_options(prioritize, keep_display_awake))
        .flatten()
        .map(|options| Held(app_nap::hold_with(options, "A cloud game is streaming")));
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = next;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizing_asks_for_latency_critical_work_without_blocking_sleep() {
        let options = activity_options(true, false).unwrap();
        assert!(options.contains(NSActivityOptions::LatencyCritical));
        assert!(options.contains(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep));
        assert!(!options.contains(NSActivityOptions::IdleDisplaySleepDisabled));
    }

    #[test]
    fn keeping_the_display_awake_blocks_display_and_idle_sleep_only() {
        let options = activity_options(false, true).unwrap();
        assert!(options.contains(NSActivityOptions::IdleDisplaySleepDisabled));
        assert!(options.contains(NSActivityOptions::IdleSystemSleepDisabled));
        assert!(!options.contains(NSActivityOptions::LatencyCritical));
    }

    #[test]
    fn both_off_holds_nothing() {
        assert_eq!(activity_options(false, false), None);
        assert!(activity_options(true, true).is_some());
    }

    #[test]
    fn the_activity_is_held_and_released() {
        set_stream_activity(true, true, false);
        assert!(HELD.lock().unwrap().is_some());
        set_stream_activity(false, true, false);
        assert!(HELD.lock().unwrap().is_none());
        set_stream_activity(true, false, false);
        assert!(HELD.lock().unwrap().is_none());
    }
}
