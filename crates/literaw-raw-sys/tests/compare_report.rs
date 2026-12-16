//! TC-UNIT-SPKRAW-001: compare logic of `compare_decode_report`.
#[path = "../examples/common/compare.rs"]
mod compare;

use serde_json::{Value, json};

fn report() -> Value {
    json!({
        "libraw": {"version_string": "0.22.3-Release"},
        "files": [{
            "name": "a.ARW", "sha256": "0".repeat(64), "status": "ok",
            "meta": {"make": "Sony", "black": 512, "cam_mul": [2.0, 1.0, 1.5, 1.0], "iso": 100.0},
            "mosaic": {"kind": "raw_image_u16", "bytes": 8, "blake3": "1".repeat(64)},
            "timing_ms": {"unpack": {"median": 10.0}}
        }]
    })
}

// TC-UNIT-SPKRAW-001
#[test]
fn identical_reports_have_no_diff() {
    assert!(compare::compare(&report(), &report()).is_empty());
}

// TC-UNIT-SPKRAW-001
#[test]
fn timing_is_ignored_but_black_is_reported() {
    let a = report();
    let mut b = report();
    b["files"][0]["timing_ms"]["unpack"]["median"] = json!(99.0);
    assert!(compare::compare(&a, &b).is_empty());
    b["files"][0]["meta"]["black"] = json!(513);
    let d = compare::compare(&a, &b);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].field, "meta.black");
}

// TC-UNIT-SPKRAW-001
#[test]
fn mosaic_hash_and_version_mismatch_are_reported() {
    let a = report();
    let mut b = report();
    b["files"][0]["mosaic"]["blake3"] = json!("2".repeat(64));
    b["libraw"]["version_string"] = json!("0.21.2-Release");
    let fields: Vec<_> = compare::compare(&a, &b)
        .into_iter()
        .map(|d| d.field)
        .collect();
    assert!(fields.contains(&"mosaic.blake3".to_string()));
    assert!(fields.contains(&"libraw.version_string".to_string()));
}
