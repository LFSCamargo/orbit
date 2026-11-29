//! General settings: metadata API keys. A key in the environment (`.env`)
//! wins over the one saved in Settings.
use std::env;

use crate::database::GameRepository;

use crate::modules::settings::structs::ports::Setting;

pub const RAWG_API_KEY: Setting<String> = Setting::new("rawgApiKey");
pub const STEAMGRIDDB_API_KEY: Setting<String> = Setting::new("steamGridDbApiKey");
pub const THEGAMESDB_API_KEY: Setting<String> = Setting::new("theGamesDbApiKey");

const TGDB_ENV: &str = "THE_GAMES_DB_API_KEY";
const SGDB_ENV: &str = "STEAMGRIDDB_API_KEY";

pub fn init_env() {
    if dotenvy::dotenv().is_err() {
        let _ = dotenvy::from_filename(".env");
        let _ = dotenvy::from_filename("../.env");
    }
}

pub fn thegamesdb_api_key(repo: &GameRepository) -> Option<String> {
    env_key(TGDB_ENV).or_else(|| saved_key(repo, &THEGAMESDB_API_KEY))
}

pub fn steamgriddb_api_key(repo: &GameRepository) -> Option<String> {
    env_key(SGDB_ENV).or_else(|| saved_key(repo, &STEAMGRIDDB_API_KEY))
}

pub fn rawg_api_key(repo: &GameRepository) -> Option<String> {
    saved_key(repo, &RAWG_API_KEY)
}

fn env_key(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn saved_key(repo: &GameRepository, setting: &Setting<String>) -> Option<String> {
    setting
        .get(repo)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
