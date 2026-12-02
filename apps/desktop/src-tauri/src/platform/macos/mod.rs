mod app_icon;
mod app_nap;
mod app_window;
mod controller_home;
pub mod detached_spawn;
pub(crate) mod display_fit;
pub mod game_focus;
mod native_pads;
mod pad_bridge;
mod stream_activity;
mod xinput_usb;

pub use app_icon::show_app_icon;
pub use app_window::{spawn_app_fullscreen_watcher, OrbitScreenPlacement};
pub use controller_home::start_controller_home;
pub use stream_activity::set_stream_activity;
pub use xinput_usb::{lend_to_game as lend_xinput_pads, take_back as take_back_xinput_pads};
