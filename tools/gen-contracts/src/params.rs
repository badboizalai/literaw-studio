//! `params.schema.json` from `literaw-core::params` (REQ-P02-01, T-P02-02).
use literaw_core::params::{SourceKind, param_catalog};
use std::{fs, path::Path};

const SCHEMA: &str = "specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json";

pub(crate) fn export(root: &Path) -> std::io::Result<()> {
    let path = root.join(SCHEMA);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, literaw_core::params::params_schema_json())?;

    // UI test fixtures (T-U03-01): exactly what `dev_param_catalog` returns per source kind.
    let fixtures = root.join("ui/tests/fixtures");
    fs::create_dir_all(&fixtures)?;
    for (name, kind) in [("raw", SourceKind::Raw), ("rgb", SourceKind::Rgb)] {
        let json = serde_json::to_string_pretty(&param_catalog(kind))?;
        fs::write(
            fixtures.join(format!("param_catalog.{name}.json")),
            json + "\n",
        )?;
    }
    Ok(())
}
