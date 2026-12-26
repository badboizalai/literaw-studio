//! SPEC-P03 T-P03-20.
#![allow(clippy::unwrap_used)]

#[path = "../../../crates/literaw-raw/tests/common/mod.rs"]
mod common;

use std::process::Command;

// T-P03-20: the oracle must never reach a shipped binary.
#[test]
fn app_tree_has_no_libraw_oracle() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "-p", "literaw-app", "--prefix", "none"])
        .args([
            "--target",
            "all",
            "--all-features",
            "-e",
            "normal,build,dev",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8_lossy(&out.stdout);
    assert!(tree.contains("literaw-app"));
    assert!(!tree.contains("libraw-oracle"));
}

// T-P03-20: end to end on the synthetic DNG.
#[test]
fn synthetic_dng_is_compared_and_reported() {
    let path = std::env::temp_dir().join(format!("oracle-{}.dng", std::process::id()));
    std::fs::write(&path, common::dng(1, &[])).unwrap();
    let rows = libraw_oracle::compare(&path).unwrap();
    std::fs::remove_file(&path).unwrap();

    let algos: Vec<_> = rows.iter().map(|r| r.algo).collect();
    assert_eq!(algos, ["rcd", "hq"]);
    for r in &rows {
        // 64×48 minus the 16 px border.
        assert_eq!(r.pixels, 32 * 16);
        // The fixture is a smooth ramp: both demosaicers agree closely.
        assert!(r.psnr_db > 30.0, "{}: {}", r.algo, r.psnr_db);
    }

    let html = libraw_oracle::html(&[("<a>.dng".into(), Ok(rows))]);
    assert!(html.contains("&lt;a&gt;.dng") && !html.contains("<a>"));
    assert!(html.contains("rcd") && html.contains("hq"));
}

#[test]
fn not_a_raw_file_is_an_error() {
    let path = std::env::temp_dir().join(format!("oracle-{}.raf", std::process::id()));
    std::fs::write(&path, b"nope").unwrap();
    let got = libraw_oracle::compare(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(got.is_err());
}
