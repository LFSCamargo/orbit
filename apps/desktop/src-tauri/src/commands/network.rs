use crate::modules::storage::use_cases::network::{self as network_monitor, NetworkStats};

/// The latest network sample; later ones arrive as `network-stats` events.
#[tauri::command]
pub fn get_network_stats() -> NetworkStats {
    network_monitor::snapshot()
}
