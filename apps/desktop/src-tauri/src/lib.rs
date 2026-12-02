mod commands;
mod database;
mod models;
mod modules;
pub mod platform;
mod themes;
mod utils;

use std::sync::Arc;

use parking_lot::Mutex;

use tauri::{Manager, RunEvent};

use database::{GameRepository, MetadataCacheRepository};
use modules::auth::adapters::steam::login as steam_login;
use modules::launching::SessionManager;
use modules::settings::use_cases::general::init_env;
use utils::paths::{database_path, metadata_cache_path};

pub struct AppState {
    pub repo: Arc<GameRepository>,
    pub metadata_cache: Arc<MetadataCacheRepository>,
    pub sessions: Arc<SessionManager>,
    pub steam_login: Mutex<steam_login::SteamLoginSession>,
    pub steam_catalog_job: Arc<std::sync::atomic::AtomicBool>,
    pub steam_library_sync:
        Arc<modules::library::adapters::steam::catalog::background_sync::SteamSyncControl>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_env();
    let db_path = database_path();
    let repo = Arc::new(GameRepository::open(&db_path).expect("Failed to open Orbit database"));
    modules::compatibility::adapters::wine::retired_components::remove_in(
        &modules::compatibility::adapters::wine::root(),
        &repo,
    );
    let metadata_cache = Arc::new(
        MetadataCacheRepository::open(&metadata_cache_path())
            .expect("Failed to open metadata cache database"),
    );
    let sessions = Arc::new(SessionManager::new());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            platform::macos::start_controller_home(app.handle().clone());
            let icon = modules::settings::use_cases::appearance::selected_app_icon(
                &*app.state::<AppState>().repo,
                utils::build_flavor::DEV_MODE,
            );
            platform::macos::show_app_icon(app.handle(), icon.id, false);
            modules::storage::use_cases::locations::restore(&app.state::<AppState>().repo);
            modules::launching::use_cases::fixes::restore(&app.state::<AppState>().repo);
            modules::storage::use_cases::queue::restore(&app.state::<AppState>().repo);
            // A hidden Steam for Mac left from an earlier run holds controllers.
            std::thread::spawn(|| {
                modules::clients::use_cases::release::release_idle("steam-mac", None)
            });
            modules::storage::use_cases::network::start(app.handle().clone());
            Ok(())
        })
        .manage(AppState {
            repo,
            metadata_cache,
            sessions,
            steam_login: Mutex::new(steam_login::SteamLoginSession::new()),
            steam_catalog_job: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            steam_library_sync: Arc::new(
                modules::library::adapters::steam::catalog::background_sync::SteamSyncControl::new(
                ),
            ),
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_icon::get_app_icons,
            commands::app_icon::set_app_icon,
            commands::app_update::app_update_check,
            commands::app_update::app_update_install,
            commands::runtimes::windows_compatibility,
            commands::runtimes::compatibility_catalog,
            commands::runtimes::compatibility_settings,
            commands::runtimes::update_compatibility_settings,
            commands::runtimes::install_windows_compatibility,
            commands::runtimes::orbit_wine_status,
            commands::runtimes::orbit_wine_update,
            commands::runtimes::skip_orbit_wine_update,
            commands::runtimes::orbit_wine_versions,
            commands::runtimes::select_orbit_wine,
            commands::runtimes::install_orbit_wine_version,
            commands::runtimes::install_orbit_wine,
            commands::runtimes::install_component,
            commands::runtimes::component_status,
            commands::runtimes::install_gptk_via_homebrew,
            commands::runtimes::install_local_gptk_package,
            commands::runtimes::register_component_path,
            commands::runtimes::active_components,
            commands::runtimes::set_active_component,
            commands::runtimes::component_views,
            commands::runtimes::set_component_view,
            commands::runtimes::detect_runtimes,
            commands::runtimes::register_wine_runtime,
            commands::runtimes::runtime_diagnostics,
            commands::session::cancel_game_launch,
            commands::library::list_library_entries,
            commands::library::get_library_entry,
            commands::library::update_library_entry,
            commands::library::delete_library_entry,
            commands::library::get_install_sizes,
            commands::games::list_games,
            commands::games::get_game,
            commands::hero::get_hero_lighting,
            commands::glass::get_glass_material,
            commands::games::create_game,
            commands::games::update_game,
            commands::games::toggle_favorite,
            commands::games::set_game_hidden,
            commands::games::delete_game,
            commands::games::clear_library,
            commands::games::get_setting,
            commands::games::set_setting,
            commands::dialog::pick_open_path,
            commands::dialog::reveal_path,
            commands::session::launch_game,
            commands::session::stop_game,
            commands::session::get_active_session,
            commands::window::set_window_fullscreen,
            commands::window::hide_orbit_window,
            commands::window::show_orbit_window,
            commands::window::quit_orbit,
            commands::xbox::cloud::open_xbox_cloud,
            commands::xbox::xcloud::xbox_device_start,
            commands::xbox::xcloud::xbox_device_poll,
            commands::xbox::xcloud::xbox_device_cancel,
            commands::xbox::xcloud::xbox_account_status,
            commands::xbox::xcloud::xbox_sign_out,
            commands::xbox::xcloud::list_accounts,
            commands::xbox::xcloud::xcloud_stream_status,
            commands::xbox::xcloud::xcloud_stream_start,
            commands::xbox::xcloud::xcloud_stream_state,
            commands::xbox::xcloud::xcloud_stream_sdp,
            commands::xbox::xcloud::xcloud_stream_ice,
            commands::xbox::xcloud::xcloud_stream_keepalive,
            commands::xbox::xcloud::xcloud_stream_stop,
            commands::xbox::xcloud::xcloud_stream_playing,
            commands::xbox::xcloud::xcloud_stream_settings,
            commands::xbox::xcloud::set_xcloud_stream_settings,
            commands::xbox::xcloud::list_xcloud_catalog,
            commands::xbox::xcloud::launch_xcloud_game,
            commands::xbox::xcloud::launch_xcloud_library_game,
            commands::xbox::xcloud::save_xcloud_game,
            commands::importers::detect_importers,
            commands::steam::library::open_steam_library,
            commands::steam::library::install_steam_game,
            commands::steam::windows::steam_windows_status,
            commands::steam::windows::steam_windows_preferences,
            commands::steam::windows::set_steam_windows_preferences,
            commands::steam::windows::steam_windows_library,
            commands::steam::windows::begin_steam_windows_password,
            commands::steam::windows::submit_steam_windows_guard,
            commands::steam::windows::open_steam_windows_login,
            commands::steam::windows::place_steam_windows_login,
            commands::steam::windows::poll_steam_windows_login,
            commands::steam::windows::start_steam_windows_qr,
            commands::steam::windows::poll_steam_windows_qr,
            commands::steam::windows::connect_steam_windows,
            commands::steam::windows::install_windows_steam,
            commands::steam::windows::cancel_steam_windows_sign_in,
            commands::steam::windows::disconnect_steam_windows,
            commands::steam::windows::refresh_steam_windows_library,
            commands::steam::windows::retry_steam_catalog_metadata,
            commands::steam::windows::download_steam_windows_game,
            commands::steam::windows::cancel_steam_windows_download,
            commands::steam::downloads::enqueue_steam_download,
            commands::steam::downloads::repair_steam_game,
            commands::steam::downloads::get_download_queue,
            commands::steam::downloads::remove_queued_download,
            commands::steam::downloads::start_queued_download_now,
            commands::steam::downloads::pause_active_download,
            commands::network::get_network_stats,
            commands::steam::windows::steam_controller_support,
            commands::steam::downloads::list_install_locations,
            commands::steam::downloads::add_install_location,
            commands::steam::downloads::remove_install_location,
            commands::steam::uninstall::uninstall_steam_game,
            commands::storage::get_storage_overview,
            commands::compression::get_game_compression,
            commands::compression::set_game_folder_compression,
            commands::compression::get_compression_target,
            commands::storage::remove_component,
            commands::storage::remove_storage_item,
            commands::steam::windows::play_steam_windows_game,
            commands::importers::scan_steam_library,
            commands::importers::scan_astris_folder,
            commands::importers::scan_native_apps,
            commands::importers::scan_steam_installations,
            commands::importers::import_game_path,
            commands::switch_library::scan_switch_library_folder,
            commands::switch_library::scan_switch_library_from_library,
            commands::game_content::get_home_content_inventory,
            commands::themes::list_custom_themes,
            commands::themes::search_theme_artwork,
            commands::themes::fetch_theme_artwork,
            commands::themes::bundled_theme_artwork,
            commands::theme_previews::prepare_theme_previews,
            commands::themes::themes_directory,
            commands::themes::save_custom_theme,
            commands::themes::delete_custom_theme,
            commands::artwork::read_artwork_from_path,
            commands::artwork::fetch_artwork_from_url,
            commands::artwork::cache_artwork_from_url,
            commands::artwork::search_public_artwork,
            commands::artwork::search_game_artwork,
            commands::metadata::enrich_game_metadata,
            commands::metadata::enrich_games_metadata,
            commands::metadata::get_metadata_cache_stats,
            commands::metadata::test_metadata_api_keys,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Orbit")
        .run(|app, event| {
            if matches!(event, RunEvent::Exit) {
                if let Some(state) = app.try_state::<AppState>() {
                    // Only an open sign-in has a client to close; finishing an
                    // idle one started Steam just as Orbit quit.
                    if state.steam_login.lock().is_active() {
                        if let Err(err) = steam_login::close(Some(app), &state.steam_login, false) {
                            eprintln!("Steam sign-in window could not be closed: {err}");
                        }
                    }
                    state.steam_library_sync.cancel();
                    // Nothing of Orbit's keeps running after it quits, except
                    // the Steam a still-running game depends on.
                    let keep = state.sessions.active_host_prefix();
                    modules::clients::use_cases::release::release_idle(
                        "steam-windows",
                        keep.as_deref(),
                    );
                }
            }
        });
}
