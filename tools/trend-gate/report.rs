//! Pending inventory for the public checkout. Real image evidence stays in the QA store.
use std::{collections::BTreeMap, fs, path::Path};

use literaw_core::params::{DevelopParams, SourceKind};
use literaw_preset::{PresetError, PresetFile, load_preset};
use serde_json::{Value, json};

use super::render::apply_amount;

#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Preset(#[from] PresetError),
    #[error("duplicate candidate id {0}")]
    Duplicate(String),
}

pub struct Candidate {
    file: PresetFile,
    fingerprint: String,
}

pub fn read_candidates(dir: &Path) -> Result<BTreeMap<String, Candidate>, InventoryError> {
    let mut candidates = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .ends_with(".literaw-preset.json")
        {
            continue;
        }
        let bytes = fs::read(entry.path())?;
        let file = load_preset(&bytes)?.file;
        let fingerprint = blake3::hash(&bytes).to_string();
        let id = file.id.clone();
        if candidates
            .insert(id.clone(), Candidate { file, fingerprint })
            .is_some()
        {
            return Err(InventoryError::Duplicate(id));
        }
    }
    Ok(candidates)
}

pub fn inventory(candidates: &BTreeMap<String, Candidate>, manifest: &Value) -> Value {
    let baseline = DevelopParams::defaults_for(SourceKind::Raw);
    let rows: serde_json::Map<_, _> = candidates
        .iter()
        .map(|(id, candidate)| {
            let file = &candidate.file;
            let mut row = json!({
                "fingerprint": candidate.fingerprint,
                "amounts": [file.amount_default, 150],
                "machine": "pending",
                "bap": "pending",
            });
            if let Err(error) = apply_amount(file, &baseline, file.amount_default, true) {
                row["blocked_by"] = json!(error.to_string());
            }
            (id.clone(), row)
        })
        .collect();
    json!({
        "schema_version": 1,
        "fingerprint_algorithm": "blake3-file-bytes",
        "dataset_version": manifest["dataset_version"],
        "manifest_hash": manifest["manifest_hash"],
        "reason": "BLK-002",
        "render_config": "cpu-develop-n18-srgb-float-v1",
        "candidates": rows,
    })
}
