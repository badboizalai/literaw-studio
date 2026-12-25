//! `settings.json` v2 (SPEC-U09): types, schema, v1 migration and store.

mod migrate;
mod store;
mod types;

pub use migrate::{MigrateError, migrate_file, migrate_v1};
pub use store::{SettingsStore, StoreError};
pub use types::*;
