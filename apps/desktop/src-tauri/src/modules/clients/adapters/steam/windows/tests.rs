use super::*;
use crate::modules::auth::adapters::steam::account::*;
use crate::modules::auth::adapters::steam::sign_in::*;
use crate::modules::library::adapters::steam::windows_library::*;

#[test]
fn helper_steams_never_see_controllers() {
    // Regression: the library-sync Steam's Steam Input took the
    // controller and its Guide button opened Big Picture.
    let sync = PathBuf::from("/Orbit/runtimes/containers/steam-sync/prefix");
    let game = PathBuf::from("/Orbit/runtimes/containers/games/steam-1/prefix");
    assert!(is_helper_prefix(&sync, std::slice::from_ref(&sync)));
    assert!(!is_helper_prefix(&game, &[sync]));
    let env = |command: &Command, key: &str| {
        command
            .get_envs()
            .find(|(name, _)| *name == key)
            .and_then(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
    };
    let wine = Path::new("/opt/wine/bin/wine");
    let helper = steam_runtime_command(wine, &helper_prefixes()[1]);
    assert_eq!(
        env(&helper, "WINEDLLOVERRIDES").as_deref(),
        Some(runtimes::controllers::NO_CONTROLLERS_DLL)
    );
    assert_eq!(env(&helper, runtimes::controllers::CONFIG_VAR), None);
    let player = steam_runtime_command(wine, &game);
    assert_eq!(env(&player, "WINEDLLOVERRIDES"), None);
    assert!(env(&player, runtimes::controllers::CONFIG_VAR).is_some());
}

#[test]
fn steam_runtime_command_exposes_bundled_gstreamer_paths_only_when_present() {
    let temp = std::env::temp_dir().join(format!("orbit-steam-gst-{}", uuid::Uuid::new_v4()));
    let bin = temp.join("Contents/MacOS");
    let gst_ver = temp.join("Contents/lib/GStreamer.framework/Versions/1.0");
    let plugins = gst_ver.join("lib/gstreamer-1.0");
    let scanner_dir = gst_ver.join("libexec/gstreamer-1.0");
    let scanner = scanner_dir.join("gst-plugin-scanner");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&plugins).unwrap();
    std::fs::create_dir_all(&scanner_dir).unwrap();
    let wine = bin.join("wine");
    std::fs::write(&wine, b"").unwrap();
    std::fs::write(&scanner, b"").unwrap();

    let env = |command: &Command, key: &str| {
        command
            .get_envs()
            .find(|(name, _)| *name == key)
            .and_then(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
    };
    let game = PathBuf::from("/Orbit/runtimes/containers/games/steam-3764200/prefix");
    let command = steam_runtime_command(&wine, &game);
    assert_eq!(
        env(&command, "GST_PLUGIN_SYSTEM_PATH_1_0").as_deref(),
        Some(plugins.to_string_lossy().as_ref())
    );
    assert_eq!(
        env(&command, "GST_PLUGIN_SCANNER_1_0").as_deref(),
        Some(scanner.to_string_lossy().as_ref())
    );

    let without_gst = steam_runtime_command(Path::new("/opt/wine/bin/wine"), &game);
    assert_eq!(env(&without_gst, "GST_PLUGIN_SYSTEM_PATH_1_0"), None);
    assert_eq!(env(&without_gst, "GST_PLUGIN_SCANNER_1_0"), None);
    std::fs::remove_dir_all(temp).unwrap();
}

#[test]
fn a_saved_session_restores_a_missing_account() {
    let name = || Some("orbit_user".to_string());
    assert_eq!(account_to_restore(None, true, name()), name());
    assert_eq!(account_to_restore(name(), true, Some("other".into())), None);
    assert_eq!(account_to_restore(None, false, name()), None);
    assert_eq!(account_to_restore(None, true, None), None);
}

#[test]
#[ignore = "fetches the real owned library with the saved web session"]
fn live_owned_games_come_from_the_web_session() {
    let support = steam_support_dir().unwrap();
    let account = read_support_account().unwrap();
    let local = read_owned_ids(&support, &account.steam_id).unwrap();
    let wine = steam_wine_binary().unwrap();
    let token = crate::modules::auth::adapters::steam::web_session::web_token(
        &wine,
        &steam_prefix(),
        &account.steam_id,
    );
    eprintln!("local ids {} web token {}", local.len(), token.is_ok());
    let owned =
        crate::modules::auth::adapters::steam::qr::fetch_owned_games(token.unwrap().expose())
            .unwrap();
    eprintln!("owned games {}", owned.len());
}

#[test]
#[ignore = "refreshes the real owned library"]
fn live_refresh_saves_the_whole_owned_library() {
    let repo = GameRepository::open(&crate::utils::paths::database_path()).unwrap();
    eprintln!("before {}", stored_entries(&repo).unwrap().len());
    let signed_in = status(&repo).unwrap().signed_in;
    refresh_owned_ids(&repo).unwrap();
    let entries = stored_entries(&repo).unwrap();
    let paths = preferences(&repo).unwrap().additional_library_paths;
    let installed = installed_app_ids(&entries, &paths);
    eprintln!(
        "signed in {signed_in}, owned {}, installed {:?}",
        entries.len(),
        installed
    );
    assert!(signed_in && entries.len() > 3);
    assert!(installed.contains("1593500"), "God of War is on disk");
    let scanned = crate::modules::library::structs::adapters::SteamWindowsImporter::new()
        .with_library_paths(paths)
        .with_owned(
            entries
                .into_iter()
                .map(|entry| (entry.app_id, entry.title))
                .collect(),
            wine_steam_root(),
        )
        .imported_games()
        .unwrap();
    let titles: Vec<_> = scanned.iter().map(|game| game.title.as_str()).collect();
    eprintln!("scan imports {titles:?}");
    assert!(titles.contains(&"God of War"));
}

#[test]
#[ignore = "reads the real Settings sign-in and runs Wine"]
fn live_settings_sign_in_becomes_a_container_session() {
    assert!(capture_client_session().unwrap());
    let saved = crate::modules::clients::adapters::steam::native::session::agent_credentials(
        &session_dir(&app_data_dir()),
    )
    .unwrap();
    assert!(orbit_steam::is_client_token(
        &saved.refresh_token,
        &saved.steam_id
    ));
}

#[test]
#[ignore = "logs a real game container on with the saved Settings sign-in"]
fn live_container_logs_on_with_the_settings_sign_in() {
    let app_id = std::env::var("ORBIT_LIVE_APP_ID").unwrap_or_else(|_| "883710".into());
    let host = crate::modules::clients::adapters::steam::windows::container::SteamHost {
        wine: steam_wine_binary().unwrap(),
        prefix: runtimes::root().join(format!("containers/games/steam-{app_id}/prefix")),
    };
    let result = crate::modules::clients::adapters::steam::windows::container::ensure_running_with(
        &host,
        &app_id,
        crate::modules::launching::adapters::steam::play_config::PlayConfig {
            steam_input: true,
            overlay: false,
        },
        &AtomicBool::new(false),
        crate::modules::clients::adapters::steam::windows::container::ClientWait::Startup,
        &mut |_| {},
    );
    crate::modules::clients::adapters::steam::windows::container::shutdown(&host);
    result.unwrap();
}

#[test]
fn steam_input_and_the_overlay_default_off_and_a_saved_choice_is_kept() {
    let older: SteamWindowsPreferences = serde_json::from_value(serde_json::json!({
        "offlineMode": true,
        "verifyFiles": true,
        "additionalLibraryPaths": ["/Games/steamapps/common"]
    }))
    .unwrap();
    // Regression: Steam Input on by default stuttered controller play in
    // Wine containers while keyboard and mouse played smoothly.
    assert!(!older.steam_input);
    assert!(!older.steam_overlay);
    let defaults = SteamWindowsPreferences::default();
    assert!(!defaults.steam_input && !defaults.steam_overlay);
    let chosen: SteamWindowsPreferences = serde_json::from_value(serde_json::json!({
        "offlineMode": false,
        "verifyFiles": true,
        "steamInput": true
    }))
    .unwrap();
    assert!(chosen.steam_input, "a game that needs Steam Input keeps it");
}

#[test]
fn offline_mode_persists_without_a_password() {
    let path = std::env::temp_dir().join(format!("orbit-steam-prefs-{}", uuid::Uuid::new_v4()));
    let repo = crate::database::GameRepository::open(&path).unwrap();
    assert!(!preferences(&repo).unwrap().offline_mode);
    let saved = set_preferences(
        &repo,
        SteamWindowsPreferences {
            offline_mode: true,
            verify_files: false,
            additional_library_paths: Vec::new(),
            ..SteamWindowsPreferences::default()
        },
    )
    .unwrap();
    assert!(saved.offline_mode);
    assert!(!saved.verify_files);
    let again = preferences(&repo).unwrap();
    assert!(again.offline_mode);
    assert!(!again.verify_files);
    // Settings saved while the GameHub play engine existed keep every
    // other preference, and the retired key is dropped on the next save.
    repo.set_setting(
        crate::modules::settings::use_cases::steam::PREFERENCES.key,
        &serde_json::json!({
            "offlineMode": true,
            "verifyFiles": false,
            "playEngine": "gamehub"
        }),
    )
    .unwrap();
    let legacy = preferences(&repo).unwrap();
    assert!(legacy.offline_mode);
    assert!(!legacy.verify_files);
    set_preferences(&repo, legacy).unwrap();
    let rewritten = repo
        .get_setting(crate::modules::settings::use_cases::steam::PREFERENCES.key)
        .unwrap()
        .unwrap();
    assert!(rewritten.get("playEngine").is_none());
    let stored = repo
        .get_setting(crate::modules::settings::use_cases::steam::PREFERENCES.key)
        .unwrap()
        .unwrap()
        .to_string();
    assert!(!stored.to_ascii_lowercase().contains("password"));
    drop(repo);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_prefix_without_kernel32_is_not_ready() {
    let root = std::env::temp_dir().join(format!("orbit-prefix-ready-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(root.join("drive_c/windows/system32")).unwrap();
    fs::write(root.join("system.reg"), b"reg").unwrap();
    assert!(!prefix_ready(&root));
    fs::write(root.join("drive_c/windows/system32/kernel32.dll"), b"dll").unwrap();
    assert!(prefix_ready(&root));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_prefix_with_steam_is_kept_even_without_kernel32() {
    let root = std::env::temp_dir().join(format!("orbit-keep-steam-{}", uuid::Uuid::new_v4()));
    let steam = wine_steam_root_in(&root);
    fs::create_dir_all(&steam).unwrap();
    fs::write(steam.join("steam.exe"), b"MZ").unwrap();
    assert!(prefix_has_steam(&root));
    assert!(!should_reset_prefix(&root));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_prefix_with_a_saved_login_is_kept() {
    let root = std::env::temp_dir().join(format!("orbit-keep-login-{}", uuid::Uuid::new_v4()));
    let config = wine_steam_root_in(&root).join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("loginusers.vdf"), b"\"users\"\n{\n}\n").unwrap();
    assert!(prefix_has_steam(&root));
    assert!(!should_reset_prefix(&root));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_incomplete_prefix_without_steam_can_be_reset() {
    let root = std::env::temp_dir().join(format!("orbit-reset-prefix-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(root.join("drive_c")).unwrap();
    fs::write(root.join("user.reg"), b"reg").unwrap();
    assert!(!prefix_has_steam(&root));
    assert!(should_reset_prefix(&root));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn shutdown_asks_official_steam_to_exit() {
    let argv = shutdown_argv(Path::new("/Steam/steam.exe"));
    assert_eq!(argv[0], "/Steam/steam.exe");
    assert_eq!(argv[1], "-shutdown");
    assert!(!argv.iter().any(|arg| arg.contains("password")));
    assert!(!argv.iter().any(|arg| arg.contains("SteamAgent")));
}

#[test]
fn client_is_logged_in_only_while_steam_exe_is_logged_on() {
    let prefix = Path::new("/tmp/orbit-steam-prefix");
    let running = "\
  84643 WINEPREFIX=/tmp/orbit-steam-prefix steam.exe -silent
";
    let logged =
        "[Logged On, 4, 7] [U:1:280673132] RecvMsgClientLogOnResponse() : processing complete\n";
    let connecting = "[Connecting, 0, 7] [U:1:0] Connect() starting connection\n";
    assert!(prefix_client_logged_on(running, prefix, logged));
    assert!(!prefix_client_logged_on(running, prefix, connecting));
    assert!(!prefix_client_logged_on(
        running,
        prefix,
        "[2026-11-15 21:31:57] [Logged Off, 0, 0] [U:1:280673132] scheduling LogOn()\n"
    ));
    assert!(!prefix_client_logged_on(
        "99 /Applications/Steam.app/Contents/MacOS/steam\n",
        prefix,
        logged
    ));
    assert!(!prefix_has_steam_exe("", prefix));
}

#[test]
fn prefix_process_ids_ignore_native_steam_and_pid_one() {
    let prefix = Path::new("/tmp/orbit-steam-prefix");
    let listing = "\
1 /sbin/launchd
  84643 WINEPREFIX=/tmp/orbit-steam-prefix steam.exe -silent
99 /Applications/Steam.app/Contents/MacOS/steam
  92297 WINEPREFIX=/tmp/orbit-steam-prefix steamwebhelper.exe steamid=0
";
    assert_eq!(prefix_process_ids(listing, prefix), vec![84643, 92297]);
    assert!(prefix_process_ids(listing, Path::new("/missing")).is_empty());
}

#[test]
fn cwd_listing_reaps_wine_whose_command_line_omits_the_prefix() {
    let prefix = Path::new("/tmp/orbit-steam-prefix");
    let listing = "\
p1
c/
p92825
c/tmp/orbit-steam-prefix/drive_c/windows/system32
p99
c/Applications/Steam.app
p92826
c/tmp/orbit-steam-prefix-other
";
    assert_eq!(cwd_process_ids(listing, prefix), vec![92825]);
}

#[test]
fn steam_is_already_installed_when_steam_exe_exists() {
    let root = std::env::temp_dir().join(format!("orbit-steam-ready-{}", uuid::Uuid::new_v4()));
    let steam = wine_steam_root_in(&root);
    fs::create_dir_all(&steam).unwrap();
    assert!(!steam_already_installed(&root));
    fs::write(steam.join("steam.exe"), b"MZ").unwrap();
    assert!(steam_already_installed(&root));
    assert!(!steam_client_ready(&root));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn steam_is_not_ready_to_sign_in_until_the_browser_exists() {
    let root = std::env::temp_dir().join(format!("orbit-steam-cef-{}", uuid::Uuid::new_v4()));
    let helper = wine_steam_root_in(&root).join("bin/cef/cef.win64/steamwebhelper.exe");
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    fs::write(steam_exe_in(&root), b"MZ").unwrap();
    assert!(steam_already_installed(&root));
    assert!(!steam_client_ready(&root));
    fs::write(&helper, b"MZcef").unwrap();
    assert!(steam_client_ready(&root));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn win7_browser_helper_counts_as_ready() {
    let root = std::env::temp_dir().join(format!("orbit-steam-win7-{}", uuid::Uuid::new_v4()));
    let helper = wine_steam_root_in(&root).join("bin/cef/cef.win7x64/steamwebhelper.exe");
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    fs::write(steam_exe_in(&root), b"MZ").unwrap();
    assert!(!steam_client_ready(&root));
    fs::write(&helper, b"MZcef").unwrap();
    assert!(steam_client_ready(&root));
    assert_eq!(steam_webhelper_in(&root).as_deref(), Some(helper.as_path()));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn wait_for_file_finds_steam_once_it_exists() {
    let path = std::env::temp_dir().join(format!("orbit-wait-{}.exe", uuid::Uuid::new_v4()));
    let _ = fs::remove_file(&path);
    assert!(!wait_for_file(
        &path,
        Duration::from_millis(20),
        Duration::from_millis(5)
    ));
    fs::write(&path, b"MZ").unwrap();
    assert!(wait_for_file(
        &path,
        Duration::from_millis(20),
        Duration::from_millis(5)
    ));
    let _ = fs::remove_file(&path);
}

#[test]
fn sign_out_deletes_only_the_orbit_steam_folder() {
    let root = std::env::temp_dir().join(format!("orbit-steam-session-{}", uuid::Uuid::new_v4()));
    let session = session_dir(&root);
    let sibling = root.join("artwork-cache");
    fs::create_dir_all(session.join("games")).unwrap();
    fs::write(session.join("games").join("note"), b"session").unwrap();
    fs::create_dir_all(&sibling).unwrap();
    fs::write(sibling.join("keep"), b"keep").unwrap();
    remove_session_dir(&root).unwrap();
    assert!(!session.exists());
    assert_eq!(fs::read_to_string(sibling.join("keep")).unwrap(), "keep");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn qr_sign_in_saves_the_account_and_owned_ids_without_a_token() {
    let repo = crate::database::GameRepository::open_in_memory().unwrap();
    let saved = complete_qr_sign_in(
        &repo,
        "orbit_player",
        &[
            SteamCatalogEntry {
                app_id: "570".into(),
                title: "Dota 2".into(),
                ..SteamCatalogEntry::default()
            },
            SteamCatalogEntry {
                app_id: "nope".into(),
                title: "skip".into(),
                ..SteamCatalogEntry::default()
            },
            SteamCatalogEntry::from_app_id("730").unwrap(),
        ],
    )
    .unwrap();
    assert!(saved.signed_in);
    assert_eq!(saved.account_name.as_deref(), Some("orbit_player"));
    assert_eq!(saved.owned_count, 2);
    let stored = repo
        .get_setting(crate::modules::settings::use_cases::steam::ACCOUNT.key)
        .unwrap()
        .unwrap()
        .to_string()
        + &repo
            .get_setting(crate::modules::settings::use_cases::steam::LIBRARY.key)
            .unwrap()
            .unwrap()
            .to_string();
    assert!(stored.contains("Dota 2"));
    assert!(!stored.to_ascii_lowercase().contains("token"));
    assert!(!stored.to_ascii_lowercase().contains("password"));
}

#[test]
fn library_keeps_saved_titles_and_original_steam_art_urls() {
    let repo = crate::database::GameRepository::open_in_memory().unwrap();
    repo.set_setting(
        crate::modules::settings::use_cases::steam::LIBRARY.key,
        &json!([{
            "appId":"550",
            "title":"Left 4 Dead 2",
            "description":"Co-op horror.",
            "coverUrl":"https://cdn.steamgriddb.com/grid/l4d2.png"
        }]),
    )
    .unwrap();
    let games = library(&repo).unwrap();
    assert_eq!(games[0].title, "Left 4 Dead 2");
    assert_eq!(games[0].description.as_deref(), Some("Co-op horror."));
    assert_eq!(
        games[0].cover_url,
        "https://cdn.steamgriddb.com/grid/l4d2.png"
    );
    assert!(!games[0].title.contains("Steam 550"));
}

#[test]
fn installed_app_ids_include_extra_library_titles_missing_from_the_owned_catalog() {
    let root = std::env::temp_dir().join(format!("orbit-extra-library-{}", uuid::Uuid::new_v4()));
    let apps = root.join("steamapps");
    std::fs::create_dir_all(apps.join("common/Watch_Dogs2")).unwrap();
    std::fs::write(apps.join("common/Watch_Dogs2/WatchDogs2.exe"), b"MZ").unwrap();
    std::fs::write(
        apps.join("appmanifest_447040.acf"),
        r#""appid" "447040" "name" "Watch_Dogs 2" "installdir" "Watch_Dogs2""#,
    )
    .unwrap();
    let paths = vec![apps.join("common").to_string_lossy().into_owned()];
    let ids = installed_app_ids(&[], &paths);
    assert!(ids.contains("447040"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_vdf_stamp_prefers_active_wine_profile_user() {
    let root = std::env::temp_dir().join(format!("orbit-vdf-stamp-{}", uuid::Uuid::new_v4()));
    for name in ["aaa_other", "crossover"] {
        let dir = root
            .join("drive_c/users")
            .join(name)
            .join("AppData/Local/Steam");
        std::fs::create_dir_all(&dir).unwrap();
        let body = if name == "crossover" {
            "active-user-token"
        } else {
            "old"
        };
        std::fs::write(dir.join("local.vdf"), body).unwrap();
    }
    std::fs::write(
        root.join("user.reg"),
        "\"APPDATA\"=\"C:\\\\users\\\\crossover\\\\AppData\\\\Roaming\"\n",
    )
    .unwrap();
    let (len, _) = local_vdf_stamp(&root).unwrap();
    assert_eq!(len, "active-user-token".len() as u64);
    let _ = std::fs::remove_dir_all(root);
}
