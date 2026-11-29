use tauri::{AppHandle, Manager};

use crate::models::Game;
use crate::modules::auth::adapters::xbox::account::{
    self as xbox_auth, XboxAccount, XboxDevicePoll, XboxDeviceStart,
};
use crate::modules::auth::structs::ports::AccountStatus;
use crate::modules::auth::structs::ports::AuthContext;
use crate::modules::launching::adapters::xbox as xcloud_launch;
use crate::modules::library::adapters::xbox::library as xcloud_library;
use crate::modules::settings::use_cases::xbox::{self as xbox_settings, CloudStreamSettings};
use crate::utils::paths::app_data_dir;
use crate::AppState;
use tauri::State;

fn session_dir() -> std::path::PathBuf {
    xbox_auth::session_dir(&app_data_dir())
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|_| "Xbox request stopped".to_string())?
}

/// What the linked account may stream in Orbit's player. The streaming token
/// stays in Rust; only the market and region names leave it.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XcloudStreamStatus {
    market: String,
    region: String,
    regions: Vec<String>,
}

#[tauri::command]
pub async fn xcloud_stream_status() -> Result<XcloudStreamStatus, String> {
    blocking(|| {
        let session =
            crate::modules::streaming::adapters::xcloud::auth::cloud_session(&session_dir())?;
        let region = session
            .default_region()
            .map(|region| region.name.clone())
            .unwrap_or_default();
        Ok(XcloudStreamStatus {
            market: session.market.clone(),
            region,
            regions: session.regions.iter().map(|r| r.name.clone()).collect(),
        })
    })
    .await
}

use crate::modules::streaming::ports::stream_provider::StreamProvider;
use crate::modules::streaming::structs::ports::{IceCandidate, StreamState};

fn xcloud() -> Result<&'static dyn StreamProvider, String> {
    crate::modules::streaming::adapters::get("xcloud")
}

/// Requests a stream for a Store product id in Orbit's player.
#[tauri::command]
pub async fn xcloud_stream_start(product_id: String) -> Result<(), String> {
    blocking(move || xcloud()?.start(&app_data_dir(), &product_id)).await
}

#[tauri::command]
pub async fn xcloud_stream_state() -> Result<StreamState, String> {
    blocking(|| xcloud()?.state(&app_data_dir())).await
}

#[tauri::command]
pub async fn xcloud_stream_sdp(offer: String) -> Result<String, String> {
    blocking(move || xcloud()?.answer(&offer)).await
}

#[tauri::command]
pub async fn xcloud_stream_ice(candidates: Vec<IceCandidate>) -> Result<Vec<IceCandidate>, String> {
    blocking(move || xcloud()?.exchange_ice(&candidates)).await
}

#[tauri::command]
pub async fn xcloud_stream_keepalive() -> Result<bool, String> {
    blocking(|| xcloud()?.keepalive()).await
}

#[tauri::command]
pub async fn xcloud_stream_stop() -> Result<(), String> {
    crate::modules::launching::use_cases::game_activity::set_cloud_streaming(false);
    crate::platform::macos::set_stream_activity(false, false, false);
    blocking(|| {
        xcloud()?.stop();
        Ok(())
    })
    .await
}

/// The player shows the stream (true) or it is paused behind Orbit's menu or
/// ended (false). While it plays, Orbit's background loops stand down and
/// macOS is asked for the activity Cloud settings choose.
#[tauri::command]
pub fn xcloud_stream_playing(state: State<'_, AppState>, playing: bool) {
    crate::modules::launching::use_cases::game_activity::set_cloud_streaming(playing);
    let settings = xbox_settings::cloud_stream_settings(&*state.repo);
    crate::platform::macos::set_stream_activity(
        playing,
        settings.prioritize_stream,
        settings.keep_display_awake,
    );
}

/// Settings → Xbox → Cloud settings.
#[tauri::command]
pub fn xcloud_stream_settings(state: State<'_, AppState>) -> CloudStreamSettings {
    xbox_settings::cloud_stream_settings(&*state.repo)
}

#[tauri::command]
pub fn set_xcloud_stream_settings(
    state: State<'_, AppState>,
    settings: CloudStreamSettings,
) -> Result<CloudStreamSettings, String> {
    xbox_settings::save_cloud_stream_settings(&*state.repo, settings)
}

#[tauri::command]
pub async fn xbox_device_start() -> Result<XboxDeviceStart, String> {
    blocking(xbox_auth::start).await
}

#[tauri::command]
pub async fn xbox_device_poll() -> Result<XboxDevicePoll, String> {
    blocking(|| xbox_auth::poll(&session_dir())).await
}

#[tauri::command]
pub fn xbox_device_cancel() {
    xbox_auth::cancel();
}

#[tauri::command]
pub fn xbox_account_status() -> Option<XboxAccount> {
    xbox_auth::account(&session_dir())
}

#[tauri::command]
pub fn xbox_sign_out(state: State<'_, AppState>) -> Result<(), String> {
    crate::modules::auth::use_cases::accounts::sign_out(
        "xbox",
        &AuthContext {
            repo: &state.repo,
            data_dir: &app_data_dir(),
        },
    )
}

/// Every account provider and whether it is signed in, for Settings.
#[tauri::command]
pub async fn list_accounts(app: AppHandle) -> Result<Vec<AccountStatus>, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let data_dir = app_data_dir();
        let ctx = AuthContext {
            repo: &state.repo,
            data_dir: &data_dir,
        };
        crate::modules::auth::use_cases::accounts::list(&ctx)
    })
    .await
}

#[tauri::command]
pub async fn list_xcloud_catalog(
    app: AppHandle,
    refresh: Option<bool>,
) -> Result<xcloud_library::XcloudCatalog, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        xcloud_library::load(
            &state.repo,
            &state.metadata_cache,
            refresh.unwrap_or(false),
            xcloud_library::fetch_live,
        )
    })
    .await
}

/// Play records the launch here; the stream itself starts in Orbit's player
/// (`xcloud_stream_start`), never in a web page.
fn record_launch(_url: &str) -> anyhow::Result<()> {
    Ok(())
}

#[tauri::command]
pub async fn launch_xcloud_game(app: AppHandle, product_id: String) -> Result<Game, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let market = xcloud_library::market(&state.repo);
        let entry = state
            .metadata_cache
            .xcloud_catalog_entry(&market.language, &product_id.to_ascii_uppercase())
            .map_err(|e| e.to_string())?
            .ok_or("This title is not in the Xbox Cloud Gaming catalog")?;
        xcloud_launch::launch_catalog_entry(&state.repo, &entry, record_launch)
            .map_err(|e| format!("{e:#}"))
    })
    .await
}

/// Replays a cloud game from the library. It streams in Orbit's player, so
/// no process is tracked and no active session is created.
#[tauri::command]
pub async fn launch_xcloud_library_game(app: AppHandle, game_id: String) -> Result<Game, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let game = state
            .repo
            .get_game(&game_id)
            .map_err(|e| e.to_string())?
            .ok_or("Game not found")?;
        xcloud_launch::launch_library_game(&state.repo, &game, record_launch)
            .map_err(|e| format!("{e:#}"))
    })
    .await
}

/// Adds a catalog title to the library (Installed) without launching it.
#[tauri::command]
pub async fn save_xcloud_game(app: AppHandle, product_id: String) -> Result<Game, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let market = xcloud_library::market(&state.repo);
        let entry = state
            .metadata_cache
            .xcloud_catalog_entry(&market.language, &product_id.to_ascii_uppercase())
            .map_err(|e| e.to_string())?
            .ok_or("This title is not in the Xbox Cloud Gaming catalog")?;
        xcloud_launch::save_catalog_entry(&state.repo, &entry).map_err(|e| format!("{e:#}"))
    })
    .await
}
