//! SPEC-P13 sidecar `<image>.literaw.json`: document types, migrations and schema.
mod doc;
mod migrate;
mod schema;

pub use doc::*;
pub use migrate::*;
pub use schema::{SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION};
