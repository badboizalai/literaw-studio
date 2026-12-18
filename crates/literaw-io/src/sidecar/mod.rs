//! SPEC-P13 sidecar `<image>.literaw.json`: document types, schema and migrations.
mod doc;
mod migrate;
mod schema;

pub use doc::*;
pub use migrate::{MigrateError, migrate_v1_to_v2, migrate_v1_to_v2_rating};
pub use schema::{SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION};
