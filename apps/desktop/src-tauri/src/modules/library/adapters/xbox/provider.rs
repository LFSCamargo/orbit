use crate::models::GameProvider;
use crate::modules::library::ports::provider::Provider;
use crate::modules::library::structs::adapters::XboxProvider;

impl Provider for XboxProvider {
    fn id(&self) -> GameProvider {
        GameProvider::Xcloud
    }

    fn label(&self) -> &'static str {
        "Xbox Cloud Gaming"
    }
}
