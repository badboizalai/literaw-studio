//! `mask.schema.json` from `literaw-core::params::mask` (REQ-M01-01, T-M01-01).
use std::{fs, path::Path};

const SCHEMA: &str = "specs/features/SPEC-M01-mask-engine/contracts/mask.schema.json";

pub(crate) fn export(root: &Path) -> std::io::Result<()> {
    fs::write(
        root.join(SCHEMA),
        literaw_core::params::mask::mask_schema_json(),
    )
}
