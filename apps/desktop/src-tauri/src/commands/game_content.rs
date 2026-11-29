use tauri::{AppHandle, Manager};

use crate::models::HomeContentInventory;
use crate::modules::library::use_cases::content::build_home_content_inventory;
use crate::AppState;

#[tauri::command]
pub async fn get_home_content_inventory(app: AppHandle) -> Result<HomeContentInventory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        build_home_content_inventory(&app.state::<AppState>().repo)
    })
    .await
    .map_err(|err| err.to_string())?
}
