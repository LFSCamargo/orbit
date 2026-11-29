use super::*;
use std::fs;

#[test]
fn duplicated_drive_libraries_collapse_to_the_main_library() {
    let mut text = String::from(
        "\"libraryfolders\"\n{\n\t\"contentstatsid\"\t\t\"1\"\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"883710\"\t\t\"1\"\n\t\t}\n\t}\n",
    );
    for index in 1..=33 {
        text.push_str(&format!(
            "\t\"{index}\"\n\t{{\n\t\t\"path\"\t\t\"S:\"\n\t}}\n"
        ));
    }
    text.push_str("}\n");
    let repaired = known_libraries(&text, &[]).expect("changed");
    assert_eq!(repaired.matches("\"path\"").count(), 1);
    assert!(repaired.contains("883710"));
    assert!(repaired.contains("contentstatsid"));
    assert!(!repaired.contains("\"S:\""));
    assert_eq!(known_libraries(&repaired, &[]), None, "already clean");
}

#[test]
fn an_install_location_drive_stays_registered_once() {
    let mut text = String::from(
        "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n",
    );
    for (index, path) in ["S:\\\\", "S:", "T:\\\\"].iter().enumerate() {
        text.push_str(&format!(
            "\t\"{}\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t}}\n",
            index + 1
        ));
    }
    text.push_str("}\n");
    let repaired = known_libraries(&text, &["S:\\".to_string()]).expect("changed");
    assert_eq!(repaired.matches("\"path\"").count(), 2, "{repaired}");
    assert!(!repaired.contains("T:"), "another drive library goes");
    assert_eq!(known_libraries(&repaired, &["S:\\".to_string()]), None);
}

#[test]
fn a_kept_client_is_put_back_for_play() {
    let root = std::env::temp_dir().join(format!("orbit-cs-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join(KEPT_SUFFIX), b"MZ").unwrap();
    restore_steam_exe(&root);
    assert!(root.join("steam.exe").is_file());
    assert!(!root.join(KEPT_SUFFIX).exists());
    // An existing client is never replaced.
    fs::write(root.join(KEPT_SUFFIX), b"old").unwrap();
    restore_steam_exe(&root);
    assert_eq!(fs::read(root.join("steam.exe")).unwrap(), b"MZ");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn ready_only_with_this_containers_live_server_and_a_fresh_logon() {
    let prefix = Path::new("/c/games/steam-883710/prefix");
    let running =
        "/wine /c/games/steam-883710/prefix/drive_c/Program Files (x86)/Steam/steam.exe -silent";
    let other = "/wine /c/games/steam-550/prefix/drive_c/Program Files (x86)/Steam/steam.exe";
    let logged = "[2026-11-16 19:33:02] [Logged On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : processing complete";
    let started = "[2026-11-17 09:59:53] System startup time: 27.85 seconds";
    let logs = |bootstrap, connection, console| ClientLogs {
        bootstrap,
        connection,
        console,
    };
    assert!(client_ready(
        running,
        prefix,
        true,
        &logs("", logged, started),
        ClientWait::Startup
    ));
    assert!(
        !client_ready(
            other,
            prefix,
            true,
            &logs("", logged, started),
            ClientWait::Startup
        ),
        "another container's Steam"
    );
    assert!(
        !client_ready(
            running,
            prefix,
            false,
            &logs("", logged, started),
            ClientWait::Startup
        ),
        "a client whose server is gone (a crashed session) is never ready"
    );
    assert!(!client_ready(
        running,
        prefix,
        true,
        &logs("Updating Steam...", logged, started),
        ClientWait::Startup
    ));
    assert!(!client_ready(
        running,
        prefix,
        true,
        &logs("", "[Logged Off, 0, 0] [U:1:0]", started),
        ClientWait::Startup
    ));
    assert!(
        !client_ready(
            running,
            prefix,
            true,
            &logs("", "", started),
            ClientWait::Startup
        ),
        "no fresh logon yet"
    );
}

#[test]
fn a_logged_on_client_that_is_still_starting_up_is_not_ready() {
    // Regression: Play started the game at "Logged On" (09:57:30), seven
    // seconds before Steam finished starting. The game could not attach,
    // asked Steam to relaunch it (AppError_18), and exited 53.
    let prefix = Path::new("/c/games/steam-883710/prefix");
    let running =
        "/wine /c/games/steam-883710/prefix/drive_c/Program Files (x86)/Steam/steam.exe -silent";
    let logged = "[2026-11-17 09:57:30] [Logged On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : processing complete";
    let starting = "[2026-11-17 09:57:30] Could not bind socket to 192.168.15.50:27036: 10048\n[2026-11-17 09:57:31] saving roaming config store to 'sharedconfig.vdf'";
    let logs = |console| ClientLogs {
        bootstrap: "",
        connection: logged,
        console,
    };
    assert!(!client_ready(
        running,
        prefix,
        true,
        &logs(starting),
        ClientWait::Startup
    ));
    let started = format!("{starting}\n[2026-11-17 09:57:37] System startup time: 36.21 seconds");
    assert!(client_ready(
        running,
        prefix,
        true,
        &logs(&started),
        ClientWait::Startup
    ));
}

#[test]
fn a_download_goes_on_as_soon_as_the_client_is_logged_on() {
    // Steam starts a queued download at "Logged On"; waiting for the
    // rest of start-up kept the panel on "Signing in to Steam".
    let prefix = Path::new("/c/games/steam-883710/prefix");
    let running =
        "/wine /c/games/steam-883710/prefix/drive_c/Program Files (x86)/Steam/steam.exe -silent";
    let logged = "[2026-11-17 09:57:30] [Logged On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : processing complete";
    let logs = |connection| ClientLogs {
        bootstrap: "",
        connection,
        console: "",
    };
    assert!(client_ready(
        running,
        prefix,
        true,
        &logs(logged),
        ClientWait::LoggedOn
    ));
    assert!(!client_ready(
        running,
        prefix,
        true,
        &logs(""),
        ClientWait::LoggedOn
    ));
    assert!(!client_ready(
        running,
        prefix,
        false,
        &logs(logged),
        ClientWait::LoggedOn
    ));
}

#[test]
fn only_new_log_lines_count_after_a_fresh_start() {
    let root = std::env::temp_dir().join(format!("orbit-cs-log-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(root.join("logs")).unwrap();
    let log = root.join("logs/connection_log.txt");
    fs::write(&log, "[Logged On, 4, 7] [U:1:280673132] old session\n").unwrap();
    let since = log_len(&root, "connection_log.txt");
    assert!(!steam_account::connection_logged_on(&read_log_from(
        &root,
        "connection_log.txt",
        since
    )));
    fs::write(
        &log,
        format!(
            "{}[Logged On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : processing complete\n",
            fs::read_to_string(&log).unwrap()
        ),
    )
    .unwrap();
    assert!(steam_account::connection_logged_on(&read_log_from(
        &root,
        "connection_log.txt",
        since
    )));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_rotated_log_is_read_from_its_start() {
    let root = std::env::temp_dir().join(format!("orbit-cs-rot-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(root.join("logs")).unwrap();
    let log = root.join("logs/console_log.txt");
    fs::write(&log, "x".repeat(4096)).unwrap();
    let since = log_len(&root, "console_log.txt");
    fs::write(&log, "System startup time: 30.00 seconds\n").unwrap();
    assert!(startup_finished(&read_log_from(
        &root,
        "console_log.txt",
        since
    )));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_server_socket_is_named_after_the_prefix_device_and_inode() {
    use std::os::unix::fs::MetadataExt;
    let root = std::env::temp_dir().join(format!("orbit-cs-sock-{}", uuid::Uuid::new_v4()));
    let prefix = root.join("prefix");
    fs::create_dir_all(&prefix).unwrap();
    let meta = fs::metadata(&prefix).unwrap();
    let socket = server_socket_in(&root, &prefix).unwrap();
    assert_eq!(
        socket,
        root.join(format!("server-{:x}-{:x}", meta.dev(), meta.ino()))
            .join("socket")
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn orphans_are_matched_by_this_exact_prefix_only() {
    let prefix = Path::new("/c/games/steam-883710/prefix");
    let listing = "  31086 C:\\Program Files (x86)\\Steam\\steam.exe steam://run/883710// WINEPREFIX=/c/games/steam-883710/prefix WINESERVER=/w/bin/wineserver\n  31087 C:\\windows\\system32\\services.exe WINEPREFIX=/c/games/steam-883710/prefix\n  40000 C:\\steam.exe WINEPREFIX=/c/games/steam-883710/prefix-old\n  40001 C:\\steam.exe WINEPREFIX=/c/games/steam-550/prefix\n  40002 /bin/zsh\n";
    assert_eq!(orphan_pids(listing, prefix), vec![31086, 31087]);
}

#[test]
fn only_valves_client_in_this_prefix_counts_as_running() {
    // Regression: quitting Orbit ran `steam.exe -shutdown` with no client
    // up, which started one and left it behind.
    let prefix = Path::new("/Orbit/steam-windows/prefix");
    let helper =
        "C:\\Steam\\bin\\cef\\steamwebhelper.exe -lang=en WINEPREFIX=/Orbit/steam-windows/prefix";
    let other = "/Orbit/containers/games/steam-550/prefix/drive_c/Steam/steam.exe -silent";
    assert!(!steam_running(helper, prefix));
    assert!(!steam_running(other, prefix));
    let client = "/Orbit/steam-windows/prefix/drive_c/Program Files (x86)/Steam/steam.exe";
    assert!(steam_running(client, prefix));
}

#[test]
fn a_saved_sign_in_goes_straight_to_valves_silent_client() {
    // Regression: Play tried the agent first on every launch. It cannot
    // open a steamclient pipe, so each Play lost about 68 seconds.
    assert_eq!(session_launch(true, false), SessionLaunch::Silent);
    assert_eq!(session_launch(true, true), SessionLaunch::Agent);
    assert_eq!(session_launch(false, false), SessionLaunch::SignInAgain);
    assert_eq!(session_launch(false, true), SessionLaunch::SignInAgain);
}

#[test]
fn a_refused_saved_login_is_reported_instead_of_waited_on() {
    let refused = "[2026-11-16 21:44:08] [Logging On, 4, 7] [U:1:0] RecvMsgClientLogOnResponse() : [I:0:0] 'Invalid Password'\n[2026-11-16 21:44:08] [Logged Off, 0, 0] [U:1:0] Sending SteamServerConnectFailure_t Invalid Password Do not reconnect";
    assert!(logon_refused_in(refused, ""));
    let denied = "[2026-11-24 18:48:13] [Logging On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : [I:0:0] 'Access Denied'";
    assert!(logon_refused_in(denied, ""));
    assert!(logon_refused_in(
        "",
        "[2026-11-24 18:48:13] LogonFailure Access Denied"
    ));
    assert!(!logon_refused_in(
        "",
        "[2026-11-24 18:49:20] LogonFailure No Connection"
    ));
    let ok = "[2026-11-16 19:33:02] [Logging On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : [U:1:280673132] 'OK'";
    assert!(!logon_refused_in(ok, ""));
    assert!(!logon_refused_in(
        "[Connecting, 0, 11] [U:1:0] Client thinks it can connect via: UDP - yes",
        ""
    ));
}

#[test]
fn log_tracker_keeps_reading_refusals_after_steam_truncates_connection_log() {
    // Regression: Steam truncates `connection_log.txt` on launch and then grows
    // it past the previous file length; a raw byte offset skipped right past
    // the `Access Denied` lines written near the start of the new log.
    let root = std::env::temp_dir().join(format!("orbit-log-track-{}", uuid::Uuid::new_v4()));
    let logs = root.join("logs");
    fs::create_dir_all(&logs).unwrap();
    let conn = logs.join("connection_log.txt");
    fs::write(&conn, "x".repeat(7_000)).unwrap();
    let mut tracker = LogTracker::from_end(&root, "connection_log.txt");

    // Steam truncates on startup, then flushes past 7_000 bytes with refusal early on.
    let mut new_log = "prefix\n".repeat(400);
    new_log.push_str(
        "[2026-11-24 18:48:13] [Logging On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : [I:0:0] 'Access Denied'\n",
    );
    fs::write(&conn, &new_log).unwrap();
    let first = tracker.read(&root, "connection_log.txt");
    assert!(logon_refused_in(&first, ""));

    // Even if the log later outgrows 7_000 bytes, offset stays pinned at 0.
    let grown = format!("{new_log}{}", "ping\n".repeat(1_000));
    assert!(grown.len() > 7_000);
    fs::write(&conn, &grown).unwrap();
    assert!(logon_refused_in(
        &tracker.read(&root, "connection_log.txt"),
        ""
    ));

    prepare_fresh_logs(&root);
    assert!(!conn.exists());
    assert!(logs.join("connection_log.previous.txt").is_file());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn logon_refusal_invalidates_session_before_stopping_container() {
    let root = std::env::temp_dir().join(format!("orbit-refusal-{}", uuid::Uuid::new_v4()));
    let session_dir = root.join("session");
    let steam_prefix = root.join("steam-windows/prefix");
    let game_prefix = root.join("games/steam-1593500/prefix");
    let sync_prefix = root.join("steam-sync/prefix");

    crate::modules::clients::adapters::steam::native::session::store_refresh(
        &session_dir,
        "orbit_user",
        "76561198000000000",
        "eyJhbGciOiJFZERTQSIsInR5cCI6IkpXVCJ9.eyJhdWQiOlsiY2xpZW50Il0sInN1YiI6Ijc2NTYxMTk4MDAwMDAwMDAwIiwiZXhwIjoyMDAwMDAwMDAwfQ.sig",
    )
    .unwrap();
    for prefix in [&steam_prefix, &game_prefix, &sync_prefix] {
        fs::create_dir_all(prefix.join("drive_c/users/crossover/AppData/Local/Steam")).unwrap();
        fs::write(
            prefix.join("drive_c/users/crossover/AppData/Local/Steam/local.vdf"),
            "token-blob",
        )
        .unwrap();
        crate::modules::clients::adapters::steam::native::session::apply_to_prefix(
            prefix,
            &session_dir,
        )
        .unwrap();
    }

    let mut cleared_before_stop = false;
    let err = handle_logon_refusal(
        &session_dir,
        &[&steam_prefix, &game_prefix, &sync_prefix],
        || {
            cleared_before_stop = !session_dir.join("native-session.json").exists()
                && !steam_prefix
                    .join("drive_c/users/crossover/AppData/Local/Steam/local.vdf")
                    .exists()
                && !sync_prefix
                    .join("drive_c/users/crossover/AppData/Local/Steam/local.vdf")
                    .exists();
        },
    )
    .unwrap_err();

    assert!(
        cleared_before_stop,
        "session and prefix tokens must be invalidated before stopping Wine so an interrupted stop cannot leave a rejected session Authorized"
    );
    assert_eq!(err, SIGN_IN_AGAIN);
    assert!(!crate::modules::clients::adapters::steam::native::session::has_saved(&session_dir));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn login_stage_detail_tracks_steam_startup_phases() {
    assert_eq!(
        login_stage_detail("", "", ClientWait::Startup),
        "Starting Steam for this game"
    );
    assert_eq!(
        login_stage_detail(
            "Connectivity test: result=Connected",
            "",
            ClientWait::Startup
        ),
        "Connecting to Steam"
    );
    assert_eq!(
        login_stage_detail(
            "",
            "[ None ] SetLoginState: WaitingForNetwork - OK",
            ClientWait::Startup
        ),
        "Connecting to Steam"
    );
    assert_eq!(
        login_stage_detail(
            "[Logging On, 4, 7] [U:1:280673132] Using JWT 123",
            "[ WaitingForNetwork ] Initiating LogOn",
            ClientWait::Startup
        ),
        "Signing in to Steam"
    );
    assert_eq!(
        login_stage_detail(
            "[Logged On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : processing complete",
            "",
            ClientWait::Startup
        ),
        "Preparing Steam for launch"
    );
}

#[test]
fn tray_already_hidden_reads_user_reg() {
    let root = std::env::temp_dir().join(format!("orbit-tray-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&root).unwrap();
    assert!(!tray_already_hidden(&root));
    fs::write(
        root.join("user.reg"),
        "[Software\\\\Wine\\\\Explorer] 123\n\"ShowSystray\"=dword:00000001\n",
    )
    .unwrap();
    assert!(!tray_already_hidden(&root));
    fs::write(
        root.join("user.reg"),
        "[Software\\\\Wine\\\\Explorer] 123\n\"ShowSystray\"=dword:00000000\n",
    )
    .unwrap();
    assert!(tray_already_hidden(&root));
    let _ = fs::remove_dir_all(root);
}
