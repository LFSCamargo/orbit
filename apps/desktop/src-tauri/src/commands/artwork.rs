use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::ImageFormat;
use tauri::{AppHandle, Manager, State};

use crate::modules::metadata::adapters::rawg as public_artwork;
use crate::modules::metadata::helpers::artwork_cache as artwork;
use crate::modules::metadata::structs::ports::ArtworkSearchHit;
use crate::utils::paths::{artwork_cache_dir, themes_dir};
use crate::AppState;

const MAX_ARTWORK_FILE_BYTES: u64 = 25 * 1024 * 1024;

fn allowed_artwork_roots() -> Vec<PathBuf> {
    let mut roots = vec![artwork_cache_dir(), themes_dir()];
    if let Some(data_dir) = dirs::data_dir() {
        roots.push(data_dir.join("Steam/appcache/librarycache"));
        roots.push(data_dir.join("Steam/userdata"));
    }
    roots
        .into_iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect()
}

fn is_under_allowed_root(canonical: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| canonical.starts_with(root))
}

fn read_validated_artwork_file(path: &Path, allowed_by_scope: bool) -> Result<String, String> {
    if !path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Invalid image file path".into());
    }
    let canonical = path
        .canonicalize()
        .map_err(|_| "Image file not found".to_string())?;
    if canonical.is_dir() {
        return Err("Expected an image file, but this path is a directory".into());
    }
    if !canonical.is_file() {
        return Err("Image file not found".into());
    }
    if !allowed_by_scope && !is_under_allowed_root(&canonical, &allowed_artwork_roots()) {
        return Err("That image path is outside allowed artwork locations".into());
    }

    let file = File::open(&canonical).map_err(|err| err.to_string())?;
    let metadata = file.metadata().map_err(|err| err.to_string())?;
    if !metadata.is_file() || metadata.len() > MAX_ARTWORK_FILE_BYTES {
        return Err("Image file exceeds the 25 MB limit".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_ARTWORK_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    if bytes.len() as u64 > MAX_ARTWORK_FILE_BYTES {
        return Err("Image file exceeds the 25 MB limit".into());
    }
    let format = image::guess_format(&bytes)
        .map_err(|_| "File is not a supported raster image".to_string())?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        ImageFormat::Gif => "image/gif",
        _ => return Err("Unsupported image format".into()),
    };
    Ok(to_data_url(&bytes, mime))
}

#[tauri::command]
pub async fn read_artwork_from_path(app: AppHandle, path: String) -> Result<String, String> {
    let candidate = PathBuf::from(&path);
    let allowed_by_scope = candidate
        .canonicalize()
        .ok()
        .is_some_and(|canonical| app.asset_protocol_scope().is_allowed(&canonical));
    tauri::async_runtime::spawn_blocking(move || {
        read_validated_artwork_file(&candidate, allowed_by_scope)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn fetch_artwork_from_url(url: String) -> Result<String, String> {
    public_artwork::fetch_artwork_from_url(&url).await
}

#[tauri::command]
pub async fn search_public_artwork(
    state: State<'_, AppState>,
    query: String,
    limit: Option<u32>,
) -> Result<Vec<ArtworkSearchHit>, String> {
    let rawg_key = rawg_api_key(&state).ok();
    public_artwork::search_public_artwork(rawg_key.as_deref(), &query, limit).await
}

fn to_data_url(bytes: &[u8], mime: &str) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

fn rawg_api_key(state: &State<'_, AppState>) -> Result<String, String> {
    crate::modules::settings::use_cases::general::rawg_api_key(&state.repo)
        .ok_or_else(|| "RAWG API key not configured".into())
}

#[tauri::command]
pub async fn search_game_artwork(
    state: State<'_, AppState>,
    query: String,
    slot: String,
    game_id: Option<String>,
    source: Option<String>,
) -> Result<crate::modules::metadata::use_cases::artwork_search::ArtworkSearchResults, String> {
    crate::modules::metadata::use_cases::artwork_search::search(
        &state.repo,
        &query,
        &slot,
        game_id.as_deref(),
        source.as_deref().unwrap_or("all"),
    )
    .await
}

/// Download a remote artwork URL to the local cache and return the file path.
/// The frontend converts this path to an asset:// URL for rendering.
#[tauri::command]
pub async fn cache_artwork_from_url(
    url: String,
    game_id: String,
    slot: String,
) -> Result<String, String> {
    artwork::download_and_cache_artwork(&game_id, &slot, &url).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unscoped_and_non_image_files() {
        let dir = std::env::temp_dir().join(format!("orbit-art-read-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("secret.txt");
        std::fs::write(&secret, b"top-secret").unwrap();
        assert!(read_validated_artwork_file(&secret, false).is_err());
        assert!(read_validated_artwork_file(&secret, true).is_err());
        assert!(read_validated_artwork_file(&dir.join("../secret.txt"), true).is_err());

        let mut png = Vec::new();
        image::RgbaImage::new(1, 1)
            .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let valid = dir.join("ok.png");
        std::fs::write(&valid, &png).unwrap();
        assert!(read_validated_artwork_file(&valid, false).is_err());
        let data_url = read_validated_artwork_file(&valid, true).expect("scoped png allowed");
        assert!(data_url.starts_with("data:image/png;base64,"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
