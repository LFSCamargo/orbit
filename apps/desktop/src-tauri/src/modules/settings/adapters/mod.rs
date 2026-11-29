//! Settings store adapters: SQLite for the app, memory for tests.
#[cfg(test)]
pub mod memory;
pub mod sqlite;
