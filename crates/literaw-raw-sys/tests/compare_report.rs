//! Unit tests for `compare_decode_report` (T-F01-06, TC-UNIT-SPKRAW-001).

#[path = "../examples/compare_decode_report.rs"]
mod compare_decode_report;

use compare_decode_report::compare_reports;
use serde_json::{Value, json};

fn sample_report(os: &str, route: &str, timing: f64, rss: f64) -> Value {
    json!({
        "tool": { "name": "decode_report", "version": "0.1.0" },
        "platform": {
            "os": os,
            "target": if os == "windows" { "x86_64-pc-windows-msvc" } else { "x86_64-unknown-linux-gnu" },
            "route": route
        },
        "libraw": {
            "version_string": "0.22.3-Release",
            "version_number": 5635,
            "link": "dynamic"
        },
        "files": [
            {
                "name": "sample.ARW",
                "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "status": "ok",
                "meta": {
                    "make": "Sony",
                    "model": "ILCE-7M4",
                    "iso": 100.0,
                    "shutter": 0.004,
                    "aperture": 2.8,
                    "focal_len": 50.0,
                    "width": 7008,
                    "height": 4672,
                    "raw_width": 7040,
                    "raw_height": 4688,
                    "filters": 3_031_741_620_u64,
                    "black": 512,
                    "maximum": 16383,
                    "cam_mul": [2.5, 1.0, 1.6, 0.0],
                    "rgb_cam": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
                    "cam_xyz": [[0.5, 0.2, 0.1], [0.1, 0.8, 0.1], [0.0, 0.1, 0.9], [0.0, 0.0, 0.0]]
                },
                "mosaic": {
                    "kind": "raw_image_u16",
                    "bytes": 66_007_040,
                    "blake3": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
                },
                "timing_ms": {
                    "open_buffer": { "n": 10, "median": timing, "p95": timing + 1.0, "min": timing - 0.1 },
                    "unpack": { "n": 10, "median": timing * 10.0, "p95": timing * 11.0, "min": timing * 9.0 }
                },
                "peak_rss_mb": rss
            }
        ]
    })
}

// TC-UNIT-SPKRAW-001
#[test]
fn identical_core_fields_ignore_platform_timing_and_rss() {
    let win = sample_report("windows", "B-cmake", 0.25, 145.0);
    let linux = sample_report("linux", "L1-submodule", 0.15, 139.3);

    let diffs = compare_reports(&win, &linux);
    assert!(diffs.is_empty(), "expected 0 diffs, got: {diffs:?}");
}

// TC-UNIT-SPKRAW-001
#[test]
fn changed_black_level_reports_exact_field() {
    let win = sample_report("windows", "B-cmake", 0.25, 145.0);
    let mut linux = sample_report("linux", "L1-submodule", 0.15, 139.3);
    linux["files"][0]["meta"]["black"] = json!(513);

    let diffs = compare_reports(&win, &linux);
    assert_eq!(diffs.len(), 1, "expected 1 diff, got: {diffs:?}");
    assert!(
        diffs[0].contains("sample.ARW") && diffs[0].contains("meta.black"),
        "diff should name file and meta.black, got: {}",
        diffs[0]
    );
}

// TC-UNIT-SPKRAW-001
#[test]
fn changed_mosaic_blake3_and_missing_file_report_mismatches() {
    let win = sample_report("windows", "B-cmake", 0.25, 145.0);
    let mut linux = sample_report("linux", "L1-submodule", 0.15, 139.3);
    linux["files"][0]["mosaic"]["blake3"] =
        json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");

    let diffs = compare_reports(&win, &linux);
    assert_eq!(diffs.len(), 1);
    assert!(diffs[0].contains("mosaic.blake3"));

    let mut extra = sample_report("linux", "L1-submodule", 0.15, 139.3);
    extra["files"]
        .as_array_mut()
        .expect("files array")
        .push(json!({
            "name": "only_on_linux.RAF",
            "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
            "status": "ok"
        }));

    let diffs = compare_reports(&win, &extra);
    assert_eq!(diffs.len(), 1);
    assert!(diffs[0].contains("only_on_linux.RAF"));
}
