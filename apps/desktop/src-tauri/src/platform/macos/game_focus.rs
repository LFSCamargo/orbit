//! macOS window discovery and cooperative activation for a tracked game.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use core_foundation::{dictionary::CFDictionary, number::CFNumber, string::CFString};
use core_graphics::geometry::CGRect;
use core_graphics::window::{
    create_description_from_array, create_window_list, kCGNullWindowID,
    kCGWindowListExcludeDesktopElements,
};
use objc2::runtime::NSObjectProtocol;
use objc2::sel;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSRunningApplication, NSWorkspace,
};
use objc2_foundation::MainThreadMarker;
use tauri::{AppHandle, Manager};

use crate::models::LaunchConfiguration;
use crate::modules::compatibility::adapters::wine::windows_process::is_game_process;
use crate::AppState;

static FOCUS_REQUEST: AtomicU64 = AtomicU64::new(0);
const WINDOW_POLL: Duration = Duration::from_millis(500);
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) enum GameTarget {
    Wine {
        started: SystemTime,
        pid: Option<u32>,
    },
    Bundle(PathBuf),
    SteamInstall(PathBuf),
    Process(u32),
}

impl GameTarget {
    pub(crate) fn from_launch(
        config: &LaunchConfiguration,
        started: SystemTime,
        pid: Option<u32>,
        pid_is_game: bool,
    ) -> Option<Self> {
        match config {
            LaunchConfiguration::Wine { .. } => Some(Self::Wine { started, pid }),
            LaunchConfiguration::OpenApplication {
                application_path, ..
            }
            | LaunchConfiguration::OpenFile {
                application_path: Some(application_path),
                ..
            } => Path::new(application_path)
                .canonicalize()
                .ok()
                .map(Self::Bundle),
            LaunchConfiguration::Steam { app_id } => steam_install(app_id).map(Self::SteamInstall),
            _ => pid.filter(|_| pid_is_game).map(Self::Process),
        }
    }

    fn matches(&self, app: &NSRunningApplication) -> bool {
        let pid = app.processIdentifier();
        match self {
            Self::Wine { started, .. } => {
                let launched_during_session = app.launchDate().is_some_and(|date| {
                    started
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .is_ok_and(|time| date.timeIntervalSince1970() >= time.as_secs_f64() - 1.0)
                });
                launched_during_session && argv0(pid).is_some_and(|arg| is_game_process(&arg))
            }
            Self::Bundle(bundle) => app
                .bundleURL()
                .and_then(|url| url.path())
                .and_then(|path| Path::new(&path.to_string()).canonicalize().ok())
                .is_some_and(|path| path == *bundle),
            Self::SteamInstall(install) => app
                .executableURL()
                .and_then(|url| url.path())
                .and_then(|path| Path::new(&path.to_string()).canonicalize().ok())
                .is_some_and(|path| path.starts_with(install)),
            Self::Process(game_pid) => u32::try_from(pid) == Ok(*game_pid),
        }
    }

    fn tracked_pid(&self) -> Option<u32> {
        match self {
            Self::Wine { pid, .. } => *pid,
            Self::Process(pid) => Some(*pid),
            _ => None,
        }
    }
}

fn steam_install(app_id: &str) -> Option<PathBuf> {
    use crate::modules::clients::adapters::steam::{
        common::{manifest, vdf},
        mac::client,
    };
    if !crate::modules::clients::adapters::steam::common::install::valid_app_id(app_id) {
        return None;
    }

    let root = client::steam_root()?;
    let folders = root.join("steamapps/libraryfolders.vdf");
    use std::io::Read;
    const MAX_LIBRARY_BYTES: u64 = 1024 * 1024;
    let extras = std::fs::metadata(&folders)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= MAX_LIBRARY_BYTES)
        .and_then(|_| {
            let mut content = String::new();
            std::fs::File::open(folders)
                .ok()?
                .take(MAX_LIBRARY_BYTES)
                .read_to_string(&mut content)
                .ok()?;
            Some(vdf::library_folder_paths(&content))
        })
        .unwrap_or_default();
    std::iter::once(root)
        .chain(extras)
        .filter(|path| path.is_absolute())
        .find_map(|library| {
            let steamapps = if library.ends_with("steamapps") {
                library
            } else {
                library.join("steamapps")
            };
            let manifest = steamapps.join(format!("appmanifest_{app_id}.acf"));
            let folder = manifest::installdir_in(&manifest, app_id)?;
            let common = steamapps.join("common").canonicalize().ok()?;
            let install = common.join(folder).canonicalize().ok()?;
            (install != common && install.starts_with(common)).then_some(install)
        })
}

pub(super) fn cancel_pending_focus() {
    FOCUS_REQUEST.fetch_add(1, Ordering::Relaxed);
}

struct FocusRequest<'a> {
    app: &'a AppHandle,
    session_id: &'a str,
    generation: u64,
}

impl<'a> FocusRequest<'a> {
    fn new(app: &'a AppHandle, session_id: &'a str) -> Self {
        Self {
            app,
            session_id,
            generation: FOCUS_REQUEST.fetch_add(1, Ordering::Relaxed) + 1,
        }
    }

    fn current(&self) -> bool {
        self.generation == FOCUS_REQUEST.load(Ordering::Relaxed)
            && self
                .app
                .state::<AppState>()
                .sessions
                .get_active()
                .is_some_and(|session| session.id == self.session_id)
    }

    fn on_main<T: Send + 'static>(
        &self,
        f: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
    ) -> Option<T> {
        let (send, receive) = mpsc::sync_channel(1);
        let app = self.app.clone();
        let session_id = self.session_id.to_owned();
        let generation = self.generation;
        self.app
            .run_on_main_thread(move || {
                let request = FocusRequest {
                    app: &app,
                    session_id: &session_id,
                    generation,
                };
                if let Some(mtm) = MainThreadMarker::new().filter(|_| request.current()) {
                    let _ = send.send(f(mtm));
                }
            })
            .ok()?;
        receive.recv_timeout(ACTIVATION_TIMEOUT).ok()
    }

    fn activate(&self, pid: i32) -> bool {
        if self.on_main(move |mtm| request_activation(mtm, pid)) != Some(true) {
            return false;
        }

        let deadline = Instant::now() + ACTIVATION_TIMEOUT;
        while self.current() && Instant::now() < deadline {
            if frontmost_pid() == Some(pid) {
                return self.on_main(move |mtm| {
                    if frontmost_pid() != Some(pid) {
                        return false;
                    }
                    NSApplication::sharedApplication(mtm).hide(None);
                    true
                }) == Some(true);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }
}

pub(crate) fn focus_game_when_ready(app: AppHandle, session_id: String, target: GameTarget) {
    let generation = FocusRequest::new(&app, &session_id).generation;
    std::thread::spawn(move || {
        let request = FocusRequest {
            app: &app,
            session_id: &session_id,
            generation,
        };
        let deadline = Instant::now() + Duration::from_secs(180);
        while Instant::now() < deadline && request.current() {
            if let Some(pid) = find_game(&target, false) {
                if request.activate(pid) {
                    return;
                }
            }
            std::thread::sleep(WINDOW_POLL);
        }
    });
}

pub(crate) fn resume(app: &AppHandle, session_id: &str, target: &GameTarget) -> Result<(), String> {
    let request = FocusRequest::new(app, session_id);
    let pid = find_game(target, true).ok_or("The game window is not ready")?;
    let set_display = |visible| {
        let app = app.clone();
        let session_id = session_id.to_owned();
        request.on_main(move |_| {
            app.state::<AppState>()
                .sessions
                .set_game_display_visible(Some(&session_id), visible);
        })
    };
    set_display(true).ok_or("The game session is no longer active")?;
    if request.activate(pid) {
        return Ok(());
    }
    // A concurrent Home press or session exit already restores the monitor.
    if request.current() && set_display(false).is_none() {
        eprintln!("[orbit] Could not restore the display after a failed resume");
    }
    Err("macOS did not focus the game".into())
}

fn frontmost_pid() -> Option<i32> {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
}

fn request_activation(mtm: MainThreadMarker, pid: i32) -> bool {
    let Some(game) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
        return false;
    };
    if game.isHidden() {
        game.unhide();
    }
    if frontmost_pid() == Some(pid) {
        return true;
    }

    let orbit = NSApplication::sharedApplication(mtm);
    let options = NSApplicationActivationOptions::ActivateAllWindows;
    // Cooperative activation is available from macOS 14. Orbit supports 12+.
    if orbit.respondsToSelector(sel!(yieldActivationToApplication:)) {
        orbit.yieldActivationToApplication(&game);
        game.activateFromApplication_options(&NSRunningApplication::currentApplication(), options)
    } else {
        #[allow(deprecated)]
        game.activateWithOptions(
            options | NSApplicationActivationOptions::ActivateIgnoringOtherApps,
        )
    }
}

fn window_ready(finished_launching: bool, has_window: bool, can_restore: bool) -> bool {
    finished_launching && (has_window || can_restore)
}

fn find_game(target: &GameTarget, resume: bool) -> Option<i32> {
    let owners = window_owners();
    let own = std::process::id() as i32;
    // One window snapshot and one application scan. Windows on other Spaces
    // count, so Resume works when Orbit and the game both use fullscreen.
    NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|app| {
            let pid = app.processIdentifier();
            pid != own
                && app.activationPolicy() != NSApplicationActivationPolicy::Prohibited
                && window_ready(
                    app.isFinishedLaunching(),
                    owners.contains(&pid),
                    resume && app.isHidden(),
                )
                && target.matches(app)
        })
        .max_by_key(|app| {
            let pid = app.processIdentifier();
            (
                u32::try_from(pid).ok() == target.tracked_pid(),
                app.launchDate()
                    .map(|date| date.timeIntervalSince1970() as i64)
                    .unwrap_or_default(),
            )
        })
        .map(|app| app.processIdentifier())
}

fn window_owners() -> HashSet<i32> {
    let Some(windows) = create_window_list(kCGWindowListExcludeDesktopElements, kCGNullWindowID)
        .and_then(create_description_from_array)
    else {
        return HashSet::new();
    };
    let bounds = CFString::new("kCGWindowBounds");
    let owner = CFString::new("kCGWindowOwnerPID");
    windows
        .iter()
        .filter_map(|window| {
            let bounds = window.find(&bounds)?.downcast::<CFDictionary>()?;
            let size = CGRect::from_dict_representation(&bounds)?.size;
            if !can_display_game(size.width, size.height) {
                return None;
            }
            window.find(&owner)?.downcast::<CFNumber>()?.to_i32()
        })
        .collect()
}

// Wine can raise fullscreen or topmost windows above the normal window level.
fn can_display_game(width: f64, height: f64) -> bool {
    width >= 64.0 && height >= 64.0
}

/// `argv[0]` of a same-user process, as `ps` shows it.
pub(crate) fn argv0(pid: i32) -> Option<String> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size: libc::size_t = 0;
    // SAFETY: size query, then a read into a buffer of exactly that size.
    unsafe {
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        let mut buffer = vec![0u8; size.min(1 << 20)];
        size = buffer.len();
        if libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return None;
        }
        buffer.truncate(size);
        parse_procargs(&buffer)
    }
}

/// `KERN_PROCARGS2`: argc (i32), exec path, NUL padding, then argv[0].
pub fn parse_procargs(buffer: &[u8]) -> Option<String> {
    let rest = buffer.get(4..)?;
    let path_end = rest.iter().position(|byte| *byte == 0)?;
    let rest = &rest[path_end..];
    let start = rest.iter().position(|byte| *byte != 0)?;
    let rest = &rest[start..];
    let end = rest
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(rest.len());
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_window_detection_skips_tiny_helper_windows() {
        assert!(!can_display_game(1.0, 1.0));
        assert!(!can_display_game(1920.0, 20.0));
        assert!(can_display_game(160.0, 144.0));
        assert!(can_display_game(1920.0, 1080.0));
    }

    #[test]
    fn launching_game_needs_a_window_but_resume_can_unhide_it() {
        assert!(!window_ready(false, true, false));
        assert!(!window_ready(true, false, false));
        assert!(window_ready(true, true, false));
        assert!(window_ready(true, false, true));
        assert!(!window_ready(false, false, true));
    }

    #[test]
    fn procargs_yield_the_rewritten_windows_argv0() {
        let mut buffer = 2i32.to_ne_bytes().to_vec();
        buffer.extend_from_slice(b"/wine/lib/wine/x86_64-unix/wine\0\0\0\0");
        buffer.extend_from_slice(b"C:\\Games\\GoW.exe\0-dx12\0");
        assert_eq!(
            parse_procargs(&buffer).as_deref(),
            Some("C:\\Games\\GoW.exe")
        );
        assert!(parse_procargs(b"ab").is_none());
    }

    #[test]
    fn reads_argv0_of_a_live_process() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("2")
            .spawn()
            .unwrap();
        let name = argv0(child.id() as i32);
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(name.as_deref(), Some("/bin/sleep"));
    }
}
