//! Shows the chosen app icon: in the Dock while Orbit runs (NSApplication),
//! and on the .app bundle itself (a Finder custom icon) so the Dock and Finder
//! keep it after Orbit quits. `tauri dev` runs a bare binary with no bundle,
//! so only the Dock changes there. A read-only install keeps its own icon.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use objc2::rc::Retained;
use objc2::AllocAnyThread;
use objc2_app_kit::{NSApplication, NSImage, NSWorkspace, NSWorkspaceIconCreationOptions};
use objc2_foundation::{MainThreadMarker, NSBundle, NSData, NSString};
use tauri::AppHandle;

use crate::themes::app_icons;

/// What the bundle's custom icon needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BundleIcon {
    Set,
    Clear,
    Keep,
}

/// At launch a bundle keeps a custom icon it already has; one an update
/// replaced has none, so the choice goes back on. Choosing an icon always
/// writes it (or clears it for the bundle's own icon).
fn bundle_icon_action(chosen_now: bool, has_custom: bool, is_default: bool) -> BundleIcon {
    match (chosen_now, has_custom, is_default) {
        (true, _, false) => BundleIcon::Set,
        (true, _, true) => BundleIcon::Clear,
        (false, false, false) => BundleIcon::Set,
        (false, true, true) => BundleIcon::Clear,
        _ => BundleIcon::Keep,
    }
}

/// The newest icon asked for; a worker that wins the lock applies this, so
/// quick successive choices end on the last one.
static WANTED: Mutex<Option<&'static str>> = Mutex::new(None);
static BUNDLE_WRITE: Mutex<()> = Mutex::new(());

/// Shows `id` in the Dock and syncs the bundle icon in the background.
/// `chosen_now` is true when the person just picked it in Settings.
pub fn show_app_icon(app: &AppHandle, id: &'static str, chosen_now: bool) {
    let Some(png) = app_icons::png(id) else {
        return;
    };
    let _ = app.run_on_main_thread(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            set_dock_icon(mtm, png);
        }
    });
    let Some(bundle) = running_bundle() else {
        return;
    };
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    std::thread::spawn(move || {
        let _write = BUNDLE_WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(id) = *WANTED.lock().unwrap_or_else(|e| e.into_inner()) else {
            return;
        };
        let is_default = id == app_icons::DEFAULT_ID;
        let done = match bundle_icon_action(chosen_now, has_custom_icon(&bundle), is_default) {
            BundleIcon::Set => {
                app_icons::png(id).is_some_and(|png| set_bundle_icon(&bundle, Some(png)))
            }
            BundleIcon::Clear => set_bundle_icon(&bundle, None),
            BundleIcon::Keep => true,
        };
        if !done {
            eprintln!("Orbit could not change the icon of {}", bundle.display());
        }
    });
}

fn image(png: &[u8]) -> Option<Retained<NSImage>> {
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png))
}

fn set_dock_icon(mtm: MainThreadMarker, png: &[u8]) {
    if let Some(image) = image(png) {
        // SAFETY: on the main thread (`mtm`), with an image AppKit decoded.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

/// The running .app bundle; `None` for a bare binary (`tauri dev`).
fn running_bundle() -> Option<PathBuf> {
    let path = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
    is_app_bundle(&path).then_some(path)
}

fn is_app_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "app") && path.is_dir()
}

/// Finder keeps a folder's custom icon in an `Icon\r` file inside it.
fn has_custom_icon(bundle: &Path) -> bool {
    bundle.join("Icon\r").exists()
}

/// Puts `png` on the bundle, or restores the bundle's own icon for `None`.
/// NSWorkspace may be used off the main thread.
fn set_bundle_icon(bundle: &Path, png: Option<&[u8]>) -> bool {
    let image = match png {
        Some(bytes) => match image(bytes) {
            Some(image) => Some(image),
            None => return false,
        },
        None => None,
    };
    let path = NSString::from_str(&bundle.to_string_lossy());
    NSWorkspace::sharedWorkspace().setIcon_forFile_options(
        image.as_deref(),
        &path,
        NSWorkspaceIconCreationOptions::empty(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_an_icon_always_writes_the_bundle() {
        assert_eq!(bundle_icon_action(true, true, false), BundleIcon::Set);
        assert_eq!(bundle_icon_action(true, false, false), BundleIcon::Set);
        assert_eq!(bundle_icon_action(true, true, true), BundleIcon::Clear);
        assert_eq!(bundle_icon_action(true, false, true), BundleIcon::Clear);
    }

    #[test]
    fn launch_only_repairs_a_bundle_that_lost_or_kept_the_wrong_icon() {
        // An update replaced the bundle: put the choice back.
        assert_eq!(bundle_icon_action(false, false, false), BundleIcon::Set);
        // Back on the bundle's own icon with a custom one left over.
        assert_eq!(bundle_icon_action(false, true, true), BundleIcon::Clear);
        assert_eq!(bundle_icon_action(false, true, false), BundleIcon::Keep);
        assert_eq!(bundle_icon_action(false, false, true), BundleIcon::Keep);
    }

    #[test]
    fn only_app_folders_are_bundles() {
        let dir = std::env::temp_dir().join(format!("orbit-icon-{}", std::process::id()));
        let app = dir.join("Orbit Dev.app");
        std::fs::create_dir_all(&app).unwrap();
        assert!(is_app_bundle(&app));
        assert!(!is_app_bundle(&dir));
        assert!(!is_app_bundle(Path::new("/nonexistent/Orbit.app")));
        assert!(!has_custom_icon(&app));
        std::fs::write(app.join("Icon\r"), b"").unwrap();
        assert!(has_custom_icon(&app));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
