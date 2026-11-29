//! Storage settings: install locations and the download queue.
use std::collections::HashMap;

use crate::modules::storage::use_cases::locations::Saved;
use crate::modules::storage::use_cases::queue::QueuedDownload;

use crate::modules::settings::structs::ports::Setting;

pub const INSTALL_LOCATIONS: Setting<Saved> = Setting::new("steam-install-locations-v1");
pub const DOWNLOAD_QUEUE: Setting<Vec<QueuedDownload>> = Setting::new("download-queue-v1");
/// App id → bytes Steam reported for a download.
pub const DOWNLOAD_SIZES: Setting<HashMap<String, i64>> = Setting::new("steam-download-sizes-v1");
