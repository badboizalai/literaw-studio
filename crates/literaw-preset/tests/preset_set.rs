#![allow(clippy::expect_used)]

use literaw_io::sidecar::{MigrateError, MigrateFn};
use literaw_preset::{
    Category, LoadReport, LoadedPreset, MAX_DEPTH, MAX_LEAVES, MAX_PRESET_BYTES, PresetFile,
    PresetGroup, Provenance, load_preset, load_preset_with_chain, preset_schema_json,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct Manifest {
    spec: String,
    task: String,
    hash_algorithm: String,
    counts: ManifestCounts,
    valid: Vec<ValidEntry>,
    invalid: Vec<InvalidEntry>,
}

#[derive(Debug, Deserialize)]
struct ManifestCounts {
    valid: usize,
    invalid: usize,
}

#[derive(Debug, Deserialize)]
struct ValidEntry {
    path: String,
    bytes: usize,
    sha256: String,
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct InvalidEntry {
    path: String,
    bytes: usize,
    sha256: String,
    expected_reason: String,
    expected_pointer: String,
}

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load_manifest() -> Manifest {
    let raw = fs::read_to_string(fixtures_root().join("manifest.json")).expect("read manifest");
    serde_json::from_str(&raw).expect("parse manifest")
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Self-contained FIPS 180-4 SHA-256 (test-only helper; avoids adding a crate dep in T-L01-02).
fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut sched = [0u32; 64];
        for (idx, word) in chunk.chunks_exact(4).enumerate() {
            sched[idx] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for idx in 16..64 {
            let s0 = sched[idx - 15].rotate_right(7)
                ^ sched[idx - 15].rotate_right(18)
                ^ (sched[idx - 15] >> 3);
            let s1 = sched[idx - 2].rotate_right(17)
                ^ sched[idx - 2].rotate_right(19)
                ^ (sched[idx - 2] >> 10);
            sched[idx] = sched[idx - 16]
                .wrapping_add(s0)
                .wrapping_add(sched[idx - 7])
                .wrapping_add(s1);
        }
        let mut regs = state;
        for idx in 0..64 {
            let s1 = regs[4].rotate_right(6) ^ regs[4].rotate_right(11) ^ regs[4].rotate_right(25);
            let ch = (regs[4] & regs[5]) ^ ((!regs[4]) & regs[6]);
            let t1 = regs[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[idx])
                .wrapping_add(sched[idx]);
            let s0 = regs[0].rotate_right(2) ^ regs[0].rotate_right(13) ^ regs[0].rotate_right(22);
            let maj = (regs[0] & regs[1]) ^ (regs[0] & regs[2]) ^ (regs[1] & regs[2]);
            let t2 = s0.wrapping_add(maj);

            regs[7] = regs[6];
            regs[6] = regs[5];
            regs[5] = regs[4];
            regs[4] = regs[3].wrapping_add(t1);
            regs[3] = regs[2];
            regs[2] = regs[1];
            regs[1] = regs[0];
            regs[0] = t1.wrapping_add(t2);
        }
        for (slot, delta) in state.iter_mut().zip(regs) {
            *slot = slot.wrapping_add(delta);
        }
    }

    let mut hex = String::with_capacity(64);
    for word in state {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}

#[test]
fn preset_set_manifest_hashes_and_counts_are_deterministic() {
    let manifest = load_manifest();
    assert_eq!(manifest.spec, "SPEC-L01");
    assert_eq!(manifest.task, "T-L01-02");
    assert_eq!(manifest.hash_algorithm, "sha256");
    assert_eq!(manifest.counts.valid, 40);
    assert_eq!(manifest.counts.invalid, 60);
    assert_eq!(manifest.valid.len(), 40);
    assert_eq!(manifest.invalid.len(), 60);

    let root = fixtures_root();
    let mut listed_valid = BTreeSet::new();
    for entry in &manifest.valid {
        assert!(
            listed_valid.insert(entry.path.clone()),
            "dup {}",
            entry.path
        );
        let bytes = fs::read(root.join(&entry.path)).expect("read valid fixture");
        assert_eq!(bytes.len(), entry.bytes, "size mismatch for {}", entry.path);
        assert_eq!(
            sha256_hex(&bytes),
            entry.sha256,
            "sha256 mismatch for {}",
            entry.path
        );
    }

    let mut listed_invalid = BTreeSet::new();
    for entry in &manifest.invalid {
        assert!(
            listed_invalid.insert(entry.path.clone()),
            "dup {}",
            entry.path
        );
        let bytes = fs::read(root.join(&entry.path)).expect("read invalid fixture");
        assert_eq!(bytes.len(), entry.bytes, "size mismatch for {}", entry.path);
        assert_eq!(
            sha256_hex(&bytes),
            entry.sha256,
            "sha256 mismatch for {}",
            entry.path
        );
        assert!(!entry.expected_reason.is_empty(), "{}", entry.path);
    }

    // No unlisted files in valid/ or invalid/.
    for (subdir, expected) in [("valid", &listed_valid), ("invalid", &listed_invalid)] {
        let on_disk: BTreeSet<String> = fs::read_dir(root.join(subdir))
            .expect("read dir")
            .map(|e| {
                let name = e.expect("entry").file_name();
                format!("{subdir}/{}", name.to_string_lossy())
            })
            .collect();
        assert_eq!(
            &on_disk, expected,
            "drift between disk and manifest in {subdir}"
        );
    }
}

#[test]
fn preset_set_valid_fixtures_match_schema_and_cover_all_groups() {
    let manifest = load_manifest();
    let root = fixtures_root();
    let schema: Value = serde_json::from_str(&preset_schema_json()).expect("schema");
    let validator = jsonschema::draft202012::new(&schema).expect("compile schema");

    let mut seen_groups = BTreeSet::new();
    let mut has_lut = false;
    let mut has_newer_schema = false;
    let mut has_extra_fields = false;
    let mut has_wb_relative = false;
    let mut has_wb_absolute = false;

    for entry in &manifest.valid {
        let bytes = fs::read(root.join(&entry.path)).expect("read valid fixture");
        let val: Value = serde_json::from_slice(&bytes).expect("valid json");
        let errors: Vec<String> = validator.iter_errors(&val).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{}: {errors:?}", entry.path);

        let parsed: PresetFile = serde_json::from_value(val.clone()).expect("parse PresetFile");
        let reparsed: PresetFile =
            serde_json::from_value(serde_json::to_value(&parsed).expect("to_value"))
                .expect("reparse");
        assert_eq!(parsed, reparsed, "round-trip failed for {}", entry.path);

        for g in &parsed.groups {
            seen_groups.insert(*g);
        }
        if parsed.assets.lut.is_some() {
            has_lut = true;
        }
        if parsed.params_schema_version > 2 {
            has_newer_schema = true;
        }
        if !parsed.extra.is_empty() {
            has_extra_fields = true;
        }
        if entry.tags.iter().any(|t| t == "wb_relative") {
            has_wb_relative = true;
        }
        if entry.tags.iter().any(|t| t == "wb_absolute") {
            has_wb_absolute = true;
        }
    }

    for group in [
        PresetGroup::Tone,
        PresetGroup::Color,
        PresetGroup::Look,
        PresetGroup::Detail,
        PresetGroup::Effects,
        PresetGroup::Wb,
        PresetGroup::Retouch,
        PresetGroup::Optics,
        PresetGroup::CropAspect,
    ] {
        assert!(seen_groups.contains(&group), "missing group {group:?}");
    }
    assert!(has_lut, "valid set must include LUT fixture");
    assert!(
        has_newer_schema,
        "valid set must include newer params_schema_version fixture"
    );
    assert!(
        has_extra_fields,
        "valid set must include unknown root fields fixture"
    );
    assert!(
        has_wb_relative,
        "valid set must include relative WB fixture"
    );
    assert!(
        has_wb_absolute,
        "valid set must include absolute WB fixture"
    );
}

#[test]
fn preset_set_invalid_fixtures_cover_required_corruption_classes() {
    let manifest = load_manifest();
    let root = fixtures_root();
    let reasons: BTreeSet<&str> = manifest
        .invalid
        .iter()
        .map(|e| e.expected_reason.as_str())
        .collect();

    for required in [
        "invalid_json",
        "invalid_utf8",
        "missing_field",
        "invalid_id",
        "unsupported_params_schema_version",
        "max_depth_exceeded",
        "max_leaves_exceeded",
        "max_bytes_exceeded",
        "invalid_param_type",
    ] {
        assert!(
            reasons.contains(required),
            "missing invalid class {required}"
        );
    }

    let oversize = fs::metadata(root.join("invalid/i59_oversize_5mib.literaw-preset.json"))
        .expect("oversize fixture");
    assert_eq!(oversize.len(), 5 * 1024 * 1024);
}

fn read(path: &str) -> Vec<u8> {
    fs::read(fixtures_root().join(path)).expect("read fixture")
}

fn load(path: &str) -> LoadedPreset {
    load_preset(&read(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Minimal valid preset with `patch` merged over its root fields.
fn preset_with(patch: &Value) -> Vec<u8> {
    let mut doc = json!({
        "schema_version": 1, "id": "a", "version": "1.0.0", "name": {"vi": "A"},
        "amount_default": 80, "groups": ["tone"], "params_schema_version": 2, "params": {}
    });
    doc.as_object_mut()
        .expect("object")
        .extend(patch.as_object().expect("object").clone());
    serde_json::to_vec(&doc).expect("serialize")
}

/// `(path, value in the file)` of every clamped item.
fn clamped(report: &LoadReport) -> Vec<(&str, Value)> {
    report
        .clamped
        .iter()
        .map(|i| {
            assert_eq!(i.reason_key, "common.preset.report.clamped");
            (i.path.as_str(), i.value.clone().expect("original value"))
        })
        .collect()
}

// TC-UNIT-PRESET-005 (AC-L01-01, REQ-L01-14): missing optional fields get defaults.
#[test]
fn tc_unit_preset_005_optional_fields_default() {
    let loaded = load_preset(&preset_with(&json!({}))).expect("load");
    assert_eq!(loaded.report, LoadReport::default());
    assert_eq!(loaded.file.category, Category::General);
    assert_eq!(loaded.file.provenance, Provenance::default());
    assert_eq!(loaded.file.skin_protect, None);
    assert!(loaded.file.assets.is_empty());
}

// TC-UNIT-PRESET-005 (AC-L01-01, AC-L01-02): out-of-range values are clamped, `never` and unknown
// paths are dropped, both reported; an explicit default is kept (REQ-L01-02).
#[test]
fn tc_unit_preset_005_clamp_and_ignored_paths() {
    let tone = load("valid/v30_out_of_range_clamp_tone.literaw-preset.json");
    assert_eq!(
        tone.file.params,
        json!({"exposure": {"ev": -5.0}, "tone": {"contrast": 100, "shadows": -100}})
    );
    assert_eq!(
        clamped(&tone.report),
        [
            ("/exposure/ev", json!(-12.0)),
            ("/tone/contrast", json!(250)),
            ("/tone/shadows", json!(-180)),
        ]
    );

    let wb = load("valid/v29_out_of_range_clamp_wb.literaw-preset.json");
    assert_eq!(wb.file.params, json!({"wb": {"temp_k": 50000}}));
    assert_eq!(clamped(&wb.report), [("/wb/temp_k", json!(60000))]);

    // Beyond the Rust integer/f32 types, inside arrays, and in a relative WB.
    let wide = load_preset(&preset_with(&json!({"params": {
        "exposure": {"ev": 1e300},
        "tone": {"contrast": 9_000_000},
        "curve": {"rgb": [[0, -0.5], [1, 1.5]]},
        "wb": {"relative": {"temp_mired_delta": 900, "tint_delta": -99999}}
    }})))
    .expect("load");
    assert_eq!(
        wide.file.params,
        json!({
            "exposure": {"ev": 5.0},
            "tone": {"contrast": 100},
            "curve": {"rgb": [[0, 0.0], [1, 1.0]]},
            "wb": {"relative": {"temp_mired_delta": 200, "tint_delta": -150}}
        })
    );
    assert_eq!(wide.report.clamped.len(), 5);

    let never = load("valid/v31_contains_never_path.literaw-preset.json");
    assert_eq!(never.file.params, json!({"tone": {"shadows": 15}}));
    assert_eq!(
        never.report.ignored_paths,
        ["/geometry/crop/x", "/geometry/crop/y", "/masks"]
    );
    let unknown = load("valid/v11_effects_full.literaw-preset.json");
    assert_eq!(
        unknown.report.ignored_paths,
        ["/effects/halation/threshold"]
    );

    let minimal = load("valid/v01_minimal_tone.literaw-preset.json");
    assert_eq!(minimal.file.params, json!({"tone": {"shadows": 0}}));
    assert_eq!(minimal.report, LoadReport::default());
}

// TC-UNIT-PRESET-005 (AC-L01-01): a newer `params_schema_version` loads read-only without the
// paths and values this build does not know.
#[test]
fn tc_unit_preset_005_readonly_newer() {
    let newer = load("valid/v27_newer_params_schema_v3.literaw-preset.json");
    assert!(newer.report.readonly_newer);
    assert_eq!(newer.report.migrated_from, None);
    assert_eq!(newer.report.ignored_paths, ["/future_node"]);
    assert_eq!(newer.file.params_schema_version, 3);
    assert_eq!(newer.file.params, json!({"tone": {"contrast": 10}}));

    let values = load_preset(&preset_with(&json!({
        "params_schema_version": 3,
        "params": {"tone": {"shadows": "auto", "whites": 5}, "wb": {"kelvin": 5000}}
    })))
    .expect("load");
    assert_eq!(values.file.params, json!({"tone": {"whites": 5}}));
    assert_eq!(values.report.ignored_paths, ["/tone/shadows", "/wb"]);
}

#[allow(clippy::unnecessary_wraps)] // signature of `MigrateFn`
fn fake_v2_to_v3(mut params: Value) -> Result<Value, MigrateError> {
    let old = params["tone"]["old_contrast"].take();
    params["tone"] = json!({"contrast": old});
    Ok(params)
}

#[allow(clippy::unnecessary_wraps)] // signature of `MigrateFn`
fn fake_v3_to_v4(mut params: Value) -> Result<Value, MigrateError> {
    params["vibrance"] = json!(7);
    Ok(params)
}

fn failing_step(_: Value) -> Result<Value, MigrateError> {
    Err(MigrateError {
        from: 2,
        path: "/tone".into(),
        reason: "bad".into(),
    })
}

// TC-UNIT-PRESET-005 (AC-L01-01): the migration chain runs in order on `params` and raises
// `params_schema_version`; a missing or failing step rejects the file.
#[test]
fn tc_unit_preset_005_migration_chain() {
    let old = preset_with(&json!({"params": {"tone": {"old_contrast": 12}}}));
    let chain: &[(u32, MigrateFn)] = &[(2, fake_v2_to_v3), (3, fake_v3_to_v4)];
    let loaded = load_preset_with_chain(&old, 4, chain).expect("migrate");
    assert_eq!(loaded.report.migrated_from, Some(2));
    assert!(!loaded.report.readonly_newer);
    assert_eq!(loaded.file.params_schema_version, 4);
    assert_eq!(
        loaded.file.params,
        json!({"tone": {"contrast": 12}, "vibrance": 7})
    );

    let no_v2: &[(u32, MigrateFn)] = &[(3, fake_v3_to_v4)];
    let fails: &[(u32, MigrateFn)] = &[(2, failing_step)];
    for (chain, pointer) in [(no_v2, "/params_schema_version"), (fails, "/params/tone")] {
        let err = load_preset_with_chain(&old, 4, chain).expect_err("must fail");
        assert_eq!(
            (err.reason, err.pointer.as_str()),
            ("migration_failed", pointer)
        );
    }
}

// TC-UNIT-PRESET-006 (AC-L01-01, REQ-L01-14): every valid PRESET-SET file loads, writes and loads
// back equal, and unknown root fields survive in `extra`.
#[test]
fn tc_unit_preset_006_unknown_root_fields_and_valid_set_load() {
    for entry in &load_manifest().valid {
        let first = load(&entry.path);
        let written = serde_json::to_vec(&first.file).expect("serialize");
        let second = load_preset(&written).expect("reload");
        assert_eq!(first.file, second.file, "{}", entry.path);
        assert!(second.report.clamped.is_empty(), "{}", entry.path);
        assert!(second.report.ignored_paths.is_empty(), "{}", entry.path);
    }

    let path = "valid/v26_unknown_root_fields.literaw-preset.json";
    let on_disk: Value = serde_json::from_slice(&read(path)).expect("json");
    let written = serde_json::to_value(load(path).file).expect("serialize");
    for key in ["future_flag", "vendor_meta", "x_custom_note"] {
        assert!(on_disk.get(key).is_some(), "{key}");
        assert_eq!(written.get(key), on_disk.get(key), "{key}");
    }
}

// TC-UNIT-PRESET-020 (AC-L01-01, REQ-L01-14, REQ-L01-15): all 60 invalid PRESET-SET files return
// E_PRESET_INVALID { reason, pointer } without panic or OOM.
#[test]
fn tc_unit_preset_020_corrupt_set_returns_e_preset_invalid() {
    for entry in &load_manifest().invalid {
        let err = load_preset(&read(&entry.path)).expect_err(&entry.path);
        assert_eq!(
            (err.reason, err.pointer.as_str()),
            (
                entry.expected_reason.as_str(),
                entry.expected_pointer.as_str()
            ),
            "{}",
            entry.path
        );
    }
}

// TC-UNIT-PRESET-020: the byte, depth and leaf limits accept the last allowed value.
#[test]
fn tc_unit_preset_020_limits_are_inclusive() {
    let nested = |depth: usize| {
        let deep = (0..depth).fold(json!(1), |v, _| json!([v]));
        load_preset(&preset_with(&json!({"extra": deep})))
    };
    assert!(nested(MAX_DEPTH - 1).is_ok(), "the root object is level 1");
    let err = nested(MAX_DEPTH).expect_err("too deep");
    assert_eq!(
        (err.reason, err.pointer.as_str()),
        ("max_depth_exceeded", "/extra")
    );

    // `preset_with` holds 7 scalars, and its empty `params` counts as a leaf too.
    let wide = |n: usize| load_preset(&preset_with(&json!({"extra": vec![0; n]})));
    assert!(wide(MAX_LEAVES - 8).is_ok());
    let err = wide(MAX_LEAVES - 7).expect_err("too many leaves");
    assert_eq!(err.reason, "max_leaves_exceeded");

    let mut bytes = preset_with(&json!({}));
    bytes.resize(MAX_PRESET_BYTES, b' ');
    assert!(load_preset(&bytes).is_ok());
    bytes.push(b' ');
    let err = load_preset(&bytes).expect_err("too big");
    assert_eq!(err.reason, "max_bytes_exceeded");
}

// TC-UNIT-PRESET-020: root fields are checked as strictly as the published preset.schema.json.
#[test]
fn tc_unit_preset_020_root_is_as_strict_as_the_schema() {
    let schema: Value = serde_json::from_str(&preset_schema_json()).expect("schema");
    let validator = jsonschema::draft202012::new(&schema).expect("compile schema");
    let lut = |file: &str, license: &str| json!({"assets": {"lut": {"file": file, "sha256": "0".repeat(64), "license": license}}});
    for (patch, pointer) in [
        (json!({"groups": [{"tone": null}]}), "/groups/0"),
        (json!({"category": {"film": null}}), "/category"),
        (json!({"tags": ["ok", "Bad"]}), "/tags/1"),
        (json!({"context": vec!["a"; 16]}), "/context"),
        (json!({"avoid_context": "food"}), "/avoid_context"),
        (json!({"name": {"vi": "A", "en": null}}), "/name/en"),
        (json!({"description": null}), "/description"),
        (json!({"thumbnail": "C:\\a.jpg"}), "/thumbnail"),
        (json!({"amount_default": 80.5}), "/amount_default"),
        (json!({"retouch_recipe": [1]}), "/retouch_recipe"),
        (
            json!({"retouch_recipe": {"level": 1, "skin_tone_amount": 101}}),
            "/retouch_recipe/skin_tone_amount",
        ),
        (json!({"provenance": {"nope": 1}}), "/provenance"),
        (
            json!({"provenance": {"confidence": "sure"}}),
            "/provenance/confidence",
        ),
        (
            json!({"provenance": {"curator": "x".repeat(65)}}),
            "/provenance/curator",
        ),
        (
            json!({"provenance": {"urls": vec!["https://a.b"; 17]}}),
            "/provenance/urls",
        ),
        (lut("a b", "CC0"), "/assets/lut/file"),
        (lut("a", "x"), "/assets/lut/license"),
    ] {
        let bytes = preset_with(&patch);
        let doc: Value = serde_json::from_slice(&bytes).expect("json");
        assert!(!validator.is_valid(&doc), "schema accepts {patch}");
        let err = load_preset(&bytes).expect_err(&patch.to_string());
        assert_eq!(err.pointer, pointer, "{patch}");
    }
}

// TC-UNIT-PRESET-020: overlay values that clamping cannot repair, incl. the string patterns of
// params.schema.json.
#[test]
fn tc_unit_preset_020_bad_param_values() {
    for (params, reason, pointer) in [
        (json!({"tone": 5}), "invalid_param_type", "/tone"),
        (
            json!({"tone": {"shadows": 1.5}}),
            "invalid_param_type",
            "/tone/shadows",
        ),
        (
            json!({"denoise": {"mode": {"ai": null}}}),
            "invalid_param_type",
            "/denoise/mode",
        ),
        (
            json!({"look": {"lut_id": "../evil"}}),
            "invalid_param_value",
            "/look/lut_id",
        ),
        (
            json!({"profile": {"id": "dcp:xyz"}}),
            "invalid_param_value",
            "/profile/id",
        ),
        (
            json!({"curve": {"rgb": [[0.5, 0], [0.2, 1]]}}),
            "invalid_param_value",
            "/curve/rgb",
        ),
        (
            json!({"wb": {"mode": "custom", "relative": {"temp_mired_delta": 1, "tint_delta": 1}}}),
            "invalid_wb_overlay",
            "/wb",
        ),
        (json!({"wb": []}), "invalid_wb_overlay", "/wb"),
    ] {
        let err = load_preset(&preset_with(&json!({"params": params}))).expect_err("must fail");
        assert_eq!(
            (err.reason, err.pointer),
            (reason, format!("/params{pointer}")),
            "{params}"
        );
    }
    for params in [
        json!({"look": {"lut_id": "u_0123@1.0.0", "film_sim": null}}),
        json!({"profile": {"id": "camera_standard"}}),
        json!({"profile": {"id": "dcp:0123456789abcdef"}}),
    ] {
        let loaded = load_preset(&preset_with(&json!({"params": params}))).expect("valid ids");
        assert_eq!(loaded.file.params, params);
    }
}

// TC-UNIT-PRESET-020: an integer below a fractional bound (splits[0] >= 0.05) must clamp to the
// bound. Truncating it back to an integer made the clamp loop spin forever (nightly fuzz timeout).
#[test]
fn tc_unit_preset_020_integer_clamped_to_fractional_bound_terminates() {
    let splits = json!({"curve": {"parametric": {"splits": [0, 0.5, 1]}}});
    let bytes = preset_with(&json!({ "params": splits }));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(load_preset(&bytes).ok().map(Box::new)));
    let loaded = rx
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("load_preset must finish")
        .expect("clamped, not rejected");
    assert_eq!(
        loaded.file.params["curve"]["parametric"]["splits"],
        json!([0.05, 0.5, 0.95])
    );
    assert_eq!(loaded.report.clamped.len(), 1);
}
