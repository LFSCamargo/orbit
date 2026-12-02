//! Global compatibility defaults and optional per-game overrides.
use super::WineProfile;
use crate::database::GameRepository;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphicsBackend {
    #[default]
    Auto,
    Wine,
    Dxvk,
    Dxmt,
    D3dmetal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Synchronization {
    #[default]
    Default,
    Esync,
    Msync,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    #[default]
    Auto,
    Custom,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GameDisplay {
    #[default]
    Inherit,
    InGame,
    Fit1080p,
    Fit900p,
    Fit720p,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum LaunchDisplay {
    #[default]
    Inherit,
    InGame {
        emulate: bool,
    },
    Fit((u32, u32)),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct CompatibilitySettings {
    pub graphics: GraphicsBackend,
    pub synchronization: Synchronization,
    pub retina_mode: bool,
    pub metal_hud: bool,
    pub avx: bool,
    pub upscaling: bool,
    pub upscale_ratio: u32,
    pub frame_generation: bool,
    pub frame_generation_vsync: bool,
    pub frame_rate_limit: Option<u32>,
    pub dxmt_nvidia_extensions: bool,
    pub resolution: Resolution,
    pub resolution_width: u32,
    pub resolution_height: u32,
    #[serde(skip)]
    pub(crate) launch_display: LaunchDisplay,
}

const DEFAULT_DISPLAY: (u32, u32) = (1920, 1080);
const DISPLAY_PRESETS: [(u32, u32); 3] = [DEFAULT_DISPLAY, (1600, 900), (1280, 720)];

/// The fresh-install defaults, used verbatim until the user saves a global
/// row: Automatic picks GPTK (D3DMetal, the current Apple package is 4.0
/// beta 3) then DXMT, MSync, Rosetta AVX, and MetalFX upscaling are on.
/// `sanitize_for_engine` still drops upscaling at launch when no engine that
/// reads it is installed, so these defaults never fail a Wine-only machine.
impl Default for CompatibilitySettings {
    fn default() -> Self {
        Self {
            graphics: GraphicsBackend::Auto,
            synchronization: Synchronization::Msync,
            retina_mode: false,
            metal_hud: false,
            avx: true,
            upscaling: true,
            upscale_ratio: 0,
            frame_generation: false,
            frame_generation_vsync: false,
            frame_rate_limit: None,
            dxmt_nvidia_extensions: false,
            resolution: Resolution::Custom,
            resolution_width: DEFAULT_DISPLAY.0,
            resolution_height: DEFAULT_DISPLAY.1,
            launch_display: LaunchDisplay::Inherit,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompatibilityOverrides {
    pub graphics: Option<GraphicsBackend>,
    pub synchronization: Option<Synchronization>,
    pub retina_mode: Option<bool>,
    pub metal_hud: Option<bool>,
    pub avx: Option<bool>,
    pub upscaling: Option<bool>,
    pub upscale_ratio: Option<u32>,
    pub frame_generation: Option<bool>,
    pub frame_generation_vsync: Option<bool>,
    pub frame_rate_limit: Option<Option<u32>>,
    pub dxmt_nvidia_extensions: Option<bool>,
    pub resolution: Option<Resolution>,
    pub resolution_width: Option<u32>,
    pub resolution_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_display: Option<GameDisplay>,
}

impl CompatibilitySettings {
    pub fn validate(&self) -> Result<()> {
        if self.upscale_ratio > 4 {
            bail!("Upscale ratio must be between 0 and 4");
        }
        if self.frame_rate_limit.is_some_and(|value| value > 1000) {
            bail!("Frame rate limit must be between 1 and 1000");
        }
        if !(640..=7680).contains(&self.resolution_width)
            || !(480..=4320).contains(&self.resolution_height)
        {
            bail!("Custom resolution is outside the supported range");
        }
        Ok(())
    }

    /// Reject options whose backend is not installed instead of presenting a
    /// cosmetic switch that cannot affect the game. `selections` maps a
    /// component id to its installed payload path, so a key being present is
    /// exactly the proof that some version of it is installed.
    pub fn validate_launchable(
        &self,
        selections: &std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        let has_dxvk = selections.contains_key("dxvk");
        let has_dxmt = selections.contains_key("dxmt");
        let has_gptk = selections.contains_key("gptk");
        let has_moltenvk = selections.contains_key("moltenvk");
        match self.graphics {
            GraphicsBackend::Dxvk if !has_dxvk => {
                bail!("DXVK is not installed. Install it from Compatibility components first");
            }
            GraphicsBackend::Dxmt if !has_dxmt => {
                bail!("DXMT is not installed. Install it from Compatibility components first");
            }
            GraphicsBackend::D3dmetal if !has_gptk => {
                bail!("D3DMetal requires the Apple Game Porting Toolkit. Install or import it from Compatibility components first");
            }
            _ => {}
        }
        // MoltenVK is required by DXVK on macOS.
        if self.graphics == GraphicsBackend::Dxvk && !has_moltenvk {
            bail!("DXVK on macOS also requires MoltenVK. Install MoltenVK from Compatibility components first");
        }
        if self.upscaling {
            match self.graphics {
                GraphicsBackend::Dxmt if !has_dxmt => {
                    bail!("MetalFX upscaling requires DXMT");
                }
                GraphicsBackend::D3dmetal if !has_gptk => {
                    bail!("MetalFX upscaling requires D3DMetal");
                }
                GraphicsBackend::Dxmt | GraphicsBackend::D3dmetal => {}
                _ => bail!("MetalFX upscaling requires the DXMT or D3DMetal graphics engine"),
            }
        }
        if self.dxmt_nvidia_extensions && self.graphics != GraphicsBackend::Dxmt {
            bail!("DXMT NVIDIA extensions require the DXMT graphics engine");
        }
        if self.dxmt_nvidia_extensions && !has_dxmt {
            bail!("DXMT NVIDIA extensions require DXMT");
        }
        if self.frame_rate_limit.is_some()
            && !matches!(
                self.graphics,
                GraphicsBackend::Dxvk | GraphicsBackend::Dxmt | GraphicsBackend::D3dmetal
            )
        {
            bail!("Frame rate limiting requires the D3DMetal, DXMT, or DXVK graphics engine");
        }
        if self.frame_rate_limit.is_some() && self.graphics == GraphicsBackend::Dxvk && !has_dxvk {
            bail!("Frame rate limiting requires DXVK");
        }
        if self.frame_rate_limit.is_some() && self.graphics == GraphicsBackend::Dxmt && !has_dxmt {
            bail!("Frame rate limiting requires DXMT");
        }
        if self.frame_rate_limit.is_some()
            && self.graphics == GraphicsBackend::D3dmetal
            && !has_gptk
        {
            bail!("Frame rate limiting requires D3DMetal");
        }
        if self.frame_generation || self.frame_generation_vsync {
            bail!("D3DMetal enables DLSS Frame Generation together with D3DMetal DLSS support for games that include it, and exposes no separate frame-generation or VSync override");
        }
        Ok(())
    }

    pub fn merged(&self, overrides: &CompatibilityOverrides) -> Self {
        let mut merged = Self {
            graphics: overrides.graphics.unwrap_or(self.graphics),
            synchronization: overrides.synchronization.unwrap_or(self.synchronization),
            retina_mode: false,
            metal_hud: overrides.metal_hud.unwrap_or(self.metal_hud),
            avx: overrides.avx.unwrap_or(self.avx),
            upscaling: overrides.upscaling.unwrap_or(self.upscaling),
            upscale_ratio: overrides.upscale_ratio.unwrap_or(self.upscale_ratio),
            frame_generation: overrides.frame_generation.unwrap_or(self.frame_generation),
            frame_generation_vsync: overrides
                .frame_generation_vsync
                .unwrap_or(self.frame_generation_vsync),
            frame_rate_limit: overrides.frame_rate_limit.unwrap_or(self.frame_rate_limit),
            dxmt_nvidia_extensions: overrides
                .dxmt_nvidia_extensions
                .unwrap_or(self.dxmt_nvidia_extensions),
            // Legacy per-game display fields are still accepted in saved profiles.
            resolution: self.resolution,
            resolution_width: self.resolution_width,
            resolution_height: self.resolution_height,
            launch_display: LaunchDisplay::Inherit,
        };
        merged.normalize_display();
        merged
    }

    pub(crate) fn set_game_display(
        &mut self,
        selection: GameDisplay,
        monitor: Option<(u32, u32)>,
        game_controls_resolution: bool,
    ) {
        let selection = if game_controls_resolution {
            GameDisplay::InGame
        } else {
            selection
        };
        self.launch_display = match selection {
            GameDisplay::Inherit => LaunchDisplay::Inherit,
            GameDisplay::InGame => LaunchDisplay::InGame { emulate: false },
            GameDisplay::Fit1080p => fit_dimensions(monitor, 1080),
            GameDisplay::Fit900p => fit_dimensions(monitor, 900),
            GameDisplay::Fit720p => fit_dimensions(monitor, 720),
        };
    }

    pub(crate) fn requested_fit(&self) -> Option<(u32, u32)> {
        match self.launch_display {
            LaunchDisplay::Fit(dimensions) => Some(dimensions),
            _ => None,
        }
    }

    pub(crate) fn use_fitted_mode(&mut self, dimensions: (u32, u32)) {
        self.launch_display = LaunchDisplay::Fit(dimensions);
    }

    pub(crate) fn fall_back_to_fullscreen_scaling(&mut self) {
        self.launch_display = LaunchDisplay::InGame { emulate: true };
    }

    fn normalize_display(&mut self) {
        (self.resolution_width, self.resolution_height) = self.display_dimensions();
        self.retina_mode = false;
        self.resolution = Resolution::Custom;
    }

    /// Bound the Windows desktop even for callers with an unresolved profile.
    fn display_dimensions(&self) -> (u32, u32) {
        let dimensions = (self.resolution_width, self.resolution_height);
        if self.resolution == Resolution::Custom && DISPLAY_PRESETS.contains(&dimensions) {
            dimensions
        } else {
            DEFAULT_DISPLAY
        }
    }

    /// Automatic prefers GPTK, then DXMT, then DXVK. An explicit Wine choice stays Wine.
    pub fn launch_graphics(
        &self,
        selections: &std::collections::BTreeMap<String, String>,
    ) -> GraphicsBackend {
        let has_dxvk = selections.contains_key("dxvk");
        let has_dxmt = selections.contains_key("dxmt");
        let has_gptk = selections.contains_key("gptk");
        let has_moltenvk = selections.contains_key("moltenvk");
        match self.graphics {
            GraphicsBackend::Wine => GraphicsBackend::Wine,
            GraphicsBackend::Dxvk if has_dxvk && has_moltenvk => GraphicsBackend::Dxvk,
            GraphicsBackend::Dxmt if has_dxmt => GraphicsBackend::Dxmt,
            GraphicsBackend::D3dmetal if has_gptk => GraphicsBackend::D3dmetal,
            GraphicsBackend::Dxvk | GraphicsBackend::Dxmt | GraphicsBackend::D3dmetal => {
                self.graphics
            }
            GraphicsBackend::Auto => {
                if has_gptk {
                    GraphicsBackend::D3dmetal
                } else if has_dxmt {
                    GraphicsBackend::Dxmt
                } else if has_dxvk && has_moltenvk {
                    GraphicsBackend::Dxvk
                } else {
                    GraphicsBackend::Auto
                }
            }
        }
    }

    /// Apply resolved settings without overwriting explicit advanced per-game
    /// environment values. Values are literal and never pass through a shell.
    pub fn apply_environment(&self, environment: &mut BTreeMap<String, String>) {
        let mut set = |key: &str, value: String| {
            environment.entry(key.into()).or_insert(value);
        };
        let flag = |value: bool| if value { "1" } else { "0" }.to_string();
        set(
            "WINEESYNC",
            flag(self.synchronization == Synchronization::Esync),
        );
        set(
            "WINEMSYNC",
            flag(self.synchronization == Synchronization::Msync),
        );
        set("MTL_HUD_ENABLED", flag(self.metal_hud));
        set("ROSETTA_ADVERTISE_AVX", flag(self.avx));
        match self.graphics {
            GraphicsBackend::Dxmt => {
                set("DXMT_METALFX_SPATIAL_SWAPCHAIN", flag(self.upscaling));
                set("DXMT_ENABLE_NVEXT", flag(self.dxmt_nvidia_extensions));
                if let Some(limit) = self.frame_rate_limit {
                    set(
                        "DXMT_CONFIG",
                        format!("d3d11.preferredMaxFrameRate={limit}"),
                    );
                }
            }
            GraphicsBackend::D3dmetal => {
                set("D3DM_ENABLE_METALFX", flag(self.upscaling));
                if let Some(limit) = self.frame_rate_limit {
                    set("D3DM_MAX_FPS", limit.to_string());
                }
            }
            GraphicsBackend::Dxvk => {
                if let Some(limit) = self.frame_rate_limit {
                    set("DXVK_FRAME_RATE", limit.to_string());
                }
            }
            GraphicsBackend::Auto | GraphicsBackend::Wine => {}
        }
    }

    /// Drop flags that cannot apply to the resolved engine so Play is not
    /// blocked by a leftover DXMT NVIDIA / MetalFX / frame-rate setting.
    pub fn sanitize_for_engine(&mut self) {
        self.normalize_display();
        if self.graphics != GraphicsBackend::Dxmt {
            self.dxmt_nvidia_extensions = false;
        }
        if !matches!(
            self.graphics,
            GraphicsBackend::Dxmt | GraphicsBackend::D3dmetal
        ) {
            self.upscaling = false;
        }
        if !matches!(
            self.graphics,
            GraphicsBackend::Dxvk | GraphicsBackend::Dxmt | GraphicsBackend::D3dmetal
        ) {
            self.frame_rate_limit = None;
        }
        self.frame_generation = false;
        self.frame_generation_vsync = false;
    }

    /// Registry writes required after prefix creation. Stock Wine documents
    /// RetinaMode under HKCU\Software\Wine\Mac Driver. `REG ADD` needs `/d` for
    /// the value data; omitting it is invalid syntax.
    pub fn registry_adds(&self) -> Vec<[String; 7]> {
        let mut operations = vec![
            hide_tray_icons(),
            reg_sz(r"HKCU\Software\Wine\Mac Driver", "RetinaMode", "n"),
        ];
        let emulate = match self.launch_display {
            LaunchDisplay::InGame { emulate } => {
                // An empty name can leave Wine without a usable window station desktop.
                operations.push(reg_sz(r"HKCU\Software\Wine\Explorer", "Desktop", "Default"));
                emulate
            }
            display => {
                let (width, height) = match display {
                    LaunchDisplay::Fit(dimensions) => dimensions,
                    _ => self.display_dimensions(),
                };
                let dimensions = format!("{width}x{height}");
                // Wine can reuse an existing desktop at its original size.
                let desktop = if (width, height) == DEFAULT_DISPLAY {
                    "Orbit".to_owned()
                } else {
                    format!("Orbit-{dimensions}")
                };
                operations.extend([
                    reg_sz(
                        r"HKCU\Software\Wine\Explorer\Desktops",
                        &desktop,
                        &dimensions,
                    ),
                    reg_sz(r"HKCU\Software\Wine\Explorer", "Desktop", &desktop),
                ]);
                false
            }
        };
        operations.push(reg_sz(
            r"HKCU\Software\Wine\X11 Driver",
            "EmulateModeset",
            if emulate { "y" } else { "n" },
        ));
        if self.graphics == GraphicsBackend::D3dmetal && self.upscaling {
            // NVIDIA's game-side NGX library looks here for the driver-side core.
            // An empty NGXCore key lets NVAPI/Reflex work while DLSS stays hidden.
            operations.push(reg_sz(
                r"HKLM\Software\NVIDIA Corporation\Global\NGXCore",
                "FullPath",
                r"C:\windows\system32",
            ));
        }
        operations
    }
}

fn fit_dimensions(monitor: Option<(u32, u32)>, height: u32) -> LaunchDisplay {
    let ratio = monitor
        .filter(|&(_, height)| height != 0)
        .map_or(16.0 / 9.0, |(width, height)| {
            f64::from(width) / f64::from(height)
        });
    let ratio = if (1.4..1.69).contains(&ratio) {
        16.0 / 10.0
    } else if (2.1..=2.5).contains(&ratio) {
        ratio
    } else {
        16.0 / 9.0
    };
    // Some renderers require an even width.
    let width = ((ratio * f64::from(height) / 2.0).round() as u32) * 2;
    LaunchDisplay::Fit((width, height))
}

/// Steam must stay silent: no tray icon, which Wine's explorer would turn into a
/// macOS menu-bar item.
pub fn hide_tray_icons() -> [String; 7] {
    [
        r"HKCU\Software\Wine\Explorer".into(),
        "/v".into(),
        "ShowSystray".into(),
        "/t".into(),
        "REG_DWORD".into(),
        "/d".into(),
        "0".into(),
    ]
}

fn reg_sz(key: &str, name: &str, data: &str) -> [String; 7] {
    [
        key.into(),
        "/v".into(),
        name.into(),
        "/t".into(),
        "REG_SZ".into(),
        "/d".into(),
        data.into(),
    ]
}

pub fn load_global(repo: &GameRepository) -> Result<CompatibilitySettings> {
    let mut settings = crate::modules::settings::use_cases::compatibility::GLOBAL
        .load(repo)
        .map_err(anyhow::Error::msg)?
        .unwrap_or_default();
    settings.normalize_display();
    Ok(settings)
}

pub fn save_global(repo: &GameRepository, settings: &CompatibilitySettings) -> Result<()> {
    save_global_in(&super::root(), repo, settings)
}

/// Testable core: which components count as installed depends on the component
/// root, so the validation input is explicit rather than the live app folder.
pub fn save_global_in(
    root: &Path,
    repo: &GameRepository,
    settings: &CompatibilitySettings,
) -> Result<()> {
    let actives = crate::modules::compatibility::use_cases::components::selections::load(repo)?;
    let selections =
        crate::modules::compatibility::use_cases::components::selections::resolve(root, &actives);
    let mut settings = settings.clone();
    settings.normalize_display();
    settings.validate()?;
    settings.graphics = settings.launch_graphics(&selections);
    settings.sanitize_for_engine();
    settings.validate_launchable(&selections)?;
    crate::modules::settings::use_cases::compatibility::GLOBAL
        .save(repo, &settings)
        .map_err(anyhow::Error::msg)?;
    Ok(())
}

pub fn resolve_profile(repo: &GameRepository, profile: &WineProfile) -> Result<WineProfile> {
    resolve_profile_in(&super::root(), repo, profile)
}

/// Testable core: the components root is explicit so a launch resolution can be
/// verified without touching the real application data directory.
pub fn resolve_profile_in(
    root: &Path,
    repo: &GameRepository,
    profile: &WineProfile,
) -> Result<WineProfile> {
    let mut settings = load_global(repo)?.merged(&profile.compatibility);
    settings.validate()?;
    let actives = crate::modules::compatibility::use_cases::components::selections::load(repo)?;
    let selections =
        crate::modules::compatibility::use_cases::components::selections::resolve(root, &actives);
    settings.graphics = settings.launch_graphics(&selections);
    settings.sanitize_for_engine();
    settings.validate_launchable(&selections)?;
    let mut resolved = profile.clone();
    resolved.effective = settings.clone();
    resolved.selections = selections;
    settings.apply_environment(&mut resolved.environment);
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::compatibility::use_cases::components::{ComponentKind, InstalledComponent};
    use std::fs;

    /// A manifest-only component install, mirroring `selections.rs` tests, so
    /// the launch resolver can find a fake GPTK payload without a real dmg.
    fn write_installed(root: &Path, id: &str, version: &str, installed_at: &str) {
        let dir = crate::modules::compatibility::use_cases::components::components_root(root)
            .join(id)
            .join(version);
        fs::create_dir_all(&dir).unwrap();
        let component = InstalledComponent {
            id: id.into(),
            version: version.into(),
            kind: ComponentKind::Gptk,
            path: dir.to_string_lossy().into_owned(),
            installed_at: installed_at.into(),
        };
        fs::write(
            dir.join("orbit-component.json"),
            serde_json::to_vec(&component).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn per_game_values_override_globals_without_mutating_defaults() {
        let global = CompatibilitySettings::default();
        let resolved = global.merged(&CompatibilityOverrides {
            synchronization: Some(Synchronization::Esync),
            metal_hud: Some(true),
            ..Default::default()
        });
        assert_eq!(resolved.synchronization, Synchronization::Esync);
        assert!(resolved.metal_hud);
        assert_eq!(global.synchronization, Synchronization::Msync);
    }

    #[test]
    fn fresh_install_defaults_turn_on_msync_avx_and_metalfx_on_gptk() {
        // A new database stores no settings row, so launch resolves the
        // built-in defaults. With Apple's GPTK package (4.0 beta 3) imported,
        // Automatic picks D3DMetal and the MSync, AVX, and MetalFX defaults
        // reach the game environment.
        let root =
            std::env::temp_dir().join(format!("orbit-settings-defaults-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        write_installed(&root, "gptk", "4.0 beta 3", "2026-11-12T00:00:00Z");
        let repo = GameRepository::open(&root.join("library.sqlite")).unwrap();
        let resolved = resolve_profile_in(&root, &repo, &WineProfile::default()).unwrap();
        assert_eq!(resolved.effective.graphics, GraphicsBackend::D3dmetal);
        assert!(resolved.selections["gptk"].ends_with("gptk/4.0 beta 3"));
        assert_eq!(resolved.environment.get("WINEMSYNC").unwrap(), "1");
        assert_eq!(resolved.environment.get("WINEESYNC").unwrap(), "0");
        assert_eq!(
            resolved.environment.get("ROSETTA_ADVERTISE_AVX").unwrap(),
            "1"
        );
        assert_eq!(
            resolved.environment.get("D3DM_ENABLE_METALFX").unwrap(),
            "1"
        );
        drop(repo);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn fresh_install_defaults_degrade_gracefully_without_gptk_or_dxmt() {
        // Nothing that reads MetalFX is installed yet, so launch sanitizes the
        // upscaling default off instead of failing, and the other defaults
        // still apply.
        let root = std::env::temp_dir().join(format!(
            "orbit-settings-defaults-bare-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        let repo = GameRepository::open(&root.join("library.sqlite")).unwrap();
        let resolved = resolve_profile_in(&root, &repo, &WineProfile::default()).unwrap();
        assert_eq!(resolved.effective.graphics, GraphicsBackend::Auto);
        assert!(!resolved.effective.upscaling);
        assert!(resolved.effective.avx);
        assert_eq!(resolved.environment.get("WINEMSYNC").unwrap(), "1");
        assert_eq!(
            resolved.environment.get("ROSETTA_ADVERTISE_AVX").unwrap(),
            "1"
        );
        drop(repo);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn stored_settings_missing_new_fields_inherit_the_fresh_defaults() {
        // A row saved by an older build without avx/upscaling keys must not
        // silently deserialize them as off.
        let root = std::env::temp_dir().join(format!(
            "orbit-settings-defaults-json-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        let repo = GameRepository::open(&root.join("library.sqlite")).unwrap();
        let partial = serde_json::json!({
            "graphics": "auto",
            "retinaMode": false,
            "metalHud": false,
            "upscaleRatio": 0,
            "frameGeneration": false,
            "frameGenerationVsync": false,
            "frameRateLimit": null,
            "dxmtNvidiaExtensions": false,
            "resolution": "auto",
            "resolutionWidth": 1920,
            "resolutionHeight": 1080,
        });
        repo.set_setting(
            crate::modules::settings::use_cases::compatibility::GLOBAL.key,
            &partial,
        )
        .unwrap();
        let settings = load_global(&repo).unwrap();
        assert_eq!(settings.synchronization, Synchronization::Msync);
        assert!(settings.avx);
        assert!(settings.upscaling);
        assert_eq!(settings.resolution, Resolution::Custom);
        assert_eq!(settings.resolution_width, 1920);
        assert_eq!(settings.resolution_height, 1080);
        assert!(!settings.retina_mode);
        drop(repo);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn sync_modes_are_exclusive_and_advanced_environment_wins() {
        let settings = CompatibilitySettings {
            synchronization: Synchronization::Esync,
            ..Default::default()
        };
        let mut environment = BTreeMap::from([("WINEMSYNC".into(), "custom".into())]);
        settings.apply_environment(&mut environment);
        assert_eq!(environment.get("WINEESYNC").unwrap(), "1");
        assert_eq!(environment.get("WINEMSYNC").unwrap(), "custom");
    }

    #[test]
    fn global_defaults_persist_and_game_overrides_resolve_at_launch() {
        let root = std::env::temp_dir().join(format!("orbit-settings-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let repo = GameRepository::open(&root.join("library.sqlite")).unwrap();
        let global = CompatibilitySettings {
            synchronization: Synchronization::Msync,
            metal_hud: true,
            ..Default::default()
        };
        save_global(&repo, &global).unwrap();
        let profile = WineProfile {
            compatibility: CompatibilityOverrides {
                metal_hud: Some(false),
                ..Default::default()
            },
            ..Default::default()
        };
        let resolved = resolve_profile(&repo, &profile).unwrap();
        assert_eq!(resolved.effective.synchronization, Synchronization::Msync);
        assert!(!resolved.effective.metal_hud);
        assert_eq!(resolved.environment.get("WINEESYNC").unwrap(), "0");
        assert_eq!(resolved.environment.get("WINEMSYNC").unwrap(), "1");
        assert!(profile.effective == CompatibilitySettings::default());
        let serialized = serde_json::to_string(&resolved).unwrap();
        assert!(!serialized.contains("effective"));
        drop(repo);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn automatic_graphics_applies_dxmt_options_when_dxmt_is_installed() {
        let mut settings = CompatibilitySettings {
            graphics: GraphicsBackend::Auto,
            upscaling: true,
            dxmt_nvidia_extensions: true,
            frame_rate_limit: Some(60),
            ..Default::default()
        };
        let selections = BTreeMap::from([("dxmt".into(), "/components/dxmt".into())]);
        settings.graphics = settings.launch_graphics(&selections);
        assert_eq!(settings.graphics, GraphicsBackend::Dxmt);
        let mut environment = BTreeMap::new();
        settings.apply_environment(&mut environment);
        assert_eq!(
            environment.get("DXMT_METALFX_SPATIAL_SWAPCHAIN").unwrap(),
            "1"
        );
        assert_eq!(environment.get("DXMT_ENABLE_NVEXT").unwrap(), "1");
        assert_eq!(
            environment.get("DXMT_CONFIG").unwrap(),
            "d3d11.preferredMaxFrameRate=60"
        );

        let wine = CompatibilitySettings {
            graphics: GraphicsBackend::Wine,
            upscaling: true,
            ..Default::default()
        };
        assert_eq!(wine.launch_graphics(&selections), GraphicsBackend::Wine);
    }

    #[test]
    fn automatic_graphics_prefers_gptk_then_dxmt_then_dxvk() {
        let auto = CompatibilitySettings {
            graphics: GraphicsBackend::Auto,
            ..Default::default()
        };
        let all = BTreeMap::from([
            ("gptk".into(), "/gptk".into()),
            ("dxmt".into(), "/dxmt".into()),
            ("dxvk".into(), "/dxvk".into()),
            ("moltenvk".into(), "/moltenvk".into()),
        ]);
        assert_eq!(auto.launch_graphics(&all), GraphicsBackend::D3dmetal);
        let dxmt = BTreeMap::from([("dxmt".into(), "/dxmt".into())]);
        assert_eq!(auto.launch_graphics(&dxmt), GraphicsBackend::Dxmt);
        let dxvk = BTreeMap::from([
            ("dxvk".into(), "/dxvk".into()),
            ("moltenvk".into(), "/moltenvk".into()),
        ]);
        assert_eq!(auto.launch_graphics(&dxvk), GraphicsBackend::Dxvk);
        let explicit = CompatibilitySettings {
            graphics: GraphicsBackend::Dxmt,
            ..Default::default()
        };
        assert_eq!(explicit.launch_graphics(&all), GraphicsBackend::Dxmt);
    }

    #[test]
    fn launch_drops_dxmt_only_options_when_the_engine_is_not_dxmt() {
        let mut settings = CompatibilitySettings {
            graphics: GraphicsBackend::Auto,
            dxmt_nvidia_extensions: true,
            upscaling: true,
            frame_rate_limit: Some(60),
            frame_generation: true,
            frame_generation_vsync: true,
            ..Default::default()
        };
        let selections = BTreeMap::new();
        settings.graphics = settings.launch_graphics(&selections);
        settings.sanitize_for_engine();
        assert_eq!(settings.graphics, GraphicsBackend::Auto);
        assert!(!settings.dxmt_nvidia_extensions);
        assert!(!settings.upscaling);
        assert!(settings.frame_rate_limit.is_none());
        assert!(!settings.frame_generation);
        assert!(!settings.frame_generation_vsync);
        settings.validate_launchable(&selections).unwrap();

        let mut wine = CompatibilitySettings {
            graphics: GraphicsBackend::Wine,
            dxmt_nvidia_extensions: true,
            ..Default::default()
        };
        wine.graphics = wine.launch_graphics(&selections);
        wine.sanitize_for_engine();
        assert!(!wine.dxmt_nvidia_extensions);
        wine.validate_launchable(&selections).unwrap();
    }

    #[test]
    fn resolve_profile_ignores_stale_dxmt_nvidia_when_dxmt_is_missing() {
        let root =
            std::env::temp_dir().join(format!("orbit-settings-nvidia-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let repo = GameRepository::open(&root.join("library.sqlite")).unwrap();
        let stale = CompatibilitySettings {
            graphics: GraphicsBackend::Auto,
            dxmt_nvidia_extensions: true,
            ..Default::default()
        };
        repo.set_setting(
            crate::modules::settings::use_cases::compatibility::GLOBAL.key,
            &serde_json::to_value(&stale).unwrap(),
        )
        .unwrap();
        let resolved = resolve_profile_in(&root, &repo, &WineProfile::default()).unwrap();
        assert_eq!(resolved.effective.graphics, GraphicsBackend::Auto);
        assert!(!resolved.effective.dxmt_nvidia_extensions);
        drop(repo);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn d3dmetal_dlss_registers_the_ngx_core_path() {
        let mut settings = CompatibilitySettings {
            graphics: GraphicsBackend::D3dmetal,
            upscaling: true,
            ..Default::default()
        };
        // Regression: GoW exposed Reflex but hid DLSS while NGXCore had no FullPath.
        let has_ngx_path = |operations: &[[String; 7]]| {
            operations.iter().any(|operation| {
                operation[0] == r"HKLM\Software\NVIDIA Corporation\Global\NGXCore"
                    && operation[2] == "FullPath"
                    && operation[6] == r"C:\windows\system32"
            })
        };
        assert!(has_ngx_path(&settings.registry_adds()));

        settings.upscaling = false;
        assert!(!has_ngx_path(&settings.registry_adds()));
        settings.upscaling = true;
        settings.graphics = GraphicsBackend::Dxmt;
        assert!(!has_ngx_path(&settings.registry_adds()));
    }

    #[test]
    fn d3dmetal_applies_frame_rate_limit_and_rejects_separate_frame_gen_flags() {
        let selections = BTreeMap::from([("gptk".into(), "/components/gptk".into())]);
        let mut settings = CompatibilitySettings {
            graphics: GraphicsBackend::Auto,
            upscaling: true,
            frame_rate_limit: Some(60),
            ..Default::default()
        };
        settings.graphics = settings.launch_graphics(&selections);
        settings.sanitize_for_engine();
        settings.validate_launchable(&selections).unwrap();
        assert_eq!(settings.graphics, GraphicsBackend::D3dmetal);
        assert_eq!(settings.frame_rate_limit, Some(60));
        let mut environment = BTreeMap::new();
        settings.apply_environment(&mut environment);
        assert_eq!(environment.get("D3DM_ENABLE_METALFX").unwrap(), "1");
        assert_eq!(environment.get("D3DM_MAX_FPS").unwrap(), "60");

        let mut custom = BTreeMap::from([("D3DM_MAX_FPS".into(), "120".into())]);
        settings.apply_environment(&mut custom);
        assert_eq!(custom.get("D3DM_MAX_FPS").unwrap(), "120");

        let mut fg = settings.clone();
        fg.frame_generation = true;
        let err = fg.validate_launchable(&selections).unwrap_err();
        assert!(err.to_string().contains("D3DMetal DLSS support"));
    }

    #[test]
    fn unsupported_and_legacy_display_modes_fall_back_to_1080p() {
        let settings = CompatibilitySettings {
            retina_mode: true,
            resolution: Resolution::Auto,
            resolution_width: 3840,
            resolution_height: 2160,
            ..Default::default()
        };
        let resolved = settings.merged(&CompatibilityOverrides {
            retina_mode: Some(true),
            resolution: Some(Resolution::Custom),
            resolution_width: Some(3840),
            resolution_height: Some(2160),
            ..Default::default()
        });
        assert!(!resolved.retina_mode);
        assert_eq!(resolved.resolution, Resolution::Custom);
        assert_eq!(resolved.resolution_width, 1920);
        assert_eq!(resolved.resolution_height, 1080);

        // Registry writes are the final launch boundary: even a stale profile
        // cannot re-enable Retina or select a larger automatic desktop.
        let operations = settings.registry_adds();
        assert_eq!(operations[1][5], "/d");
        assert_eq!(operations[1][6], "n");
        assert_eq!(operations[2][5], "/d");
        assert_eq!(operations[2][6], "1920x1080");
        assert_eq!(operations[3][6], "Orbit");
    }

    #[test]
    fn lower_display_presets_survive_save_and_reach_the_launch_registry() {
        let root =
            std::env::temp_dir().join(format!("orbit-display-settings-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let repo = GameRepository::open(&root.join("library.sqlite")).unwrap();
        let profile: WineProfile = serde_json::from_value(serde_json::json!({
            "executable": "/games/game.exe",
            "runtimePath": "/wine",
            "compatibility": {
                "retinaMode": true,
                "resolution": "custom",
                "resolutionWidth": 1920,
                "resolutionHeight": 1080
            }
        }))
        .unwrap();
        for (width, height, registry_size, desktop) in [
            (1600, 900, "1600x900", "Orbit-1600x900"),
            (1280, 720, "1280x720", "Orbit-1280x720"),
            (1920, 1080, "1920x1080", "Orbit"),
        ] {
            let settings = CompatibilitySettings {
                graphics: GraphicsBackend::Wine,
                resolution_width: width,
                resolution_height: height,
                ..Default::default()
            };
            save_global_in(&root, &repo, &settings).unwrap();
            let saved = load_global(&repo).unwrap();
            assert_eq!(
                (saved.resolution_width, saved.resolution_height),
                (width, height)
            );

            let resolved = resolve_profile_in(&root, &repo, &profile).unwrap();
            let operations = resolved.effective.registry_adds();
            assert_eq!(operations[1][6], "n");
            assert_eq!(operations[2][2], desktop);
            assert_eq!(operations[2][6], registry_size);
            assert_eq!(operations[3][2], "Desktop");
            assert_eq!(operations[3][6], desktop);
        }
        drop(repo);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn profiles_can_fit_the_monitor_or_leave_resolution_to_the_game() {
        let mut settings = CompatibilitySettings::default();
        settings.set_game_display(GameDisplay::Fit720p, Some((3024, 1964)), false);
        assert_eq!(settings.requested_fit(), Some((1152, 720)));
        settings.set_game_display(GameDisplay::Fit900p, Some((3440, 1440)), false);
        assert_eq!(settings.requested_fit(), Some((2150, 900)));
        settings.set_game_display(GameDisplay::Fit900p, Some((1920, 1080)), false);
        assert_eq!(settings.requested_fit(), Some((1600, 900)));
        settings.use_fitted_mode((1600, 900));
        assert_eq!(settings.registry_adds()[2][6], "1600x900");
        settings.set_game_display(GameDisplay::Fit720p, Some((3024, 1964)), true);
        assert_eq!(settings.requested_fit(), None);
        let registry = settings.registry_adds();
        assert_eq!(registry[2][2], "Desktop");
        assert_eq!(registry[2][6], "Default");
        assert!(!registry
            .iter()
            .any(|op| op[2] == "EmulateModeset" && op[6] == "y"));
    }

    #[test]
    fn every_prefix_keeps_steam_out_of_the_menu_bar() {
        // Wine's explorer turns tray icons (Steam's) into macOS menu-bar items.
        let operations = CompatibilitySettings::default().registry_adds();
        assert_eq!(operations[0], hide_tray_icons());
        assert_eq!(
            hide_tray_icons(),
            [
                r"HKCU\Software\Wine\Explorer",
                "/v",
                "ShowSystray",
                "/t",
                "REG_DWORD",
                "/d",
                "0"
            ]
            .map(String::from)
        );
    }
}
