//! Compare two LibRaw decode reports across platforms (SPEC-F01 T-F01-06, AC-F01-05).
//!
//! Ignores `platform`, `timing_ms`, and `peak_rss_mb`. Exits non-zero if any
//! `XPLAT_MISMATCH` is found.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::process::ExitCode;

use serde_json::Value;

const META_FIELDS: &[&str] = &[
    "make",
    "model",
    "iso",
    "shutter",
    "aperture",
    "focal_len",
    "timestamp",
    "width",
    "height",
    "raw_width",
    "raw_height",
    "left_margin",
    "top_margin",
    "filters",
    "xtrans",
    "black",
    "cblack",
    "maximum",
    "cam_mul",
    "pre_mul",
    "rgb_cam",
    "cam_xyz",
    "colors",
    "lens",
];

const MOSAIC_FIELDS: &[&str] = &["kind", "bytes", "blake3"];
const ERROR_FIELDS: &[&str] = &["stage", "libraw_code"];

fn compare_field(
    diffs: &mut Vec<String>,
    prefix: &str,
    a: Option<&Value>,
    b: Option<&Value>,
    field: &str,
) {
    let va = a.and_then(|obj| obj.get(field));
    let vb = b.and_then(|obj| obj.get(field));
    if va != vb {
        diffs.push(format!("{prefix}.{field}: left={va:?} right={vb:?}"));
    }
}

fn index_files<'a>(
    report: &'a Value,
    side: &str,
    diffs: &mut Vec<String>,
) -> BTreeMap<&'a str, &'a Value> {
    let mut map = BTreeMap::new();
    let Some(files) = report.get("files").and_then(Value::as_array) else {
        diffs.push(format!("{side}: missing or non-array `files`"));
        return map;
    };
    for file in files {
        match file.get("name").and_then(Value::as_str) {
            Some(name) => {
                map.insert(name, file);
            }
            None => diffs.push(format!("{side}: file entry missing string `name`")),
        }
    }
    map
}

/// Compare two decode report JSON values on core fields (AC-F01-05).
///
/// Returns a list of human-readable mismatch descriptions; empty means identical.
#[must_use]
pub fn compare_reports(left: &Value, right: &Value) -> Vec<String> {
    let mut diffs = Vec::new();

    for field in ["version_string", "version_number"] {
        compare_field(
            &mut diffs,
            "libraw",
            left.get("libraw"),
            right.get("libraw"),
            field,
        );
    }

    let left_files = index_files(left, "left", &mut diffs);
    let right_files = index_files(right, "right", &mut diffs);
    let all_names: BTreeSet<&str> = left_files
        .keys()
        .chain(right_files.keys())
        .copied()
        .collect();

    for name in all_names {
        let (Some(lf), Some(rf)) = (left_files.get(name), right_files.get(name)) else {
            let side = if left_files.contains_key(name) {
                "right"
            } else {
                "left"
            };
            diffs.push(format!("{name}: missing in {side} report"));
            continue;
        };

        for field in ["sha256", "status"] {
            compare_field(&mut diffs, name, Some(lf), Some(rf), field);
        }
        for field in ERROR_FIELDS {
            compare_field(
                &mut diffs,
                &format!("{name}.error"),
                lf.get("error"),
                rf.get("error"),
                field,
            );
        }
        for field in MOSAIC_FIELDS {
            compare_field(
                &mut diffs,
                &format!("{name}.mosaic"),
                lf.get("mosaic"),
                rf.get("mosaic"),
                field,
            );
        }
        for field in META_FIELDS {
            compare_field(
                &mut diffs,
                &format!("{name}.meta"),
                lf.get("meta"),
                rf.get("meta"),
                field,
            );
        }
    }

    diffs
}

fn load_json(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|err| format!("failed to read {path}: {err}"))?;
    serde_json::from_str(&text).map_err(|err| format!("failed to parse {path}: {err}"))
}

#[allow(dead_code)]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("Usage: compare_decode_report <report_a.json> <report_b.json>");
        return ExitCode::from(2);
    }

    let left = match load_json(&args[0]) {
        Ok(v) => v,
        Err(msg) => {
            eprintln!("ERROR: {msg}");
            return ExitCode::from(2);
        }
    };
    let right = match load_json(&args[1]) {
        Ok(v) => v,
        Err(msg) => {
            eprintln!("ERROR: {msg}");
            return ExitCode::from(2);
        }
    };

    let diffs = compare_reports(&left, &right);
    if diffs.is_empty() {
        println!("OK: 0 differences");
        ExitCode::SUCCESS
    } else {
        for diff in &diffs {
            eprintln!("XPLAT_MISMATCH: {diff}");
        }
        eprintln!("XPLAT_MISMATCH: {} difference(s) found", diffs.len());
        ExitCode::FAILURE
    }
}
