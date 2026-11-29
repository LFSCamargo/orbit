use tauri::{AppHandle, Manager};

use crate::models::{CreateGameRequest, Game, UpdateGameRequest};
use crate::AppState;

#[tauri::command]
pub async fn list_games(app: AppHandle) -> Result<Vec<Game>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .repo
            .list_games()
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn get_game(app: AppHandle, game_id: String) -> Result<Option<Game>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .repo
            .get_game(&game_id)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn create_game(app: AppHandle, request: CreateGameRequest) -> Result<Game, String> {
    tauri::async_runtime::spawn_blocking(move || {
        validate_runtime_config(&request.launch_config)?;
        app.state::<AppState>()
            .repo
            .create_game(request)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn update_game(
    app: AppHandle,
    game_id: String,
    request: UpdateGameRequest,
) -> Result<Game, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if request.launch_config.is_some()
            && (state.sessions.is_launching()
                || state
                    .sessions
                    .get_active()
                    .is_some_and(|s| s.game_id == game_id))
        {
            return Err("Stop the game before changing its launch configuration".into());
        }
        let mut request = request;
        if let Some(config) = request.launch_config.take() {
            let game = state
                .repo
                .get_game(&game_id)
                .map_err(|err| err.to_string())?
                .ok_or("Game not found")?;
            // A provider's play runtime replaces the stored one at Play, so a saved
            // path that has since moved (an older Orbit Wine layout) must not
            // block saving launch settings.
            let config = crate::modules::library::use_cases::launch_rules::play_config(
                &state.repo,
                &game,
                config,
            );
            validate_runtime_config(&config)?;
            request.launch_config = Some(config);
        }
        state
            .repo
            .update_game(&game_id, request)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn toggle_favorite(app: AppHandle, game_id: String) -> Result<Game, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .repo
            .toggle_favorite(&game_id)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn set_game_hidden(
    app: AppHandle,
    game_id: String,
    hidden: bool,
) -> Result<Game, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .repo
            .set_hidden(&game_id, hidden)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn delete_game(app: AppHandle, game_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if state.sessions.is_launching() {
            return Err("Wait for the game launch to finish or cancel it first".into());
        }
        if state
            .sessions
            .get_active()
            .is_some_and(|session| session.game_id == game_id)
        {
            return Err("Stop the active game before removing it from Orbit".into());
        }
        state
            .repo
            .delete_game(&game_id)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn clear_library(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if state.sessions.is_launching() || state.sessions.get_active().is_some() {
            return Err("Stop the active game before clearing the library".into());
        }
        state.repo.clear_library().map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn get_setting(
    app: AppHandle,
    key: String,
) -> Result<Option<serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .repo
            .get_setting(&key)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn set_setting(
    app: AppHandle,
    key: String,
    value: serde_json::Value,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .repo
            .set_setting(&key, &value)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

fn validate_runtime_config(config: &crate::models::LaunchConfiguration) -> Result<(), String> {
    crate::modules::launching::use_cases::launcher::validate_launch_configuration(config)
        .map_err(|e| e.to_string())?;
    if let crate::models::LaunchConfiguration::Wine { profile } = config {
        profile.validate_options().map_err(|e| e.to_string())?;
        crate::modules::compatibility::adapters::wine::validation::windows_executable(
            std::path::Path::new(&profile.executable),
        )
        .map_err(|e| format!("The game’s executable can’t be used ({e:#})"))?;
        let path = crate::modules::compatibility::adapters::wine::validation::absolute_file(
            std::path::Path::new(&profile.runtime_path),
        )
        .map_err(|e| format!("This game’s Wine can’t be used ({e:#})"))?;
        if !path
            .file_name()
            .is_some_and(|n| n == "wine" || n == "wine64")
        {
            return Err("Choose a Wine executable".into());
        }
    }
    Ok(())
}
