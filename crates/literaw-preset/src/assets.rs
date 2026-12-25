//! SPEC-L01 REQ-L01-20: import a preset's embedded LUT into the P08 library.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::path::Path;

use literaw_core::library::luts::{LutLibrary, LutLibraryError, lut_id};
use literaw_io::lut::{LutInputSpace, LutKind, LutRecord, LutSourceFormat, cube, lutbin};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::PresetFile;

#[derive(Debug, thiserror::Error)]
pub enum LutAssetError {
    #[error("embedded LUT is not a .cube")]
    UnsupportedFormat,
    #[error("embedded LUT SHA-256 mismatch")]
    HashMismatch,
    #[error("invalid embedded .cube: {0}")]
    InvalidCube(String),
    #[error("invalid embedded LUT input space")]
    InvalidInputSpace,
    #[error("invalid preset look overlay")]
    InvalidOverlay,
    #[error("could not encode embedded LUT record: {0}")]
    Record(#[from] serde_json::Error),
    #[error(transparent)]
    Library(#[from] LutLibraryError),
}

/// Imports the bytes for `preset.assets.lut.file` after the pack caller has resolved that entry.
/// Returns the library id and sets `params.look.lut_id`, or returns `None` for a preset with no LUT.
/// The overlay is updated only after the library import succeeds.
///
/// # Errors
/// Returns an error for invalid asset metadata, content, overlay, or a failed library write.
pub fn import_lut_asset(
    preset: &mut PresetFile,
    src: &[u8],
    library: &LutLibrary,
) -> Result<Option<String>, LutAssetError> {
    let Some(asset) = &preset.assets.lut else {
        return Ok(None);
    };
    let path = Path::new(&asset.file);
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cube"))
    {
        return Err(LutAssetError::UnsupportedFormat);
    }
    let mut sha256 = String::with_capacity(64);
    for byte in Sha256::digest(src) {
        let _ = write!(sha256, "{byte:02x}");
    }
    if sha256 != asset.sha256 {
        return Err(LutAssetError::HashMismatch);
    }
    let input_space = match asset.input_space.as_deref() {
        None | Some("display_srgb") => LutInputSpace::DisplaySrgb,
        Some("display_rec709_g24") => LutInputSpace::DisplayRec709G24,
        Some("scene_log_literaw") => LutInputSpace::SceneLogLiteraw,
        Some(_) => return Err(LutAssetError::InvalidInputSpace),
    };
    if !preset.params.is_object()
        || preset
            .params
            .get("look")
            .is_some_and(|look| !look.is_object())
    {
        return Err(LutAssetError::InvalidOverlay);
    }

    let lut =
        lutbin::normalize(cube::parse(src).map_err(|e| LutAssetError::InvalidCube(e.to_string()))?);
    let bin = lutbin::encode(&lut, input_space)
        .ok_or_else(|| LutAssetError::InvalidCube("empty LUT".into()))?;
    let record = LutRecord {
        id: lut_id(&bin),
        name: path
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or(&asset.file)
            .to_owned(),
        kind: match (&lut.shaper, &lut.lut3d) {
            (Some(_), Some(_)) => LutKind::Shaper3d,
            (Some(_), None) => LutKind::Lut1d,
            _ => LutKind::Lut3d,
        },
        size3d: lut.lut3d.as_ref().map(|l| l.size),
        size1d: lut.shaper.as_ref().map(|l| l.size),
        input_space,
        source_format: LutSourceFormat::Cube,
        builtin: false,
        imported_at: None,
        license_note: Some(asset.license.clone()),
    };
    let record = serde_json::to_value(record)?;
    let (id, _) = library.import(&bin, src, |_| record)?;
    preset.params["look"]["lut_id"] = Value::String(id.clone());
    Ok(Some(id))
}
