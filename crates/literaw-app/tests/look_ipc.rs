//! TC-INT-PRF-002 qua IPC (T-P08-12): cùng nội dung ⇒ cùng id; list/remove/export `.cube`.
//! REQ-P08-13, AC-P08-09.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use literaw_app::ipc::error::{ErrorCode, ParamValue};
use literaw_app::ipc::look;
use literaw_core::library::luts::LutLibrary;
use literaw_io::lut::LutInputSpace;
use literaw_io::lut::cube;
use std::fs;
use std::path::PathBuf;

const CUBE: &str =
    "TITLE \"t\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("literaw-look-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

// TC-INT-PRF-002
#[test]
fn import_same_cube_twice_yields_one_record() {
    let dir = tmp("dedup");
    let lib = LutLibrary::open(&dir).unwrap();
    let a = look::import_cube(&lib, CUBE.as_bytes(), "a", LutInputSpace::DisplaySrgb).unwrap();
    let b = look::import_cube(&lib, CUBE.as_bytes(), "b", LutInputSpace::DisplaySrgb).unwrap();
    assert_eq!(a.id, b.id);
    assert_eq!(look::list(&lib).unwrap().len(), 1);
    fs::remove_dir_all(dir).unwrap();
}

// TC-INT-PRF-002
#[test]
fn invalid_cube_is_invalid_arg_path_lut() {
    let dir = tmp("invalid");
    let lib = LutLibrary::open(&dir).unwrap();
    let err = look::import_cube(
        &lib,
        b"LUT_3D_SIZE 2\n0 0 zz\n",
        "x",
        LutInputSpace::DisplaySrgb,
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArg);
    let path = err.params.as_ref().and_then(|p| p.get("path"));
    assert_eq!(path, Some(&ParamValue::Str("lut".into())));
    assert!(look::list(&lib).unwrap().is_empty());
    fs::remove_dir_all(dir).unwrap();
}

// TC-INT-PRF-002
#[test]
fn export_cube_roundtrips_and_remove_then_not_found() {
    let dir = tmp("export");
    let lib = LutLibrary::open(&dir).unwrap();
    let rec = look::import_cube(&lib, CUBE.as_bytes(), "a", LutInputSpace::DisplaySrgb).unwrap();

    let out = dir.join("out.cube");
    look::export_cube(&lib, &rec.id, &out).unwrap();
    let parsed = cube::parse(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(parsed.lut3d.as_ref().map(|l| l.size), Some(2));

    assert_eq!(
        look::export_cube(&lib, "u_0000000000000000", &out)
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );

    // Only `.cube` files may be written: a photo at the chosen path stays untouched.
    let raw = dir.join("photo.RAF");
    fs::write(&raw, b"raw").unwrap();
    assert_eq!(
        look::export_cube(&lib, &rec.id, &raw).unwrap_err().code,
        ErrorCode::InvalidArg
    );
    assert_eq!(fs::read(&raw).unwrap(), b"raw");

    look::remove(&lib, &rec.id).unwrap();
    assert!(look::list(&lib).unwrap().is_empty());
    assert_eq!(
        look::remove(&lib, &rec.id).unwrap_err().code,
        ErrorCode::NotFound
    );
    fs::remove_dir_all(dir).unwrap();
}
