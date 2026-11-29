#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(not(target_os = "macos"))]
pub mod macos {
    use tauri::AppHandle;

    pub fn start_controller_home(_app: AppHandle) {}
    pub fn show_app_icon(_app: &AppHandle, _id: &'static str, _chosen_now: bool) {}
    pub fn set_stream_activity(_playing: bool, _prioritize: bool, _keep_display_awake: bool) {}
    pub fn refresh_controller_home_bindings() {}
    pub fn lend_xinput_pads() {}
    pub fn take_back_xinput_pads() {}
}
