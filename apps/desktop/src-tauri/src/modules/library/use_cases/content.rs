//! Version, DLC and update summaries for the Home screen, from every provider.
use std::collections::HashMap;

use crate::database::GameRepository;
use crate::models::{GameContentSummary, HomeContentInventory};
use crate::modules::library::adapters as registry;

pub fn build_home_content_inventory(repo: &GameRepository) -> Result<HomeContentInventory, String> {
    let games = repo.list_games().map_err(|error| error.to_string())?;
    let mut summaries = HashMap::new();
    for provider in registry::all() {
        for summary in provider.content_summaries(repo, &games)? {
            summaries.insert(summary.game_id.clone(), summary);
        }
    }

    let mut summaries: Vec<GameContentSummary> = summaries.into_values().collect();
    summaries.sort_by(|a, b| a.game_id.cmp(&b.game_id));

    Ok(HomeContentInventory { summaries })
}
