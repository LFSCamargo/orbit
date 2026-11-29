//! Starting, readying and stopping a game container's Steam client.
use super::*;

/// Valve's silent client logs on with the saved token. The agent costs about a
/// minute before it gives up, so it only runs when explicitly enabled.
pub(crate) fn session_launch(saved_refresh_token: bool, agent_enabled: bool) -> SessionLaunch {
    match (saved_refresh_token, agent_enabled) {
        (false, _) => SessionLaunch::SignInAgain,
        (true, true) => SessionLaunch::Agent,
        (true, false) => SessionLaunch::Silent,
    }
}

pub(crate) fn login_present(prefix: &Path) -> bool {
    steam_exe_in(prefix)
        .parent()
        .is_some_and(|root| root.join("config/loginusers.vdf").is_file())
}

/// Starts the container's silent Steam client while reporting sub-stage progress
/// (`"login|<detail>"`) so the launch overlay stays informative through boot.
pub fn ensure_running_with(
    host: &SteamHost,
    app_id: &str,
    config: crate::modules::launching::adapters::steam::play_config::PlayConfig,
    cancel: &AtomicBool,
    wait: ClientWait,
    progress: &mut impl FnMut(&str),
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Launch cancelled".into());
    }
    let mut reporter = StageReporter::new(progress);
    let session_dir = crate::modules::auth::adapters::steam::account::session_dir(
        &crate::utils::paths::app_data_dir(),
    );
    // Settings may have signed in without Orbit storing the token yet (or with
    // a newer login than the stored one). Store it now instead of failing.
    if let Err(err) = crate::modules::auth::adapters::steam::sign_in::capture_client_session() {
        eprintln!("Saved Steam sign-in could not be read: {err}");
    }
    let saved =
        crate::modules::clients::adapters::steam::native::session::agent_credentials(&session_dir);
    let launch = session_launch(
        saved.is_some(),
        crate::modules::clients::adapters::steam::native::agent::agent_enabled(),
    );
    let Some(credentials) = saved.filter(|_| launch != SessionLaunch::SignInAgain) else {
        return Err(SHARE_SIGN_IN.into());
    };
    // One Orbit Steam at a time: another game's resident client goes first.
    crate::modules::clients::adapters::steam::windows::resident::stop_all_except(Some(
        &host.prefix,
    ));
    if !crate::modules::clients::adapters::steam::native::client_provision::is_client_complete(
        &host.prefix,
    ) {
        crate::modules::clients::adapters::steam::native::client_provision::provision_container(
            &crate::modules::compatibility::adapters::wine::root(),
            &host.prefix,
        )?;
    }
    crate::modules::clients::adapters::steam::native::session::apply_to_prefix(
        &host.prefix,
        &session_dir,
    )?;
    if launch == SessionLaunch::Agent
        && start_agent(host, &credentials, cancel)? == AgentOutcome::Ready
    {
        return Ok(());
    }
    if crate::modules::clients::adapters::steam::native::agent_host::installed(&host.prefix) {
        // An earlier Play left the agent as this container's steam.exe.
        crate::modules::clients::adapters::steam::native::agent_host::restore_valve_client(
            &host.prefix,
        );
    }
    // Unless this client is already logged on, wrap the token with this
    // container's Wine: a ConnectCache copied from steam-windows only unwraps
    // under the Wine build that wrote it.
    let root = steam_exe_in(&host.prefix)
        .parent()
        .map(Path::to_path_buf)
        .ok_or(NO_CLIENT)?;
    if !ready(&host.prefix, &root, LogMarks::default(), wait) {
        reporter.update("Injecting the saved Steam login");
        crate::modules::clients::adapters::steam::native::agent_host::seed_saved_login_with_cancel(
            &host.wine,
            &host.prefix,
            &credentials,
            cancel,
        )?;
        // Steam reads these at start and rewrites them on exit, so only now.
        if let Err(err) = crate::modules::launching::adapters::steam::play_config::apply(
            &root,
            &credentials.steam_id,
            app_id,
            config,
        ) {
            eprintln!("Steam play options were not applied: {err}");
        }
    }
    start_silent_client(host, cancel, wait, &mut reporter)
}

pub(crate) fn start_agent(
    host: &SteamHost,
    credentials: &crate::modules::clients::adapters::steam::native::session::AgentCredentials,
    cancel: &AtomicBool,
) -> Result<AgentOutcome, String> {
    match crate::modules::clients::adapters::steam::native::agent_host::ensure_running(
        &host.wine,
        &host.prefix,
        credentials,
        cancel,
    ) {
        Ok(()) => Ok(AgentOutcome::Ready),
        Err(err) if err == "Launch cancelled" => Err(err),
        Err(err) => {
            crate::modules::clients::adapters::steam::native::agent_host::request_stop(
                &host.prefix,
            );
            stop_steam_runtime(&host.wine, &host.prefix);
            if crate::modules::clients::adapters::steam::native::agent_host::restore_valve_client(
                &host.prefix,
            ) && login_present(&host.prefix)
            {
                Ok(AgentOutcome::UseSilentClient)
            } else {
                Err(err)
            }
        }
    }
}

pub(crate) fn start_silent_client<F: FnMut(&str)>(
    host: &SteamHost,
    cancel: &AtomicBool,
    wait: ClientWait,
    reporter: &mut StageReporter<'_, F>,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Launch cancelled".into());
    }
    let steam = steam_exe_in(&host.prefix);
    let root = steam
        .parent()
        .ok_or("This game's Windows environment has no Steam folder")?
        .to_path_buf();
    restore_steam_exe(&root);
    if !steam.is_file()
        || crate::modules::clients::adapters::steam::native::agent_host::installed(&host.prefix)
    {
        return Err(NO_CLIENT.into());
    }
    let loginusers = root.join("config/loginusers.vdf");
    if !loginusers.is_file() {
        return Err("Sign in with Steam before playing this game".into());
    }
    steam_account::enable_saved_login(&loginusers);
    write_updater_lock(&root)?;
    if let Some(account) = saved_account_name(&loginusers) {
        enable_auto_login(host, &account, cancel)?;
    }
    repair_library_folders(&root, &orbit_libraries(&host.prefix));
    if ready(&host.prefix, &root, LogMarks::default(), wait) {
        return Ok(());
    }
    // Not ready means not usable: a client stuck on a refused login, or one
    // left without a server by a crashed session. No game runs yet, so stop
    // this container's leftovers and start one client with the current login.
    if steam_running(&process_commands(), &host.prefix) {
        force_stop(host);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Launch cancelled".into());
    }
    if !tray_already_hidden(&host.prefix) {
        hide_tray(host, cancel);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Launch cancelled".into());
    }
    // Archive any previous log before spawning so a fresh launch starts at offset 0
    // and cannot skip lines if Steam truncates then outgrows the prior file size.
    prepare_fresh_logs(&root);
    let mut since = LogMarks::default();
    let ui_mark = log_len(&root, "steamui_login.txt");
    reporter.update("Starting Steam for this game");
    {
        if let Err(err) = std::fs::remove_file(root.join("steam.pid")) {
            if err.kind() != std::io::ErrorKind::NotFound {
                eprintln!("Previous Steam pid file could not be removed: {err}");
            }
        }
        // The browser helper is only needed to place a sign-in window. A
        // silent client can log on without it.
        if crate::modules::clients::adapters::steam::windows::browser::helper_dir(&root).is_some() {
            crate::modules::clients::adapters::steam::windows::browser::prepare(&steam)
                .map_err(|err| format!("{err:#}"))?;
        }
        let mut command = hidden_steam_command(&host.wine, &host.prefix);
        command
            .args(crate::modules::launching::adapters::steam::play::silent_client_args(&steam))
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = command
            .spawn()
            .map_err(|_| "Windows Steam could not be started for this game".to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    let deadline = Instant::now() + READY_TIMEOUT;
    while Instant::now() < deadline {
        if cancel.load(Ordering::Relaxed) {
            force_stop(host);
            return Err("Launch cancelled".into());
        }
        since.track(&root);
        let connection = read_log_from(&root, "connection_log.txt", since.connection);
        let console = read_log_from(&root, "console_log.txt", since.console);
        let steamui_login = read_log_from(&root, "steamui_login.txt", ui_mark);
        if client_ready(
            &process_commands(),
            &host.prefix,
            server_alive(&host.prefix),
            &ClientLogs {
                bootstrap: &read_log(&root, "bootstrap_log.txt"),
                connection: &connection,
                console: &console,
            },
            wait,
        ) {
            return Ok(());
        }
        if logon_refused_in(&connection, &console) {
            // Invalidate persisted tokens BEFORE stopping Wine so an interrupted
            // teardown can never leave Orbit reporting a refused login as Authorized.
            let session_dir = crate::modules::auth::adapters::steam::account::session_dir(
                &crate::utils::paths::app_data_dir(),
            );
            let steam_prefix = crate::modules::clients::adapters::steam::windows::steam_prefix();
            let sync_prefix =
                crate::modules::library::adapters::steam::catalog::background_sync::sync_prefix(
                    &crate::modules::compatibility::adapters::wine::root(),
                );
            return handle_logon_refusal(
                &session_dir,
                &[&steam_prefix, &host.prefix, &sync_prefix],
                || force_stop(host),
            );
        }
        reporter.update(login_stage_detail(&connection, &steamui_login, wait));
        std::thread::sleep(Duration::from_millis(250));
    }
    shutdown(host);
    if bootstrap_busy(&read_log(&root, "bootstrap_log.txt")) {
        Err("Steam is still updating for this game. Press Play again in a moment".into())
    } else {
        Err("Steam did not sign in for this game. Sign in again from Settings → Steam".into())
    }
}

/// Clears rejected session state across `session_dir` and `prefixes` first,
/// then stops the container runtime.
pub(crate) fn clear_refused_session(session_dir: &Path, prefixes: &[&Path], stop: impl FnOnce()) {
    if let Err(err) =
        crate::modules::clients::adapters::steam::native::session::invalidate_client_session(
            session_dir,
            prefixes,
        )
    {
        eprintln!("Rejected Steam session could not be cleared: {err}");
    }
    stop();
}

/// Immediately clears rejected session files across `session_dir` and Wine
/// prefixes before running `stop`, then returns the re-authentication message.
pub(crate) fn handle_logon_refusal(
    session_dir: &Path,
    prefixes: &[&Path],
    stop: impl FnOnce(),
) -> Result<(), String> {
    clear_refused_session(session_dir, prefixes, stop);
    Err(SIGN_IN_AGAIN.into())
}

/// Pure sub-stage label derived from the container client's active logs.
pub(crate) fn login_stage_detail(
    connection: &str,
    steamui_login: &str,
    wait: ClientWait,
) -> &'static str {
    if wait == ClientWait::Startup && steam_account::connection_logged_on(connection) {
        return "Preparing Steam for launch";
    }
    if connection.contains("[Logging On")
        || connection.contains("Using JWT")
        || connection.contains("LogOn()")
    {
        return "Signing in to Steam";
    }
    if connection.contains("Connectivity test")
        || connection.contains("PingWebSocketCM")
        || steamui_login.contains("WaitingForNetwork")
        || steamui_login.contains("Starting login")
    {
        return "Connecting to Steam";
    }
    "Starting Steam for this game"
}

/// Stops the container's Wine runtime immediately without waiting 8s for
/// `steam.exe -shutdown` (used on cancelled launches or refused credentials).
pub(crate) fn force_stop(host: &SteamHost) {
    if crate::modules::clients::adapters::steam::native::agent_host::installed(&host.prefix) {
        crate::modules::clients::adapters::steam::native::agent_host::request_stop(&host.prefix);
    }
    stop_steam_runtime(&host.wine, &host.prefix);
    crate::modules::clients::adapters::steam::windows::resident::stop_prefix(&host.prefix);
}

/// Ask the container's Steam to exit, then stop everything left in the prefix.
pub fn shutdown(host: &SteamHost) {
    if crate::modules::clients::adapters::steam::native::agent_host::installed(&host.prefix) {
        // The agent is not Valve's steam.exe; it watches for a stop file.
        force_stop(host);
        return;
    }
    let steam = steam_exe_in(&host.prefix);
    if steam.is_file() && host.wine.is_file() {
        let mut command = hidden_steam_command(&host.wine, &host.prefix);
        command
            .args(shutdown_argv(&steam))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = steam.parent() {
            command.current_dir(dir);
        }
        let cancel = AtomicBool::new(false);
        if let Ok(mut child) = command.spawn() {
            let _ = crate::modules::compatibility::adapters::wine::process::wait_bounded(
                &mut child,
                Duration::from_secs(8),
                &cancel,
            );
        }
    }
    stop_steam_runtime(&host.wine, &host.prefix);
    crate::modules::clients::adapters::steam::windows::resident::stop_prefix(&host.prefix);
}
