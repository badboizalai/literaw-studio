//! `settings.json` v2 (SPEC-U09): types, schema and v1 migration.

mod migrate;
mod types;

pub use migrate::{MigrateError, migrate_file, migrate_v1};
pub use types::*;
