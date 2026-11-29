use crate::models::GameProvider;
use crate::modules::library::ports::provider::Provider;
use crate::modules::library::ports::source::GameImporter;
use crate::modules::library::structs::adapters::NativeProvider;

use crate::modules::library::structs::adapters::NativeAppImporter;

impl Provider for NativeProvider {
    fn id(&self) -> GameProvider {
        GameProvider::Native
    }

    fn label(&self) -> &'static str {
        "macOS Applications"
    }

    fn detector(&self) -> Option<Box<dyn GameImporter>> {
        Some(Box::new(NativeAppImporter::new()))
    }
}
