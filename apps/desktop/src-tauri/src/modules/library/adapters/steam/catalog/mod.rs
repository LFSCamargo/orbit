//! Owned Steam library catalog: titles from GetOwnedGames, original store
//! artwork URLs, and short descriptions. The access token is never stored.

pub mod background_sync;

pub mod local;

pub mod sync;

use std::collections::{HashMap, HashSet};

use std::time::Duration;

use serde::{Deserialize, Serialize};

use serde_json::{json, Value};

use crate::modules::clients::adapters::steam::common::app_types as steam_app_types;

use crate::modules::clients::adapters::steam::common::install::valid_app_id;

use crate::modules::metadata::adapters::steamgriddb as steamgrid;

mod entry;
mod hydrate;
mod owned;
mod store;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use self::entry::*;
pub(crate) use self::hydrate::*;
pub(crate) use self::owned::*;
pub(crate) use self::store::*;
pub(crate) use self::text::*;

const OWNED_LIMIT: usize = 2 * 1024 * 1024;

const TITLE_LIMIT: usize = 200;

const DESCRIPTION_LIMIT: usize = 1_600;

const THIN_DESCRIPTION: usize = 80;

const HYDRATE_CONCURRENCY: usize = 4;

const FRESHNESS_DAYS: i64 = 7;

const CDN: &str = "https://cdn.akamai.steamstatic.com/steam/apps";

const STORE_DETAILS: &str = "https://store.steampowered.com/api/appdetails";

const PROTONDB_SUMMARIES: &str = "https://www.protondb.com/api/v1/reports/summaries";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamCatalogEntry {
    pub app_id: String,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub hero_url: Option<String>,
    #[serde(default)]
    pub last_hydrated_at: Option<String>,
    #[serde(default)]
    pub minimum_requirements: Option<String>,
    #[serde(default)]
    pub recommended_requirements: Option<String>,
    #[serde(default)]
    pub proton_tier: Option<String>,
    #[serde(default)]
    pub playtime_seconds: i64,
    #[serde(default)]
    pub last_played_at: Option<String>,
    #[serde(default)]
    pub install_size_bytes: Option<i64>,
    /// Steam store `type` (`game`, `application`, `dlc`, …), lowercased.
    /// `None` until the store has been asked.
    #[serde(default)]
    pub app_type: Option<String>,
    /// Steam store `controller_support`: `full`, `partial` or `none`.
    /// `None` until the store has been asked.
    #[serde(default)]
    pub controller_support: Option<String>,
    /// Steam ships a macOS build (a macOS depot, or the store's
    /// `platforms.mac`). Orbit offers both macOS and Windows downloads, and
    /// `install_size_bytes` defaults to the macOS size when known. `None` until known.
    #[serde(default)]
    pub mac_build: Option<bool>,
    /// Required bytes for the macOS build (macOS + shared depots), when known.
    #[serde(default)]
    pub mac_install_size_bytes: Option<i64>,
    /// Required bytes for the Windows build (Windows + shared depots), when known.
    #[serde(default)]
    pub windows_install_size_bytes: Option<i64>,
}

impl SteamCatalogEntry {
    pub fn from_app_id(app_id: &str) -> Option<Self> {
        valid_app_id(app_id).then(|| Self {
            title: placeholder_title(app_id),
            app_id: app_id.to_string(),
            ..Self::default()
        })
    }
}

struct StorePayload {
    title: String,
    description: Option<String>,
    minimum: Option<String>,
    recommended: Option<String>,
    app_type: Option<String>,
    controller_support: String,
    mac_build: Option<bool>,
}
