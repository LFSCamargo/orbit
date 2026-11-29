use crate::modules::compatibility::adapters::gptk::homebrew::GptkFormula;
use crate::modules::compatibility::adapters::wine::{
    self as runtimes,
    detection::{self, WineInstallation},
};
use crate::modules::compatibility::use_cases::components::{ComponentSpec, InstalledComponent};
use crate::modules::settings::use_cases::compatibility::WINE_RUNTIME;
use crate::AppState;
use tauri::{ipc::Channel, AppHandle, Manager};

#[tauri::command]
pub async fn windows_compatibility() -> Result<runtimes::manager::CompatibilityStatus, String> {
    tauri::async_runtime::spawn_blocking(|| Ok(runtimes::manager::status(&runtimes::root())))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_windows_compatibility(
    app: AppHandle,
    on_progress: Channel<runtimes::manager::SetupProgress>,
) -> Result<WineInstallation, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = runtimes::manager::install(&runtimes::root(), |update| {
            let _ = on_progress.send(update);
        })
        .map_err(|e| format!("{e:#}"))?;
        WINE_RUNTIME.save(&*app.state::<AppState>().repo, &runtime.path)?;
        Ok(runtime)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The installed Orbit Wine Play uses, and whether its base container is ready.
#[tauri::command]
pub async fn orbit_wine_status() -> Result<Option<runtimes::orbit_wine::OrbitWineStatus>, String> {
    tauri::async_runtime::spawn_blocking(|| runtimes::orbit_wine::status(&runtimes::root()))
        .await
        .map_err(|e| e.to_string())
}

/// A newer Orbit Wine build to offer, with its release notes, if any. `None`
/// too when Orbit Wine is not installed (onboarding installs it) or the
/// person chose to keep their build over this one.
#[tauri::command]
pub async fn orbit_wine_update(
    app: AppHandle,
) -> Result<Option<runtimes::orbit_wine_update::OrbitWineUpdate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        runtimes::orbit_wine_update::check(&app.state::<AppState>().repo, &runtimes::root())
            .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Keep the installed Orbit Wine: `version` is not offered again.
#[tauri::command]
pub fn skip_orbit_wine_update(app: AppHandle, version: String) -> Result<(), String> {
    runtimes::orbit_wine_update::skip(&app.state::<AppState>().repo, &version)
        .map_err(|e| format!("{e:#}"))
}

/// Installs the newest published Orbit Wine and prepares its base container,
/// then makes it the default Wine.
#[tauri::command]
pub async fn install_orbit_wine(
    app: AppHandle,
    on_progress: Channel<runtimes::manager::SetupProgress>,
) -> Result<runtimes::orbit_wine::OrbitWineStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = runtimes::root();
        let release = runtimes::orbit_wine::latest_release().map_err(|e| format!("{e:#}"))?;
        runtimes::orbit_wine::install(&root, &release, |update| {
            let _ = on_progress.send(update);
        })
        .map_err(|e| format!("{e:#}"))?;
        let status = runtimes::orbit_wine::prepare_container(&root, |update| {
            let _ = on_progress.send(update);
        })
        .map_err(|e| format!("{e:#}"))?;
        WINE_RUNTIME.save(&*app.state::<AppState>().repo, &status.path)?;
        Ok(status)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Published and installed Orbit Wine builds, and which one Play uses. Offline,
/// the installed builds are still listed with the reason in `error`.
#[tauri::command]
pub async fn orbit_wine_versions(
    app: AppHandle,
) -> Result<runtimes::orbit_wine_selection::OrbitWineVersions, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = runtimes::root();
        let state = app.state::<AppState>();
        let installed = runtimes::wine_capabilities::installed_versions(&root);
        let active = runtimes::orbit_wine_selection::play_loader(&state.repo, &root)
            .and_then(|loader| runtimes::orbit_wine::version_of(&loader));
        let (published, error) =
            match runtimes::orbit_wine::published_releases(runtimes::orbit_wine::PUBLISHED_LIMIT) {
                Ok(published) => (published, None),
                Err(error) => (Vec::new(), Some(format!("{error:#}"))),
            };
        Ok(runtimes::orbit_wine_selection::OrbitWineVersions {
            versions: runtimes::orbit_wine_selection::versions(
                &published,
                &installed,
                active.as_deref(),
            ),
            error,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Makes an installed Orbit Wine build the one games play with.
#[tauri::command]
pub async fn select_orbit_wine(app: AppHandle, version: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        switch_orbit_wine(&app.state::<AppState>(), &runtimes::root(), &version)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Installs one published Orbit Wine build, prepares its base container and
/// makes it the one games play with.
#[tauri::command]
pub async fn install_orbit_wine_version(
    app: AppHandle,
    version: String,
    on_progress: Channel<runtimes::manager::SetupProgress>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        ensure_no_game(&state)?;
        let root = runtimes::root();
        let release = runtimes::orbit_wine::release_for(&version).map_err(|e| format!("{e:#}"))?;
        runtimes::orbit_wine::install(&root, &release, |update| {
            let _ = on_progress.send(update);
        })
        .map_err(|e| format!("{e:#}"))?;
        let loader = runtimes::wine_capabilities::crossover_at(&root, &release.version)
            .ok_or("The installed Orbit Wine could not be found")?;
        runtimes::orbit_wine::prepare_container_at(&root, &loader, |update| {
            let _ = on_progress.send(update);
        })
        .map_err(|e| format!("{e:#}"))?;
        switch_orbit_wine(&state, &root, &release.version)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A running game holds a wineserver of the current build; another build
/// cannot join it.
fn ensure_no_game(state: &AppState) -> Result<(), String> {
    if state.sessions.get_active().is_some() || state.sessions.is_launching() {
        return Err("Quit the running game before changing Orbit Wine".into());
    }
    Ok(())
}

/// Choose the build, make it the default Wine, and stop Steam clients the old
/// build left running: a client on another build's wineserver cannot host the
/// next game.
fn switch_orbit_wine(
    state: &AppState,
    root: &std::path::Path,
    version: &str,
) -> Result<(), String> {
    ensure_no_game(state)?;
    let before = runtimes::orbit_wine_selection::play_loader(&state.repo, root);
    let loader = runtimes::orbit_wine_selection::select(&state.repo, root, version)
        .map_err(|e| format!("{e:#}"))?;
    WINE_RUNTIME.save(&*state.repo, &loader.to_string_lossy().into_owned())?;
    if before.as_deref() != Some(loader.as_path()) {
        crate::modules::clients::use_cases::release::release_idle("steam-windows", None);
    }
    Ok(())
}

#[tauri::command]
pub async fn compatibility_catalog(
    force_refresh: bool,
) -> Result<runtimes::catalog::CompatibilityCatalog, String> {
    if !runtimes::manager::supported() {
        return Err("The compatibility catalog is only available on macOS".into());
    }
    Ok(runtimes::catalog::catalog(force_refresh).await)
}

#[tauri::command]
pub fn compatibility_settings(
    app: AppHandle,
) -> Result<runtimes::settings::CompatibilitySettings, String> {
    runtimes::settings::load_global(&app.state::<AppState>().repo).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn update_compatibility_settings(
    app: AppHandle,
    settings: runtimes::settings::CompatibilitySettings,
) -> Result<runtimes::settings::CompatibilitySettings, String> {
    runtimes::settings::save_global(&app.state::<AppState>().repo, &settings)
        .map_err(|e| format!("{e:#}"))?;
    runtimes::settings::load_global(&app.state::<AppState>().repo).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn detect_runtimes(app: AppHandle) -> Result<Vec<WineInstallation>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let custom = WINE_RUNTIME.load_lossy(&*app.state::<AppState>().repo)?;
        Ok(detection::detect(custom.as_deref()))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn register_wine_runtime(
    app: AppHandle,
    path: String,
) -> Result<WineInstallation, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let runtime =
            detection::probe(std::path::Path::new(&path)).map_err(|e| format!("{e:#}"))?;
        WINE_RUNTIME.save(&*app.state::<AppState>().repo, &runtime.path)?;
        Ok(runtime)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn install_component(
    _app: AppHandle,
    spec: ComponentSpec,
    on_progress: Channel<runtimes::manager::SetupProgress>,
) -> Result<InstalledComponent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::use_cases::components::install(
            &runtimes::root(),
            spec,
            |update| {
                let _ = on_progress.send(update);
            },
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn component_status() -> Result<Vec<InstalledComponent>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        crate::modules::compatibility::use_cases::components::installed_components(
            &runtimes::root(),
        )
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_gptk_via_homebrew(
    formula: GptkFormula,
    on_progress: Channel<String>,
) -> Result<InstalledComponent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::adapters::gptk::homebrew::install_gptk(
            &runtimes::root(),
            &formula,
            |update| {
                let _ = on_progress.send(update.into());
            },
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_local_gptk_package(
    path: String,
    on_progress: Channel<runtimes::manager::SetupProgress>,
) -> Result<InstalledComponent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::adapters::gptk::local::import(
            &runtimes::root(),
            std::path::Path::new(&path),
            |update| {
                let _ = on_progress.send(update);
            },
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn register_component_path(
    id: String,
    version: String,
    path: String,
) -> Result<InstalledComponent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::use_cases::components::register(
            &runtimes::root(),
            id,
            version,
            std::path::PathBuf::from(path),
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn active_components(
    app: AppHandle,
) -> Result<
    crate::modules::compatibility::use_cases::components::selections::ActiveComponents,
    String,
> {
    let actives = tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::use_cases::components::selections::load(
            &app.state::<AppState>().repo,
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(actives)
}

#[tauri::command]
pub async fn component_views(
    app: AppHandle,
) -> Result<crate::modules::compatibility::use_cases::components::selections::ComponentViews, String>
{
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::use_cases::components::selections::load_views(
            &app.state::<AppState>().repo,
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_component_view(
    app: AppHandle,
    group: String,
    key: String,
) -> Result<crate::modules::compatibility::use_cases::components::selections::ComponentViews, String>
{
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::use_cases::components::selections::set_view(
            &app.state::<AppState>().repo,
            &group,
            &key,
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_active_component(
    app: AppHandle,
    component: String,
    version: String,
) -> Result<
    crate::modules::compatibility::use_cases::components::selections::ActiveComponents,
    String,
> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::modules::compatibility::use_cases::components::selections::set_active(
            &app.state::<AppState>().repo,
            &runtimes::root(),
            &component,
            &version,
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn runtime_diagnostics(app: AppHandle, game_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if app
            .state::<AppState>()
            .repo
            .get_game(&game_id)
            .map_err(|e| e.to_string())?
            .is_none()
        {
            return Err("Game not found".into());
        }
        let dir = runtimes::prefix::game_directory(&runtimes::root(), &game_id)
            .map_err(|e| e.to_string())?;
        let path = dir.join("latest.log");
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err("Invalid diagnostic path".into());
        }
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut file) = std::fs::File::open(path) else {
            return Ok("No runtime log yet. Launch this game to capture diagnostics.".into());
        };
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(32768)))
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(32768)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}
