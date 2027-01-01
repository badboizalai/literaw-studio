//! Trend preset converter and validator (SPEC-L04 T-L04-08).

pub mod catalog;
pub mod convert;
pub mod validate;

use std::fs;
use std::path::Path;

use thiserror::Error;

pub use convert::build_all_candidates;
pub use validate::{FORBIDDEN_TERMS, find_forbidden_terms, validate_candidate};

/// Errors returned while converting or validating trend preset candidates.
#[derive(Debug, Error)]
pub enum PackBuildError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("validation failed: {0}")]
    Validation(String),
}

/// Generates and validates all 40 candidate `.literaw-preset.json` files into
/// `content/trend/presets/`.
///
/// # Errors
/// Returns [`PackBuildError`] if conversion, validation, or file writing fails.
pub fn write_all_candidates(repo_root: &Path) -> Result<usize, PackBuildError> {
    let candidates = build_all_candidates(repo_root)?;
    let out_dir = repo_root.join("content/trend/presets");
    fs::create_dir_all(&out_dir)?;

    for preset in &candidates {
        validate_candidate(preset)?;
        let path = out_dir.join(format!("{}.literaw-preset.json", preset.id));
        let mut json = serde_json::to_string_pretty(preset)?;
        json.push('\n');
        fs::write(path, json)?;
    }
    Ok(candidates.len())
}
