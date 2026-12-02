use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tauri::{AppHandle, Manager};

/// Physical monitor bounds for the display Orbit is currently on.
#[derive(Clone, Debug)]
pub struct OrbitScreenPlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
}

impl OrbitScreenPlacement {
    pub fn from_orbit_app(app: &AppHandle) -> Option<Self> {
        let window = app.get_webview_window("main")?;
        let monitor = window
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| window.primary_monitor().ok().flatten())?;
        let position = monitor.position();
        let size = monitor.size();
        Some(Self {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
            scale_factor: monitor.scale_factor(),
        })
    }

    fn applescript_position(&self) -> (i32, i32) {
        let x = (self.x as f64 / self.scale_factor).round() as i32;
        let y = (self.y as f64 / self.scale_factor).round() as i32;
        (x, y)
    }

    fn applescript_size(&self) -> (i32, i32) {
        let width = (self.width as f64 / self.scale_factor).round() as i32;
        let height = (self.height as f64 / self.scale_factor).round() as i32;
        (width, height)
    }
}

/// While a launcher app boots, keep nudging its window onto Orbit's monitor and into fullscreen.
pub fn spawn_app_fullscreen_watcher(process_name: &str, placement: OrbitScreenPlacement) {
    let process_name = process_name.to_string();
    thread::spawn(move || {
        const ATTEMPTS: &[u64] = &[0, 500, 1_500, 3_000, 5_000, 8_000, 12_000];

        let started = Instant::now();
        for &offset_ms in ATTEMPTS {
            let elapsed = started.elapsed();
            let target = Duration::from_millis(offset_ms);
            if elapsed < target {
                thread::sleep(target - elapsed);
            }
            let _ = apply_app_fullscreen_on_screen(&process_name, &placement);
        }
    });
}

const FULLSCREEN_APPLESCRIPT: &str = r#"on run argv
  set targetProcess to item 1 of argv
  set targetX to (item 2 of argv) as integer
  set targetY to (item 3 of argv) as integer
  set targetW to (item 4 of argv) as integer
  set targetH to (item 5 of argv) as integer
  tell application "System Events"
    if not (exists process targetProcess) then error (targetProcess & " not running")
    tell process targetProcess
      set frontmost to true
      repeat 20 times
        if (count of windows) > 0 then exit repeat
        delay 0.15
      end repeat
      if (count of windows) is 0 then error ("No " & targetProcess & " window")
      set appWindow to window 1
      set position of appWindow to {targetX, targetY}
      set size of appWindow to {targetW, targetH}
      delay 0.2
      try
        set value of attribute "AXFullScreen" of appWindow to true
      on error
        keystroke "f" using {command down, control down}
      end try
    end tell
  end tell
end run"#;

fn valid_process_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty() && trimmed.len() <= 255 && !trimmed.chars().any(|c| c.is_control())
}

fn build_fullscreen_command(
    process_name: &str,
    placement: &OrbitScreenPlacement,
) -> Result<Command> {
    if !valid_process_name(process_name) {
        anyhow::bail!("Invalid process name for fullscreen watcher");
    }
    let (x, y) = placement.applescript_position();
    let (width, height) = placement.applescript_size();
    let mut cmd = Command::new("osascript");
    cmd.arg("-e")
        .arg(FULLSCREEN_APPLESCRIPT)
        .arg("--")
        .arg(process_name)
        .arg(x.to_string())
        .arg(y.to_string())
        .arg(width.to_string())
        .arg(height.to_string());
    Ok(cmd)
}

fn apply_app_fullscreen_on_screen(
    process_name: &str,
    placement: &OrbitScreenPlacement,
) -> Result<()> {
    let output = build_fullscreen_command(process_name, placement)?
        .output()
        .with_context(|| format!("Failed to run {process_name} fullscreen AppleScript"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(stderr.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_retina_bounds_to_applescript_points() {
        let placement = OrbitScreenPlacement {
            x: 0,
            y: 0,
            width: 5120,
            height: 2880,
            scale_factor: 2.0,
        };
        assert_eq!(placement.applescript_position(), (0, 0));
        assert_eq!(placement.applescript_size(), (2560, 1440));
    }

    #[test]
    fn passes_process_name_as_argv_never_interpolated_into_script() {
        let placement = OrbitScreenPlacement {
            x: 10,
            y: 20,
            width: 1920,
            height: 1080,
            scale_factor: 1.0,
        };
        let injected = r#"Game" & (do shell script "id") & ""#;
        let cmd = build_fullscreen_command(injected, &placement).expect("builds command");
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args[0], "-e");
        assert!(!args[1].contains("do shell script"));
        assert_eq!(args[2], "--");
        assert_eq!(args[3], injected);
        assert!(build_fullscreen_command("", &placement).is_err());
        assert!(build_fullscreen_command("bad\nname", &placement).is_err());
    }
}
