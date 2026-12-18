//! SPEC-P13 sidecar `<image>.literaw.json`: document types and schema.
mod doc;
mod schema;

pub use doc::*;
pub use schema::{SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION};
