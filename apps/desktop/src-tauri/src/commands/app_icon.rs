//! The app icon picker in Settings → General.
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::modules::settings::use_cases::appearance;
use crate::themes::app_icons::{self, AppIcon};
use crate::utils::build_flavor::DEV_MODE;
use crate::AppState;

/// What the picker shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIconState {
    /// A dev build: every icon the picker shows wears a DEV MODE ribbon.
    pub dev_mode: bool,
    pub selected: &'static str,
    pub icons: Vec<AppIcon>,
}

fn icon_state(selected: AppIcon) -> AppIconState {
    AppIconState {
        dev_mode: DEV_MODE,
        selected: selected.id,
        icons: app_icons::catalog(),
    }
}

#[tauri::command]
pub fn get_app_icons(state: State<'_, AppState>) -> AppIconState {
    icon_state(appearance::selected_app_icon(&*state.repo, DEV_MODE))
}

/// Saves the icon and shows it in the Dock and on Orbit.app.
#[tauri::command]
pub fn set_app_icon(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AppIconState, String> {
    let icon = appearance::select_app_icon(&*state.repo, DEV_MODE, &id)?;
    crate::platform::macos::show_app_icon(&app, icon.id, true);
    Ok(icon_state(icon))
}
