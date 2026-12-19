//! SPEC-P13 sidecar `<image>.literaw.json`: document types, migrations, schema and atomic writes.
mod doc;
mod history;
mod load;
mod migrate;
mod schema;
mod write;

pub use doc::*;
pub use history::{ParamChangeLite, PatchError, apply_ops, inverse_ops, ops_from_change};
pub use load::{LoadWarning, Loaded, MAX_SIDECAR_BYTES, load};
pub use migrate::*;
pub use schema::{SIDECAR_SCHEMA_JSON, SIDECAR_SCHEMA_VERSION};
pub use write::{
    ORPHAN_TMP_AGE, SIDECAR_SUFFIX, WriteReport, backup_path, sidecar_path, sweep_temp,
    write_atomic,
};
