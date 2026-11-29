//! Xbox and Xbox Cloud Gaming settings.
use serde::{Deserialize, Serialize};

use crate::modules::settings::ports::settings_store::SettingsStore;
use crate::modules::settings::structs::ports::Setting;

/// The Xbox store market the cloud catalog is read in (`en-US`, `pt-BR`).
pub const MARKET: Setting<String> = Setting::new("xbox-market");
/// Settings → Xbox → Cloud settings.
pub const CLOUD_STREAM: Setting<CloudStreamSettings> = Setting::new("xcloud-stream-settings-v1");

/// How much the player buffers video to even out frame pacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamSmoothing {
    /// No added buffer: WebRTC's own lowest delay.
    #[default]
    LowLatency,
    Balanced,
    Smooth,
}

/// How the 16:9 stream fills the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamVideoFit {
    /// The whole picture, with bars on screens of another shape.
    #[default]
    Fit,
    /// Fills the screen, cropping the edges.
    Fill,
}

/// How cloud games stream. Missing fields keep their defaults, so older and
/// newer Orbits read each other's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudStreamSettings {
    /// Frame rate, bitrate, drops, jitter, loss and latency over the stream.
    pub show_diagnostics: bool,
    /// macOS treats Orbit as latency-critical while a stream plays.
    pub prioritize_stream: bool,
    /// The display does not sleep while a stream plays: controller input in
    /// the WebView is not user activity to macOS.
    pub keep_display_awake: bool,
    pub smoothing: StreamSmoothing,
    pub rumble: bool,
    pub video_fit: StreamVideoFit,
}

impl Default for CloudStreamSettings {
    fn default() -> Self {
        Self {
            show_diagnostics: false,
            prioritize_stream: true,
            keep_display_awake: true,
            smoothing: StreamSmoothing::LowLatency,
            rumble: true,
            video_fit: StreamVideoFit::Fit,
        }
    }
}

/// The saved cloud settings, or the defaults when unset or unreadable.
pub fn cloud_stream_settings(store: &dyn SettingsStore) -> CloudStreamSettings {
    CLOUD_STREAM.get(store).unwrap_or_default()
}

pub fn save_cloud_stream_settings(
    store: &dyn SettingsStore,
    settings: CloudStreamSettings,
) -> Result<CloudStreamSettings, String> {
    CLOUD_STREAM.save(store, &settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::settings::structs::adapters::MemorySettings;
    use serde_json::json;

    #[test]
    fn a_new_install_prioritizes_the_stream_without_extra_delay() {
        let settings = cloud_stream_settings(&MemorySettings::default());
        assert_eq!(settings, CloudStreamSettings::default());
        assert!(settings.prioritize_stream && settings.keep_display_awake && settings.rumble);
        assert!(!settings.show_diagnostics);
        assert_eq!(settings.smoothing, StreamSmoothing::LowLatency);
        assert_eq!(settings.video_fit, StreamVideoFit::Fit);
    }

    #[test]
    fn saved_settings_round_trip_in_the_webview_shape() {
        let store = MemorySettings::default();
        let chosen = CloudStreamSettings {
            show_diagnostics: true,
            smoothing: StreamSmoothing::Smooth,
            video_fit: StreamVideoFit::Fill,
            ..CloudStreamSettings::default()
        };
        save_cloud_stream_settings(&store, chosen).unwrap();
        assert_eq!(cloud_stream_settings(&store), chosen);
        let stored = store.read_value(CLOUD_STREAM.key).unwrap().unwrap();
        assert_eq!(stored["showDiagnostics"], json!(true));
        assert_eq!(stored["smoothing"], json!("smooth"));
        assert_eq!(stored["videoFit"], json!("fill"));
    }

    #[test]
    fn missing_fields_keep_their_defaults() {
        let store = MemorySettings::default();
        store
            .write_value(CLOUD_STREAM.key, &json!({ "showDiagnostics": true }))
            .unwrap();
        let settings = cloud_stream_settings(&store);
        assert!(settings.show_diagnostics);
        assert!(settings.prioritize_stream);
    }

    #[test]
    fn an_unknown_mode_reads_as_the_defaults() {
        let store = MemorySettings::default();
        store
            .write_value(CLOUD_STREAM.key, &json!({ "smoothing": "turbo" }))
            .unwrap();
        assert_eq!(
            cloud_stream_settings(&store),
            CloudStreamSettings::default()
        );
        assert!(
            serde_json::from_value::<CloudStreamSettings>(json!({ "videoFit": "zoom" })).is_err()
        );
    }
}
