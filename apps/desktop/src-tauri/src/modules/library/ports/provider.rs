//! The provider port: every per-provider decision Orbit's core makes.
//!
//! A new provider implements [`Provider`] (overriding only what differs from
//! the defaults) and is registered in `crate::modules::library::adapters`.
use crate::modules::library::structs::ports::{ProcessTracking, ANY_METADATA_PLATFORM};
use std::path::PathBuf;

use crate::database::GameRepository;
use crate::models::{Game, GameContentSummary, GameProvider};
use crate::modules::launching::ports::session::WineHost;
use crate::modules::library::ports::source::GameImporter;

pub trait Provider: Send + Sync {
    fn id(&self) -> GameProvider;

    /// Name shown in Settings → Import.
    fn label(&self) -> &'static str;

    /// An importer with default options, used only to tell whether the
    /// provider is present on this Mac. `None` hides it from detection.
    fn detector(&self) -> Option<Box<dyn GameImporter>> {
        None
    }

    /// The process followed when a launch returns no pid.
    fn process_tracking(&self) -> Option<ProcessTracking> {
        None
    }

    /// macOS process names to move onto Orbit's screen after launch. `None`
    /// derives them from the launch configuration.
    fn screen_watchers(&self, _game: &Game) -> Option<Vec<String>> {
        None
    }

    /// The Wine binary this provider's games must play with, replacing the
    /// stored one (the stored path may predate an Orbit Wine update).
    fn play_runtime(&self, _repo: &GameRepository, _game: &Game) -> Option<PathBuf> {
        None
    }

    /// A provider that runs the Wine session inside its own client.
    fn wine_host(&self, _game: &Game) -> Option<&'static dyn WineHost> {
        None
    }

    /// `source_id` holds a Steam app id (used for store metadata and artwork).
    fn source_is_steam_app_id(&self, _game: &Game) -> bool {
        false
    }

    /// TheGamesDB platform ids for a game whose platform is unknown.
    fn metadata_platform_ids(&self) -> &'static [i64] {
        ANY_METADATA_PLATFORM
    }

    /// Metadata enrichment may replace the stored title.
    fn may_retitle(&self, _game: &Game) -> bool {
        false
    }

    /// Version, DLC and update summaries for the Home screen.
    fn content_summaries(
        &self,
        _repo: &GameRepository,
        _games: &[Game],
    ) -> Result<Vec<GameContentSummary>, String> {
        Ok(Vec::new())
    }
}
