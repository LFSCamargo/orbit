//! Temporary macOS display mode for an opt-in game session.
use std::sync::mpsc;
use std::time::Duration;

use core_foundation::{array::CFArray, base::TCFType};
use core_graphics::display::{
    kDisplayModeSafeFlag, CGConfigureOption, CGDirectDisplayID, CGDisplay,
    CGDisplayCopyAllDisplayModes, CGDisplayMode, CGDisplayModeRetain,
};
use foreign_types::ForeignType;
use objc2_app_kit::NSWindow;
use objc2_foundation::{ns_string, MainThreadMarker, NSNumber};
use tauri::{AppHandle, Manager};

/// Use the display containing Orbit's native window. NSScreen numbers map
/// directly to Quartz IDs, including on mixed-DPI multi-monitor setups.
pub(crate) fn orbit_display(app: &AppHandle) -> Option<CGDirectDisplayID> {
    let window = app.get_webview_window("main")?;
    let (send, receive) = mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let id = (|| {
            let _main_thread = MainThreadMarker::new()?;
            // SAFETY: Tauri owns this live NSWindow and we are on the main thread.
            let window = unsafe { window.ns_window().ok()?.cast::<NSWindow>().as_ref()? };
            let screen = window.screen()?;
            let number = screen
                .deviceDescription()
                .objectForKey(ns_string!("NSScreenNumber"))?
                .downcast::<NSNumber>()
                .ok()?;
            Some(number.unsignedIntValue())
        })();
        let _ = send.send(id);
    })
    .ok()?;
    receive.recv_timeout(Duration::from_secs(1)).ok().flatten()
}

pub(crate) struct DisplayFit {
    display: CGDirectDisplayID,
    original: i32,
    selected: i32,
    active: bool,
}

impl DisplayFit {
    pub(crate) fn select(
        id: CGDirectDisplayID,
        requested: (u32, u32),
    ) -> Option<(Self, (u32, u32))> {
        let display = CGDisplay::new(id);
        if display.is_in_mirror_set() {
            return None;
        }
        let original = display.display_mode()?;
        let monitor = (
            original.pixel_width() as u32,
            original.pixel_height() as u32,
        );
        let selected = modes(id)?
            .into_iter()
            .filter(|mode| mode.io_flags() & kDisplayModeSafeFlag != 0)
            .filter_map(|mode| {
                let dimensions = (mode.width() as u32, mode.height() as u32);
                let score = size_score(requested, monitor, dimensions)?;
                Some((mode, dimensions, score))
            })
            .min_by(|(a, _, a_score), (b, _, b_score)| {
                a_score.cmp(b_score).then_with(|| {
                    // Prefer the existing refresh rate when there is a choice.
                    let distance = |mode: &CGDisplayMode| {
                        (mode.refresh_rate() - original.refresh_rate()).abs()
                    };
                    distance(a).total_cmp(&distance(b))
                })
            })?;
        let mode = selected.0.mode_id();
        Some((
            Self {
                display: id,
                original: original.mode_id(),
                selected: mode,
                active: false,
            },
            selected.1,
        ))
    }

    pub(crate) fn set_active(&mut self, active: bool) -> bool {
        if self.active == active || self.original == self.selected {
            return true;
        }
        let display = CGDisplay::new(self.display);
        let (from, to) = if active {
            (self.original, self.selected)
        } else {
            (self.selected, self.original)
        };
        // Respect changes made in System Settings or after unplugging a display.
        if display
            .display_mode()
            .is_none_or(|mode| mode.mode_id() != from)
        {
            self.active = false;
            return false;
        }
        match configure(&display, to) {
            Ok(()) => {
                self.active = active;
                true
            }
            Err(error) => {
                eprintln!("[orbit] Could not switch the game display mode: {error}");
                false
            }
        }
    }
}

impl Drop for DisplayFit {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

/// One pass over the display's safe modes. Permit a nearby height (for example
/// 1280×800 on a 16:10 panel) and keep the monitor's proportions.
fn size_score(
    (width, height): (u32, u32),
    (screen_width, screen_height): (u32, u32),
    (mode_width, mode_height): (u32, u32),
) -> Option<u64> {
    if mode_width == 0
        || mode_height == 0
        || mode_width > screen_width
        || mode_height > screen_height
        || mode_height.abs_diff(height) > height / 8
    {
        return None;
    }
    let cross_mode = u64::from(mode_width) * u64::from(height);
    let cross_target = u64::from(width) * u64::from(mode_height);
    (cross_mode.abs_diff(cross_target) <= cross_target / 16).then_some(
        u64::from(mode_height.abs_diff(height)) * 8 + u64::from(mode_width.abs_diff(width)),
    )
}

fn modes(display: CGDirectDisplayID) -> Option<Vec<CGDisplayMode>> {
    // SAFETY: the Copy API returns an owned array of CGDisplayMode references.
    let array = unsafe { CGDisplayCopyAllDisplayModes(display, std::ptr::null()) };
    if array.is_null() {
        return None;
    }
    let array = unsafe { CFArray::<*const std::ffi::c_void>::wrap_under_create_rule(array) };
    Some(
        array
            .iter()
            .map(|ptr| {
                let mode = (*ptr).cast_mut().cast();
                // SAFETY: retain each element before releasing the array.
                unsafe {
                    CGDisplayModeRetain(mode);
                    CGDisplayMode::from_ptr(mode)
                }
            })
            .collect(),
    )
}

fn configure(display: &CGDisplay, id: i32) -> Result<(), i32> {
    let mode = modes(display.id)
        .and_then(|modes| modes.into_iter().find(|mode| mode.mode_id() == id))
        .ok_or(-1)?;
    let transaction = display.begin_configuration()?;
    if let Err(error) = display.configure_display_with_display_mode(&transaction, &mode) {
        if let Err(cancel_error) = display.cancel_configuration(&transaction) {
            eprintln!("[orbit] Could not cancel the game display transaction: {cancel_error}");
        }
        return Err(error);
    }
    display.complete_configuration(&transaction, CGConfigureOption::ConfigureForAppOnly)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_prefers_exact_modes_and_accepts_nearby_same_aspect_modes() {
        assert_eq!(size_score((1600, 900), (1920, 1080), (1600, 900)), Some(0));
        assert!(size_score((1152, 720), (3024, 1964), (1280, 800)).is_some());
        assert!(size_score((1716, 720), (3440, 1440), (1280, 720)).is_none());
        assert!(size_score((1280, 720), (1920, 1080), (1920, 1080)).is_none());
    }
}
