use anyhow::{bail, Result};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

pub fn wait_bounded(
    child: &mut Child,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<ExitStatus> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if cancel.load(Ordering::Relaxed) || start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Runtime operation cancelled or timed out");
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Fresh, private, capped diagnostics per launch. Drain both pipes even after the
/// cap is reached, so a noisy game cannot exhaust storage or deadlock on output.
pub fn log_file(path: &Path) -> Result<Arc<Mutex<File>>> {
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        bail!("Log path cannot be a symlink");
    }
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(Arc::new(Mutex::new(options.open(path)?)))
}
pub fn spawn_logged(cmd: &mut Command, log: &Arc<Mutex<File>>) -> Result<Child> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(stdout) = child.stdout.take() {
        drain(stdout, log.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        drain(stderr, log.clone());
    }
    Ok(child)
}
fn drain(mut input: impl Read + Send + 'static, log: Arc<Mutex<File>>) {
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        let mut capped = false;
        while let Ok(n) = input.read(&mut buffer) {
            if n == 0 {
                break;
            }
            if capped {
                continue;
            }
            if let Ok(mut file) = log.lock() {
                let used = file.metadata().map(|m| m.len()).unwrap_or(1_048_576);
                let remaining = 1_048_576u64.saturating_sub(used) as usize;
                if remaining == 0 {
                    capped = true;
                    continue;
                }
                let to_write = n.min(remaining);
                let _ = file.write_all(&buffer[..to_write]);
                if to_write == remaining {
                    capped = true;
                }
            }
        }
    });
}

/// Games run as their own macOS app in a session of their own (see
/// `platform::macos::detached_spawn`). Unit-test binaries have no trampoline,
/// so they only start the new session.
pub fn detached(command: &Command) -> Result<Command> {
    #[cfg(all(target_os = "macos", not(test)))]
    return Ok(crate::platform::macos::detached_spawn::wrap(command)?);
    #[cfg(any(not(target_os = "macos"), test))]
    {
        let mut copy = Command::new(command.get_program());
        copy.args(command.get_args());
        for (key, value) in command.get_envs() {
            match value {
                Some(value) => copy.env(key, value),
                None => copy.env_remove(key),
            };
        }
        if let Some(dir) = command.get_current_dir() {
            copy.current_dir(dir);
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::process::CommandExt;
            // SAFETY: setsid is async-signal-safe.
            unsafe {
                copy.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
        }
        Ok(copy)
    }
}

pub fn base_command(executable: &Path) -> Command {
    let mut cmd = Command::new(executable);
    // Do not pass Orbit's metadata API credentials to games.
    cmd.env_clear();
    for key in [
        "HOME",
        "USER",
        "TMPDIR",
        "LANG",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    cmd
}

pub fn bundled_gstreamer_env(executable: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    let Some(wine_root) = executable.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    let framework = wine_root.join("lib/GStreamer.framework");
    let Some(version_root) = ["Versions/Current", "Versions/1.0", ""]
        .into_iter()
        .map(|rel| {
            if rel.is_empty() {
                framework.clone()
            } else {
                framework.join(rel)
            }
        })
        .find(|dir| dir.is_dir())
    else {
        return Vec::new();
    };
    let mut vars = Vec::new();
    let plugins = version_root.join("lib/gstreamer-1.0");
    if plugins.is_dir() {
        vars.push(("GST_PLUGIN_SYSTEM_PATH_1_0", plugins.into_os_string()));
    }
    let scanner = version_root.join("libexec/gstreamer-1.0/gst-plugin-scanner");
    if scanner.is_file() {
        vars.push(("GST_PLUGIN_SCANNER_1_0", scanner.into_os_string()));
    }
    vars
}

pub fn command(executable: &Path, prefix: &Path) -> Command {
    let mut cmd = base_command(executable);
    cmd.env("WINEPREFIX", prefix)
        .env("WINEDEBUG", "-all")
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .envs(super::wine_capabilities::container_sync_env(executable))
        .envs(super::controllers::container_controller_env())
        .envs(super::audio::container_audio_env())
        .envs(bundled_gstreamer_env(executable));
    if let Some(bin) = executable.parent() {
        let mut path = bin.as_os_str().to_owned();
        path.push(":/usr/bin:/bin:/usr/sbin:/sbin");
        cmd.env("PATH", path);
        cmd.env("WINESERVER", bin.join("wineserver"));
        cmd.env("WINELOADER", executable);
    }
    cmd
}
