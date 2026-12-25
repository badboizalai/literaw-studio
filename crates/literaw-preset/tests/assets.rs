//! SPEC-L01 AC-L01-12: pack LUT asset import.
#![allow(clippy::unwrap_used)]

use literaw_core::library::luts::LutLibrary;
use literaw_io::lut::{LutInputSpace, LutRecord, lutbin};
use literaw_preset::{LutAssetError, PresetFile, import_lut_asset, load_preset};
use serde_json::json;

const CUBE: &[u8] = b"LUT_1D_SIZE 2\n0 0 0\n1 1 1\n";

const CUBE_SHA256: &str = "71a4b822c702424a0d1d77d02abad109f0bc5ee5652b0a60c15656f58691fdd8";

fn preset(file: &str, sha256: &str) -> PresetFile {
    load_preset(
        &serde_json::to_vec(&json!({
            "schema_version": 1,
            "id": "embedded_lut",
            "version": "1.0.0",
            "name": {"vi": "LUT"},
            "amount_default": 100,
            "groups": ["look", "tone"],
            "params_schema_version": 2,
            "params": {"look": {"lut_id": "pack_lut", "amount": 70}, "tone": {"contrast": 15}},
            "assets": {"lut": {
                "file": file, "sha256": sha256,
                "license": "CC0-1.0"
            }}
        }))
        .unwrap(),
    )
    .unwrap()
    .file
}

// TC-INT-PRESET-006
#[test]
fn imports_once_and_rewrites_the_overlay() {
    let dir = tempfile::tempdir().unwrap();
    let library = LutLibrary::open(dir.path()).unwrap();
    let mut first = preset("assets/first.cube", CUBE_SHA256);
    let mut second = preset("assets/second.CUBE", CUBE_SHA256);
    second.params.as_object_mut().unwrap().remove("look");

    let id = import_lut_asset(&mut first, CUBE, &library)
        .unwrap()
        .unwrap();
    assert!(id.starts_with("u_"));
    assert_eq!(id.len(), 18);
    assert_eq!(
        import_lut_asset(&mut second, CUBE, &library).unwrap(),
        Some(id.clone())
    );
    assert_eq!(first.params["look"], json!({"lut_id": id, "amount": 70}));
    assert_eq!(first.params["tone"]["contrast"], 15);
    assert_eq!(second.params["look"], json!({"lut_id": id}));

    let records = library.list().unwrap();
    assert_eq!(records.len(), 1);
    let record: LutRecord = serde_json::from_value(records[0].clone()).unwrap();
    assert_eq!(record.id, id);
    assert_eq!(record.size1d, Some(2));
    assert_eq!(record.input_space, LutInputSpace::DisplaySrgb);
    let (_, space) = lutbin::decode(&library.read_lutbin(&id).unwrap()).unwrap();
    assert_eq!(space, record.input_space);
    assert!(library.remove(&id).unwrap());
    assert!(!library.lutbin_path(&id).exists());
    assert_eq!(first.params["look"]["lut_id"], id);
}

// TC-INT-PRESET-006
#[test]
fn rejects_bad_hash_hald_and_invalid_cube_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let library = LutLibrary::open(dir.path()).unwrap();
    let mut wrong = preset("assets/look.cube", CUBE_SHA256);
    let original = wrong.clone();
    assert!(matches!(
        import_lut_asset(&mut wrong, b"LUT_1D_SIZE 2\n0 0 0\n0 0 0\n", &library),
        Err(LutAssetError::HashMismatch)
    ));
    assert_eq!(wrong, original);

    let mut hald = preset("assets/look.png", CUBE_SHA256);
    let original = hald.clone();
    assert!(matches!(
        import_lut_asset(&mut hald, CUBE, &library),
        Err(LutAssetError::UnsupportedFormat)
    ));
    assert_eq!(hald, original);

    let malformed = b"LUT_3D_SIZE 33\n";
    let mut invalid = preset(
        "assets/look.cube",
        "266b9c2e768dde664313094c63c85778f29ad203d3c49da5b2887c929807cd12",
    );
    let original = invalid.clone();
    assert!(matches!(
        import_lut_asset(&mut invalid, malformed, &library),
        Err(LutAssetError::InvalidCube(_))
    ));
    assert_eq!(invalid, original);
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
}
