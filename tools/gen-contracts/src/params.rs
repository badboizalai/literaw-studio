//! `params.schema.json` from `literaw-core::params` (REQ-P02-01, T-P02-02).
use std::{fs, path::Path};

const SCHEMA: &str = "specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json";

pub(crate) fn export(root: &Path) -> std::io::Result<()> {
    let path = root.join(SCHEMA);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, literaw_core::params::params_schema_json())
}
