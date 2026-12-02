#[derive(Clone, Debug, Default)]
pub struct LaunchContext {
    #[cfg(target_os = "macos")]
    pub orbit_screen: Option<crate::platform::macos::OrbitScreenPlacement>,
}

impl LaunchContext {
    pub fn from_app(app: &tauri::AppHandle) -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                orbit_screen: crate::platform::macos::OrbitScreenPlacement::from_orbit_app(app),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = app;
            Self
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn configure_wine_display(
        &self,
        app: &tauri::AppHandle,
        game: &crate::models::Game,
        profile: &mut crate::modules::compatibility::adapters::wine::WineProfile,
    ) -> Option<crate::platform::macos::display_fit::DisplayFit> {
        use crate::platform::macos::display_fit::{orbit_display, DisplayFit};

        let game_controls_resolution = (game.provider == crate::models::GameProvider::Steam
            && game.source_id.as_deref() == Some("730"))
            || profile
                .executable
                .rsplit(['/', '\\'])
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("cs2.exe"));
        let monitor = self
            .orbit_screen
            .as_ref()
            .map(|screen| (screen.width, screen.height));
        profile.effective.set_game_display(
            profile.compatibility.game_display.unwrap_or_default(),
            monitor,
            game_controls_resolution,
        );
        let requested = profile.effective.requested_fit()?;
        if let Some((mut fit, dimensions)) =
            orbit_display(app).and_then(|id| DisplayFit::select(id, requested))
        {
            // Apply while Orbit is foreground, before the game can enter fullscreen.
            if fit.set_active(true) {
                profile.effective.use_fitted_mode(dimensions);
                return Some(fit);
            }
        }
        profile.effective.fall_back_to_fullscreen_scaling();
        None
    }

    #[cfg(target_os = "macos")]
    pub fn spawn_fullscreen_watcher(&self, process_name: &str) {
        if let Some(placement) = &self.orbit_screen {
            crate::platform::macos::spawn_app_fullscreen_watcher(process_name, placement.clone());
        }
    }

    #[cfg(target_os = "macos")]
    pub fn spawn_fullscreen_watchers<'a, I>(&self, process_names: I)
    where
        I: IntoIterator<Item = &'a str>,
    {
        for process_name in process_names {
            self.spawn_fullscreen_watcher(process_name);
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn spawn_fullscreen_watcher(&self, _process_name: &str) {}

    #[cfg(not(target_os = "macos"))]
    pub fn spawn_fullscreen_watchers<'a, I>(&self, _process_names: I)
    where
        I: IntoIterator<Item = &'a str>,
    {
    }
}
