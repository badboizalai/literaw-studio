//! Cross-platform comparison of two `decode_report` JSON documents (REQ-F01-06, AC-F01-05).
//! Shared by `examples/compare_decode_report.rs` and `tests/compare_report.rs` via `#[path]`.
#![allow(dead_code)]

use serde_json::Value;

/// One field that differs between two reports.
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    pub file: String,
    pub field: String,
    pub left: String,
    pub right: String,
}

/// `meta` fields compared bit-exactly (timing, RSS and platform are ignored).
pub const META_FIELDS: &[&str] = &[
    "make",
    "model",
    "iso",
    "shutter",
    "aperture",
    "focal_len",
    "width",
    "height",
    "raw_width",
    "raw_height",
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
];

fn show(v: Option<&Value>) -> String {
    v.map_or_else(|| "<missing>".to_string(), Value::to_string)
}

/// Compare `left` and `right` reports. Files are matched by `name`.
/// A differing LibRaw `version_string` is reported as field `libraw.version_string` (the comparison is then not
/// meaningful, REQ-F01-11).
pub fn compare(left: &Value, right: &Value) -> Vec<Diff> {
    let mut out = Vec::new();
    let lv = left.pointer("/libraw/version_string");
    let rv = right.pointer("/libraw/version_string");
    if lv != rv {
        out.push(Diff {
            file: "*".into(),
            field: "libraw.version_string".into(),
            left: show(lv),
            right: show(rv),
        });
    }
    let empty = Vec::new();
    let lf = left
        .get("files")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let rf = right
        .get("files")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for l in lf {
        let name = l
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let Some(r) = rf.iter().find(|r| r.get("name") == l.get("name")) else {
            out.push(Diff {
                file: name,
                field: "<file>".into(),
                left: "present".into(),
                right: "missing".into(),
            });
            continue;
        };
        let mut check = |field: &str, a: Option<&Value>, b: Option<&Value>| {
            if a != b {
                out.push(Diff {
                    file: name.clone(),
                    field: field.into(),
                    left: show(a),
                    right: show(b),
                });
            }
        };
        check("sha256", l.get("sha256"), r.get("sha256"));
        check("status", l.get("status"), r.get("status"));
        check(
            "error.libraw_code",
            l.pointer("/error/libraw_code"),
            r.pointer("/error/libraw_code"),
        );
        check(
            "mosaic.kind",
            l.pointer("/mosaic/kind"),
            r.pointer("/mosaic/kind"),
        );
        check(
            "mosaic.bytes",
            l.pointer("/mosaic/bytes"),
            r.pointer("/mosaic/bytes"),
        );
        check(
            "mosaic.blake3",
            l.pointer("/mosaic/blake3"),
            r.pointer("/mosaic/blake3"),
        );
        for f in META_FIELDS {
            check(
                &format!("meta.{f}"),
                l.pointer(&format!("/meta/{f}")),
                r.pointer(&format!("/meta/{f}")),
            );
        }
    }
    for r in rf {
        if !lf.iter().any(|l| l.get("name") == r.get("name")) {
            let name = r
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            out.push(Diff {
                file: name,
                field: "<file>".into(),
                left: "missing".into(),
                right: "present".into(),
            });
        }
    }
    out
}
