//! `ExportSettings` validation and generated schema (SPEC-P12, AC-P12-01).
#![allow(clippy::expect_used, clippy::needless_pass_by_value)]

use literaw_io::export::{ExportSettings, export_settings_schema_json, parse, validate};
use serde_json::{Value, json};

fn base() -> Value {
    json!({
        "format": { "kind": "jpeg", "quality": 92 },
        "colorSpace": "srgb",
        "destination": { "kind": "sameAsSource" }
    })
}

/// `base()` with the top-level keys of `patch` replaced.
fn with(patch: Value) -> Value {
    let mut v = base();
    for (k, x) in patch.as_object().expect("object patch") {
        v[k] = x.clone();
    }
    v
}

fn violations(v: &Value, avif: bool) -> Vec<(String, &'static str)> {
    match parse(v, avif) {
        Ok(_) => Vec::new(),
        Err(e) => e.into_iter().map(|x| (x.path, x.reason)).collect(),
    }
}

// TC-UNIT-EXP-001: every invalid setting is rejected with the right JSON Pointer and reason.
#[test]
fn invalid_settings_report_path_and_reason() {
    let fmt = |f: Value| with(json!({ "format": f }));
    let mode = |m: Value| with(json!({ "resize": { "mode": m } }));
    let tpl = |t: &str| with(json!({ "filenameTemplate": t }));
    let dest = |d: Value| with(json!({ "destination": d }));
    let avif = |cs: &str| {
        with(json!({ "format": { "kind": "avif", "quality": 80, "bits": "10" }, "colorSpace": cs }))
    };
    #[rustfmt::skip]
    let cases: Vec<(Value, bool, &str, &str)> = vec![
        (fmt(json!({"kind":"jpeg","quality":0})), true, "/format/quality", "range"),
        (fmt(json!({"kind":"jpeg","quality":101})), true, "/format/quality", "range"),
        (fmt(json!({"kind":"jpeg","quality":"92"})), true, "/format/quality", "type"),
        (fmt(json!({"kind":"jpeg"})), true, "/format/quality", "required"),
        (fmt(json!({"kind":"jpeg","quality":90,"subsampling":"s411"})), true, "/format/subsampling", "enum"),
        (fmt(json!({"kind":"jpeg","quality":90,"progressive":1})), true, "/format/progressive", "type"),
        (fmt(json!({"kind":"jpeg","quality":90,"bits":"8"})), true, "/format/bits", "unknown_field"),
        (fmt(json!({"kind":"tiff","bits":"12"})), true, "/format/bits", "enum"),
        (fmt(json!({"kind":"tiff","bits":"8","compression":"zip"})), true, "/format/compression", "enum"),
        (fmt(json!({"kind":"png","bits":"12"})), true, "/format/bits", "enum"),
        (fmt(json!({"kind":"heif"})), true, "/format/kind", "enum"),
        (fmt(json!({"quality":90})), true, "/format/kind", "required"),
        (fmt(json!({"kind":"avif","quality":0,"bits":"8"})), true, "/format/quality", "range"),
        (fmt(json!({"kind":"avif","quality":80,"bits":"16"})), true, "/format/bits", "enum"),
        (with(json!({"colorSpace":"prophoto"})), true, "/colorSpace", "enum"),
        (with(json!({"embedIcc":"yes"})), true, "/embedIcc", "type"),
        (with(json!({"extra":1})), true, "/extra", "unknown_field"),
        (mode(json!({"kind":"longEdge","px":-1})), true, "/resize/mode/px", "range"),
        (mode(json!({"kind":"shortEdge","px":0})), true, "/resize/mode/px", "range"),
        (mode(json!({"kind":"longEdge","px":65001})), true, "/resize/mode/px", "range"),
        (mode(json!({"kind":"widthHeight","w":0,"h":10})), true, "/resize/mode/w", "range"),
        (mode(json!({"kind":"widthHeight","w":10})), true, "/resize/mode/h", "required"),
        (mode(json!({"kind":"percent","pct":0})), true, "/resize/mode/pct", "range"),
        (mode(json!({"kind":"percent","pct":-5.0})), true, "/resize/mode/pct", "range"),
        (mode(json!({"kind":"megapixels","mp":401})), true, "/resize/mode/mp", "range"),
        (with(json!({"resize":{"dpi":0}})), true, "/resize/dpi", "range"),
        (with(json!({"resize":{"dpi":2401}})), true, "/resize/dpi", "range"),
        (with(json!({"sharpen":{"for":"web","amount":"low"}})), true, "/sharpen/for", "enum"),
        (with(json!({"sharpen":{"for":"screen","amount":"max"}})), true, "/sharpen/amount", "enum"),
        (with(json!({"metadata":{"policy":"gpsOnly"}})), true, "/metadata/policy", "enum"),
        (with(json!({"overwrite":"always"})), true, "/overwrite", "enum"),
        (dest(json!({"kind":"folder","path":""})), true, "/destination/path", "length"),
        (dest(json!({"kind":"subfolder","name":""})), true, "/destination/name", "length"),
        (dest(json!({"kind":"subfolder","name":"a".repeat(65)})), true, "/destination/name", "length"),
        (dest(json!({"kind":"subfolder","name":".."})), true, "/destination/name", "invalid_name"),
        (dest(json!({"kind":"subfolder","name":"a\\b"})), true, "/destination/name", "invalid_name"),
        (dest(json!({"kind":"subfolder","name":"C:"})), true, "/destination/name", "invalid_name"),
        (tpl(""), true, "/filenameTemplate", "length"),
        (tpl(&"a".repeat(201)), true, "/filenameTemplate", "length"),
        (tpl("{foo}"), true, "/filenameTemplate", "unknown_token"),
        (tpl("{seq:12a}"), true, "/filenameTemplate", "unknown_token"),
        (tpl("{camera:x}"), true, "/filenameTemplate", "unknown_token"),
        (tpl("{original"), true, "/filenameTemplate", "unbalanced"),
        (tpl("a}b"), true, "/filenameTemplate", "unbalanced"),
        (avif("srgb"), false, "/format/kind", "avif_disabled"),
        (avif("displayP3"), true, "/colorSpace", "avif_color_space"),
        (avif("adobeRgb"), true, "/colorSpace", "avif_color_space"),
        (avif("rec2020"), true, "/colorSpace", "avif_color_space"),
    ];
    assert!(cases.len() >= 40, "AC-P12-01 asks for 40 invalid settings");
    for (v, flag, path, reason) in &cases {
        assert_eq!(
            violations(v, *flag),
            vec![(path.to_string(), *reason)],
            "input {v}"
        );
    }
}

// TC-UNIT-EXP-001: all violations are returned together.
#[test]
fn every_violation_is_returned() {
    let v = with(json!({
        "format": { "kind": "jpeg", "quality": 0 },
        "resize": { "dpi": 0 },
        "filenameTemplate": "{foo}",
    }));
    let mut got = violations(&v, false);
    got.sort();
    assert_eq!(
        got,
        vec![
            ("/format/quality".to_string(), "range"),
            ("/resize/dpi".to_string(), "range")
        ],
        "shape errors come first; template rules need a well-formed value"
    );
    let v = with(json!({
        "format": { "kind": "avif", "quality": 80, "bits": "8" },
        "colorSpace": "rec2020",
        "filenameTemplate": "{foo}",
    }));
    assert_eq!(violations(&v, false).len(), 3);
}

// TC-UNIT-EXP-001: valid settings pass, defaults apply, and typed `validate` agrees with `parse`.
#[test]
fn valid_settings_pass_with_defaults() {
    let s = parse(&base(), false).expect("base is valid");
    assert!(s.embed_icc);
    assert_eq!(s.filename_template, "{original}");
    assert_eq!(s.resize.dpi, 300);
    assert!(s.sharpen.skin_protect);
    assert!(validate(&s, false).is_ok());

    for template in [
        "{name}_{seq:3}",
        "{{x}}_{date:yyyy-MM-dd}_{seq}",
        "{camera}{preset}{rating}",
    ] {
        assert_eq!(
            violations(&with(json!({ "filenameTemplate": template })), false),
            vec![]
        );
    }
    let avif = with(
        json!({ "format": { "kind": "avif", "quality": 80, "bits": "8" }, "colorSpace": "srgb" }),
    );
    assert_eq!(violations(&avif, true), vec![]);

    let mut bad: ExportSettings = s;
    bad.resize.dpi = 0;
    let e = validate(&bad, false).expect_err("typed value is range checked");
    assert_eq!(e[0].path, "/resize/dpi");
}

// TC-UNIT-EXP-001: the committed schema is the generated one (`cargo run -p gen-contracts`).
#[test]
fn committed_schema_matches_rust() {
    let committed = include_str!(
        "../../../specs/features/SPEC-P12-export-encoders/contracts/export-settings.schema.json"
    );
    assert_eq!(export_settings_schema_json(), committed);
}
