use super::*;
use std::{fs, path::PathBuf};

fn sandbox() -> PathBuf {
    let p = std::env::temp_dir().join(format!("orbit-runtime-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn profile_round_trip_and_old_launches_remain_readable() {
    let config: crate::models::LaunchConfiguration = serde_json::from_value(serde_json::json!({
        "type":"wine", "profile": {"executable":"/Games/My Game.exe", "runtimePath":"/opt/wine/bin/wine"}
    })).unwrap();
    let json = serde_json::to_string(&config).unwrap();
    assert_eq!(
        serde_json::from_str::<crate::models::LaunchConfiguration>(&json).unwrap(),
        config
    );
    assert!(serde_json::from_str::<crate::models::LaunchConfiguration>(
        r#"{"type":"steam","appId":"570"}"#
    )
    .is_ok());
}

#[test]
fn rejects_prefix_escape_and_symlinks() {
    let root = sandbox();
    assert!(prefix::game_directory(&root, "../outside").is_err());
    assert!(prefix::game_directory(&root, "/outside").is_err());
    let allowed = root.join("steam-windows/prefix");
    fs::create_dir_all(&allowed).unwrap();
    fs::write(allowed.join("system.reg"), b"reg").unwrap();
    assert!(prefix::accept_shared(&allowed, &allowed).is_ok());
    assert!(prefix::accept_shared(&root, &allowed).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(std::env::temp_dir(), root.join("game")).unwrap();
        assert!(prefix::game_directory(&root, "game").is_err());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_non_pe_files_and_reserved_environment() {
    let root = sandbox();
    let exe = root.join("fake.exe");
    fs::write(&exe, b"not a Windows executable").unwrap();
    assert!(validation::windows_executable(&exe).is_err());
    let sidecar = root.join("._re9.exe");
    fs::write(&sidecar, [0x00, 0x05, 0x16, 0x07]).unwrap();
    let sidecar_err = validation::windows_executable(&sidecar).unwrap_err();
    assert!(
        sidecar_err.to_string().contains("macOS metadata"),
        "expected clear metadata-file error, got: {sidecar_err:#}"
    );
    let mut profile = WineProfile::default();
    profile
        .environment
        .insert("WINEPREFIX".into(), "/shared".into());
    assert!(profile.validate_options().is_err());
    profile.environment.clear();
    profile
        .environment
        .insert("DYLD_INSERT_LIBRARIES".into(), "evil".into());
    assert!(profile.validate_options().is_err());
    profile.environment.clear();
    profile
        .environment
        .insert("D3DM_MAX_FPS".into(), "60".into());
    profile.environment.insert("D3DM_MTL4".into(), "1".into());
    profile
        .environment
        .insert("D3DM_SUPPORT_DXR".into(), "1".into());
    profile.arguments = vec!["a b".into(), "$(touch /tmp/should-not-exist)".into()];
    assert!(profile.validate_options().is_ok());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn valid_pe_and_arguments_remain_literal() {
    let root = sandbox();
    let exe = root.join("game with spaces.exe");
    let mut bytes = vec![0u8; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    fs::write(&exe, bytes).unwrap();
    assert!(validation::windows_executable(&exe).is_ok());
    let sidecar = root.join("._game with spaces.exe");
    fs::write(&sidecar, [0x00, 0x05, 0x16, 0x07]).unwrap();
    assert_eq!(
        validation::windows_executable_for_launch(&sidecar).unwrap(),
        exe.canonicalize().unwrap()
    );
    assert!(
        validation::windows_executable_for_launch(&root.join("sub/../._game with spaces.exe"))
            .is_err()
    );
    let p = WineProfile {
        arguments: vec!["hello world".into(), "; echo nope".into()],
        ..Default::default()
    };
    let cmd = runtime::game_command(&PathBuf::from("/wine"), &root, &exe, &p);
    assert_eq!(
        cmd.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        vec![
            exe.to_string_lossy().into_owned(),
            "hello world".into(),
            "; echo nope".into()
        ]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn bounded_child_wait_times_out_and_reaps() {
    #[cfg(unix)]
    {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("10")
            .spawn()
            .unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        assert!(
            process::wait_bounded(&mut child, std::time::Duration::from_millis(20), &cancel)
                .is_err()
        );
        assert!(child.try_wait().unwrap().is_some());
    }
}

#[cfg(unix)]
fn script(path: &std::path::Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
#[cfg(unix)]
fn detects_real_version_output_and_rejects_missing_server() {
    let root = sandbox();
    script(&root.join("wine"), "printf 'wine-test-1.0\\n'");
    assert!(detection::probe(&root.join("wine")).is_err());
    script(&root.join("wineserver"), "exit 0");
    assert_eq!(
        detection::probe(&root.join("wine")).unwrap().version,
        "wine-test-1.0"
    );
    script(&root.join("wine"), "printf 'not wine\\n'");
    assert!(detection::probe(&root.join("wine")).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn probe_allows_slow_first_start_initialization() {
    let root = sandbox();
    script(&root.join("wine"), "sleep 4; printf 'wine-slow-start\\n'");
    script(&root.join("wineserver"), "exit 0");
    let runtime = detection::probe(&root.join("wine")).unwrap();
    assert_eq!(runtime.version, "wine-slow-start");
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn failed_prefix_setup_is_removed_and_can_be_retried() {
    use std::sync::atomic::AtomicBool;
    let root = sandbox();
    script(&root.join("wine"), "exit 7");
    script(&root.join("wineserver"), "exit 0");
    let runtime = detection::WineInstallation {
        path: root.join("wine").to_string_lossy().into_owned(),
        server_path: root.join("wineserver").to_string_lossy().into_owned(),
        version: "wine-test".into(),
    };
    let dir = prefix::game_directory(&root.join("data"), "game").unwrap();
    let log = process::log_file(&dir.join("latest.log")).unwrap();
    assert!(prefix::prepare(&dir, &runtime, &AtomicBool::new(false), &log).is_err());
    assert!(!dir.join("prefix").exists());
    script(
        &root.join("wine"),
        "mkdir -p \"$WINEPREFIX\" && touch \"$WINEPREFIX/system.reg\"",
    );
    assert!(prefix::prepare(&dir, &runtime, &AtomicBool::new(false), &log).is_ok());
    fs::write(dir.join("prefix/sentinel"), b"keep").unwrap();
    let other = detection::WineInstallation {
        version: "wine-other".into(),
        ..runtime
    };
    assert!(prefix::prepare(&dir, &other, &AtomicBool::new(false), &log).is_ok());
    let marker: detection::WineInstallation =
        serde_json::from_slice(&fs::read(dir.join("runtime.json")).unwrap()).unwrap();
    assert_eq!(marker.version, "wine-other");
    assert_eq!(fs::read(dir.join("prefix/sentinel")).unwrap(), b"keep");
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn prefix_is_ready_when_wineboot_exits_nonzero_but_writes_system_reg() {
    use std::sync::atomic::AtomicBool;
    let root = sandbox();
    script(
        &root.join("wine"),
        "mkdir -p \"$WINEPREFIX\" && touch \"$WINEPREFIX/system.reg\"; exit 53",
    );
    script(&root.join("wineserver"), "exit 0");
    let runtime = detection::WineInstallation {
        path: root.join("wine").to_string_lossy().into_owned(),
        server_path: root.join("wineserver").to_string_lossy().into_owned(),
        version: "wine-test".into(),
    };
    let dir = prefix::game_directory(&root.join("data"), "game").unwrap();
    let log = process::log_file(&dir.join("latest.log")).unwrap();
    assert!(prefix::prepare(&dir, &runtime, &AtomicBool::new(false), &log).is_ok());
    assert!(dir.join("prefix/system.reg").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn incomplete_prefix_is_replaced_before_wineboot() {
    use std::sync::atomic::AtomicBool;
    let root = sandbox();
    script(
        &root.join("wine"),
        "mkdir -p \"$WINEPREFIX\" && touch \"$WINEPREFIX/system.reg\"",
    );
    script(&root.join("wineserver"), "exit 0");
    let runtime = detection::WineInstallation {
        path: root.join("wine").to_string_lossy().into_owned(),
        server_path: root.join("wineserver").to_string_lossy().into_owned(),
        version: "wine-test".into(),
    };
    let dir = prefix::game_directory(&root.join("data"), "game").unwrap();
    let log = process::log_file(&dir.join("latest.log")).unwrap();
    fs::create_dir_all(dir.join("prefix")).unwrap();
    fs::write(dir.join("prefix/stale"), b"x").unwrap();
    assert!(prefix::prepare(&dir, &runtime, &AtomicBool::new(false), &log).is_ok());
    assert!(dir.join("prefix/system.reg").exists());
    assert!(!dir.join("prefix/stale").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn lifecycle_tracks_child_exit_code_and_reaps_owned_process() {
    use std::sync::atomic::AtomicBool;
    let root = sandbox();
    script(&root.join("wine"), "case \"$1\" in --version) echo wine-test;; wineboot) mkdir -p \"$WINEPREFIX\" && touch \"$WINEPREFIX/system.reg\";; reg) exit 0;; *) echo game-started; exit 7;; esac");
    script(&root.join("wineserver"), "exit 0");
    let exe = root.join("demo.exe");
    let mut bytes = vec![0; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    fs::write(&exe, bytes).unwrap();
    let profile = WineProfile {
        executable: exe.to_string_lossy().into_owned(),
        runtime_path: root.join("wine").to_string_lossy().into_owned(),
        ..Default::default()
    };
    let mut handle = crate::modules::compatibility::structs::adapters::WineAdapter
        .launch(
            &profile,
            "game",
            &root.join("data"),
            &AtomicBool::new(false),
        )
        .unwrap();
    let started = std::time::Instant::now();
    loop {
        if let Some(code) = handle.poll().unwrap() {
            assert_eq!(code, 7);
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(3));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    handle.stop().unwrap();
    assert!(fs::read_to_string(root.join("data/game/latest.log"))
        .unwrap()
        .contains("game-started"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn display_settings_pass_reg_data_flag() {
    let root = sandbox();
    script(
        &root.join("wine"),
        r#"case "$1" in
--version) echo wine-test;;
wineboot) mkdir -p "$WINEPREFIX" && touch "$WINEPREFIX/system.reg";;
reg)
  d=0
  for a in "$@"; do [ "$a" = /d ] && d=1; done
  if [ "$d" -eq 1 ]; then exit 0; fi
  echo 'reg: Invalid syntax. Type "REG ADD /?" for help.'
  exit 1
  ;;
*) echo game-started; exit 0;;
esac"#,
    );
    script(&root.join("wineserver"), "exit 0");
    let exe = root.join("demo.exe");
    let mut bytes = vec![0; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    fs::write(&exe, bytes).unwrap();
    let profile = WineProfile {
        executable: exe.to_string_lossy().into_owned(),
        runtime_path: root.join("wine").to_string_lossy().into_owned(),
        ..Default::default()
    };
    crate::modules::compatibility::structs::adapters::WineAdapter
        .launch(
            &profile,
            "game",
            &root.join("data"),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap()
        .stop()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
}

/// Opt-in hardware validation, never represented by a fake executable. Uses an
/// installed Wine distribution and real Windows binary supplied by the operator.
#[test]
#[ignore = "requires ORBIT_TEST_WINE and ORBIT_TEST_EXE on a real host"]
fn real_wine_launch_and_stop() {
    let root = sandbox();
    let profile = WineProfile {
        executable: std::env::var("ORBIT_TEST_EXE").unwrap(),
        runtime_path: std::env::var("ORBIT_TEST_WINE").unwrap(),
        ..Default::default()
    };
    let result = crate::modules::compatibility::structs::adapters::WineAdapter.launch(
        &profile,
        "smoke-game",
        &root,
        &std::sync::atomic::AtomicBool::new(false),
    );
    let mut handle = match result {
        Ok(handle) => handle,
        Err(error) => panic!(
            "{error:#}; diagnostics: {}",
            fs::read_to_string(root.join("smoke-game/latest.log")).unwrap_or_default()
        ),
    };
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert_eq!(
        handle.poll().unwrap(),
        None,
        "Windows game must remain running"
    );
    handle.stop().unwrap();
    drop(handle);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn cancellation_reaps_preparation_and_never_creates_a_ready_marker() {
    use std::sync::atomic::AtomicBool;
    let root = sandbox();
    script(&root.join("wine"), "exec /bin/sleep 30");
    script(&root.join("wineserver"), "exit 0");
    let runtime = detection::WineInstallation {
        path: root.join("wine").to_string_lossy().into_owned(),
        server_path: root.join("wineserver").to_string_lossy().into_owned(),
        version: "wine-test".into(),
    };
    let dir = prefix::game_directory(&root.join("data"), "cancelled").unwrap();
    let log = process::log_file(&dir.join("latest.log")).unwrap();
    let start = std::time::Instant::now();
    assert!(prefix::prepare(&dir, &runtime, &AtomicBool::new(true), &log).is_err());
    assert!(start.elapsed() < std::time::Duration::from_secs(3));
    assert!(!dir.join("runtime.json").exists());
    assert!(!dir.join("prefix").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn child_environment_does_not_inherit_orbit_credentials() {
    let command = process::command(
        std::path::Path::new("/opt/wine/bin/wine"),
        std::path::Path::new("/private-prefix"),
    );
    let configured: std::collections::BTreeMap<_, _> = command
        .get_envs()
        .filter_map(|(key, value)| {
            value.map(|value| {
                (
                    key.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
        })
        .collect();
    assert_eq!(configured.get("WINEPREFIX").unwrap(), "/private-prefix");
    assert_eq!(configured.get("LANG").unwrap(), "en_US.UTF-8");
    assert_eq!(configured.get("LC_ALL").unwrap(), "en_US.UTF-8");
    assert_eq!(
        configured.get("PATH").unwrap(),
        "/opt/wine/bin:/usr/bin:/bin:/usr/sbin:/sbin"
    );
    assert_eq!(
        configured.get("WINESERVER").unwrap(),
        "/opt/wine/bin/wineserver"
    );
    assert_eq!(configured.get("WINELOADER").unwrap(), "/opt/wine/bin/wine");
    assert!(!configured.contains_key("RAWG_API_KEY"));
    assert!(!configured.contains_key("STEAMGRIDDB_API_KEY"));
    assert!(!configured.contains_key("DYLD_INSERT_LIBRARIES"));
}

#[test]
fn wine_profile_survives_database_reopen_without_changing_existing_games() {
    use crate::database::GameRepository;
    use crate::models::{CreateGameRequest, GamePlatform, GameProvider, LaunchConfiguration};
    let root = sandbox();
    let path = root.join("library.sqlite");
    let repo = GameRepository::open(&path).unwrap();
    let config = LaunchConfiguration::Wine {
        profile: WineProfile {
            executable: "/games/demo.exe".into(),
            runtime_path: "/wine/bin/wine".into(),
            arguments: vec!["two words".into()],
            ..Default::default()
        },
    };
    let game = repo
        .create_game(CreateGameRequest {
            title: "Windows game".into(),
            description: None,
            provider: GameProvider::Manual,
            platform: GamePlatform::Windows,
            launch_config: config.clone(),
            artwork: None,
            install_size_bytes: None,
        })
        .unwrap();
    drop(repo);
    let repo = GameRepository::open(&path).unwrap();
    let restored = repo.get_game(&game.id).unwrap().unwrap();
    assert_eq!(restored.launch_config, config);
    assert_eq!(restored.platform, GamePlatform::Windows);
    drop(repo);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn diagnostics_are_capped_while_output_keeps_draining() {
    let root = sandbox();
    let log = process::log_file(&root.join("log")).unwrap();
    let mut command = std::process::Command::new("/usr/bin/head");
    command.args(["-c", "2097152", "/dev/zero"]);
    let mut child = process::spawn_logged(&mut command, &log).unwrap();
    assert!(process::wait_bounded(
        &mut child,
        std::time::Duration::from_secs(3),
        &std::sync::atomic::AtomicBool::new(false)
    )
    .unwrap()
    .success());
    assert!(fs::metadata(root.join("log")).unwrap().len() <= 1_048_576);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn sanitized_child_environment_excludes_inherited_values() {
    std::env::set_var("ORBIT_RUNTIME_TEST_SECRET", "test-value");
    let output = process::base_command(std::path::Path::new("/usr/bin/env"))
        .output()
        .unwrap();
    std::env::remove_var("ORBIT_RUNTIME_TEST_SECRET");
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("ORBIT_RUNTIME_TEST_SECRET"));
}

#[test]
#[cfg(unix)]
fn command_exposes_bundled_gstreamer_paths_and_ignores_missing_bundle() {
    let root = sandbox();
    let wine = root.join("Contents/MacOS/wine");
    let ver = root.join("Contents/lib/GStreamer.framework/Versions/1.0");
    let plugins = ver.join("lib/gstreamer-1.0");
    let scanner = ver.join("libexec/gstreamer-1.0/gst-plugin-scanner");
    fs::create_dir_all(wine.parent().unwrap()).unwrap();
    fs::create_dir_all(&plugins).unwrap();
    fs::create_dir_all(scanner.parent().unwrap()).unwrap();
    fs::write(&wine, b"").unwrap();
    fs::write(&scanner, b"").unwrap();
    std::os::unix::fs::symlink(
        "1.0",
        root.join("Contents/lib/GStreamer.framework/Versions/Current"),
    )
    .unwrap();
    let current = root.join("Contents/lib/GStreamer.framework/Versions/Current");

    let env = |cmd: &std::process::Command, key: &str| {
        cmd.get_envs()
            .find(|(name, _)| *name == key)
            .and_then(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
    };

    let cmd = process::command(&wine, &root.join("prefix"));
    assert_eq!(
        env(&cmd, "GST_PLUGIN_SYSTEM_PATH_1_0").as_deref(),
        Some(current.join("lib/gstreamer-1.0").to_string_lossy().as_ref())
    );
    assert_eq!(
        env(&cmd, "GST_PLUGIN_SCANNER_1_0").as_deref(),
        Some(
            current
                .join("libexec/gstreamer-1.0/gst-plugin-scanner")
                .to_string_lossy()
                .as_ref()
        )
    );

    let plain = process::command(
        std::path::Path::new("/opt/wine/bin/wine"),
        &root.join("prefix"),
    );
    assert_eq!(env(&plain, "GST_PLUGIN_SYSTEM_PATH_1_0"), None);
    assert_eq!(env(&plain, "GST_PLUGIN_SCANNER_1_0"), None);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn container_upgrade_runs_wineboot_unlinked_and_does_not_copy_update_timestamp() {
    let root = sandbox();
    let old_dist = root.join("old-wine");
    let new_dist = root.join("new-wine");
    fs::create_dir_all(old_dist.join("MacOS")).unwrap();
    fs::create_dir_all(old_dist.join("share/wine")).unwrap();
    fs::create_dir_all(new_dist.join("MacOS")).unwrap();
    fs::create_dir_all(new_dist.join("share/wine")).unwrap();
    fs::create_dir_all(new_dist.join("lib/wine/x86_64-unix")).unwrap();
    fs::write(old_dist.join("share/wine/wine.inf"), b"[Version]\n").unwrap();
    fs::write(
        new_dist.join("share/wine/wine.inf"),
        b"[Version]\n[RegisterDlls]\nwinegstreamer.dll\n",
    )
    .unwrap();
    fs::write(
        new_dist.join("lib/wine/x86_64-unix/winegstreamer.so"),
        b"so",
    )
    .unwrap();
    script(&old_dist.join("MacOS/wineserver"), "exit 0");
    script(&new_dist.join("MacOS/wineserver"), "exit 0");
    script(
        &old_dist.join("MacOS/wine"),
        "if [ \"$1\" = wineboot ]; then mkdir -p \"$WINEPREFIX/drive_c/windows/system32\" \"$WINEPREFIX/drive_c/windows/winsxs/x86_old\"; echo '[reg]' > \"$WINEPREFIX/system.reg\"; echo 'old' > \"$WINEPREFIX/drive_c/windows/system32/kernel32.dll\"; echo 'old-xs' > \"$WINEPREFIX/drive_c/windows/winsxs/x86_old/manifest.xml\"; echo '100' > \"$WINEPREFIX/.update-timestamp\"; fi",
    );
    let boot_log = root.join("new-wineboot.log");
    script(
        &new_dist.join("MacOS/wine"),
        &format!(
            "if [ \"$1\" = wineboot ]; then echo \"$1:$2:$WINEPREFIX\" >> '{}'; mkdir -p \"$WINEPREFIX/drive_c/windows/system32\" \"$WINEPREFIX/drive_c/windows/winsxs/x86_old\"; printf '[Software\\\\Wine]\\n\"winegstreamer.dll\"\\n' > \"$WINEPREFIX/system.reg\"; echo 'new' > \"$WINEPREFIX/drive_c/windows/system32/kernel32.dll\"; echo 'new-xs' > \"$WINEPREFIX/drive_c/windows/winsxs/x86_old/manifest.xml\"; echo 'newgst' > \"$WINEPREFIX/drive_c/windows/system32/winegstreamer.dll\"; echo '200' > \"$WINEPREFIX/.update-timestamp\"; fi",
            boot_log.display()
        ),
    );

    let old_runtime = super::detection::WineInstallation {
        version: "26.3.0-2".into(),
        path: old_dist.join("MacOS/wine").to_string_lossy().into_owned(),
        server_path: old_dist
            .join("MacOS/wineserver")
            .to_string_lossy()
            .into_owned(),
    };
    let new_runtime = super::detection::WineInstallation {
        version: "26.3.0-3".into(),
        path: new_dist.join("MacOS/wine").to_string_lossy().into_owned(),
        server_path: new_dist
            .join("MacOS/wineserver")
            .to_string_lossy()
            .into_owned(),
    };
    let data = root.join("data");
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let log_file = std::sync::Arc::new(std::sync::Mutex::new(
        fs::File::create(root.join("launch.log")).unwrap(),
    ));

    let first = containers::prepare_game(
        &data,
        "steam-3764200",
        &old_runtime,
        None,
        &cancel,
        &log_file,
    )
    .unwrap();
    let old_base_dir = fs::read_dir(data.join("containers/bases"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let old_base_kernel = old_base_dir.join("prefix/drive_c/windows/system32/kernel32.dll");
    let old_base_winsxs = old_base_dir.join("prefix/drive_c/windows/winsxs/x86_old/manifest.xml");
    assert_eq!(fs::read_to_string(&old_base_kernel).unwrap().trim(), "old");
    assert_eq!(
        fs::read_to_string(&old_base_winsxs).unwrap().trim(),
        "old-xs"
    );

    // Simulate a previously poisoned upgrade state: .update-timestamp was already
    // overwritten to match the new build, while system.reg still lacks winegstreamer.dll.
    fs::write(first.prefix.join(".update-timestamp"), b"200\n").unwrap();

    let upgraded = containers::prepare_game(
        &data,
        "steam-3764200",
        &new_runtime,
        None,
        &cancel,
        &log_file,
    )
    .unwrap();
    assert_eq!(upgraded.prefix, first.prefix);
    assert_eq!(
        fs::read_to_string(&old_base_kernel).unwrap().trim(),
        "old",
        "upgrading the container must not mutate the old base prefix through symlinks"
    );
    assert_eq!(
        fs::read_to_string(&old_base_winsxs).unwrap().trim(),
        "old-xs",
        "upgrading the container must also unlink nested winsxs symlinks before wineboot -u"
    );
    let reg = fs::read_to_string(upgraded.prefix.join("system.reg")).unwrap();
    assert!(
        reg.contains("winegstreamer.dll"),
        "upgrading container must run wineboot -u even if .update-timestamp was stale/copied"
    );
    let gst_link = upgraded
        .prefix
        .join("drive_c/windows/system32/winegstreamer.dll");
    assert!(gst_link.exists());
    assert!(fs::symlink_metadata(&gst_link)
        .unwrap()
        .file_type()
        .is_symlink());

    // Confirm link_windows_from_base itself never copies .update-timestamp.
    let probe_base = root.join("probe-base");
    let probe_game = root.join("probe-game");
    fs::create_dir_all(probe_base.join("drive_c/windows/system32")).unwrap();
    fs::create_dir_all(probe_game.join("drive_c/windows/system32")).unwrap();
    fs::write(probe_base.join(".update-timestamp"), b"999").unwrap();
    fs::write(probe_game.join(".update-timestamp"), b"111").unwrap();
    containers::link_windows_from_base(&probe_base, &probe_game).unwrap();
    assert_eq!(
        fs::read_to_string(probe_game.join(".update-timestamp")).unwrap(),
        "111"
    );

    // A second prepare with the same new runtime and healthy system.reg should not re-run wineboot -u.
    let before = fs::read_to_string(&boot_log).unwrap();
    containers::prepare_game(
        &data,
        "steam-3764200",
        &new_runtime,
        None,
        &cancel,
        &log_file,
    )
    .unwrap();
    let after = fs::read_to_string(&boot_log).unwrap();
    assert_eq!(
        before, after,
        "healthy up-to-date container must skip wineboot -u"
    );

    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn failed_server_monitor_is_not_reported_as_successful_game_exit() {
    let root = sandbox();
    script(&root.join("wine"), "case \"$1\" in --version) echo wine-test;; wineboot) mkdir -p \"$WINEPREFIX\" && touch \"$WINEPREFIX/system.reg\";; reg) exit 0;; *) touch \"$WINEPREFIX/game-started\";; esac");
    script(
        &root.join("wineserver"),
        "if [ \"$1\" = -w ] && [ -f \"$WINEPREFIX/game-started\" ]; then exit 5; fi; exit 0",
    );
    let exe = root.join("demo.exe");
    let mut bytes = vec![0; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    fs::write(&exe, bytes).unwrap();
    let profile = WineProfile {
        executable: exe.to_string_lossy().into_owned(),
        runtime_path: root.join("wine").to_string_lossy().into_owned(),
        ..Default::default()
    };
    let mut handle = crate::modules::compatibility::structs::adapters::WineAdapter
        .launch(
            &profile,
            "game",
            &root.join("data"),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .unwrap();
    let start = std::time::Instant::now();
    loop {
        match handle.poll() {
            Err(_) => break,
            Ok(None) => {}
            Ok(Some(_)) => panic!("A failed monitor cannot certify game exit"),
        }
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    fs::remove_file(root.join("data/containers/games/game/prefix/game-started")).unwrap();
    handle.stop().unwrap();
    drop(handle);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[cfg(unix)]
fn broken_graphics_aborts_before_spawning_the_game() {
    let root = sandbox();
    script(&root.join("wine"), "case \"$1\" in --version) echo wine-test;; wineboot) mkdir -p \"$WINEPREFIX\" && touch \"$WINEPREFIX/system.reg\";; reg) exit 0;; *) touch \"$WINEPREFIX/game-started\";; esac");
    script(&root.join("wineserver"), "exit 0");
    let exe = root.join("demo.exe");
    let mut bytes = vec![0; 128];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60..64].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..68].copy_from_slice(b"PE\0\0");
    fs::write(&exe, bytes).unwrap();
    let profile = WineProfile {
        executable: exe.to_string_lossy().into_owned(),
        runtime_path: root.join("wine").to_string_lossy().into_owned(),
        effective: settings::CompatibilitySettings {
            graphics: settings::GraphicsBackend::D3dmetal,
            ..Default::default()
        },
        ..Default::default()
    };
    let result = crate::modules::compatibility::structs::adapters::WineAdapter.launch(
        &profile,
        "game",
        &root.join("data"),
        &std::sync::atomic::AtomicBool::new(false),
    );
    assert!(
        result.is_err(),
        "An unavailable graphics backend must not launch with Wine defaults"
    );
    assert!(!root
        .join("data/containers/games/game/prefix/game-started")
        .exists());
    fs::remove_dir_all(root).unwrap();
}
