#![allow(clippy::expect_used)]

use literaw_preset::{PresetFile, PresetGroup, preset_schema_json};
use serde::Deserialize;
use serde_json::Value;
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

// TC-UNIT-PRESET-005 (AC-L01-01, REQ-L01-14): missing optional/required fields, migration chain,
// newer params_schema_version (readonly_newer), clamping, and never-path reporting.
#[test]
#[ignore = "T-L01-03: preset loader (validate/migrate/clamp/LoadReport) not yet implemented"]
fn tc_unit_preset_005_validate_migrate_clamp_and_readonly_newer() {
    let root = fixtures_root();
    let _minimal = fs::read(root.join("valid/v01_minimal_tone.literaw-preset.json")).expect("read");
    let _newer =
        fs::read(root.join("valid/v27_newer_params_schema_v3.literaw-preset.json")).expect("read");
    let _clamped =
        fs::read(root.join("valid/v30_out_of_range_clamp_tone.literaw-preset.json")).expect("read");
    let _never =
        fs::read(root.join("valid/v31_contains_never_path.literaw-preset.json")).expect("read");
    let _old_ver = fs::read(root.join("invalid/i32_params_schema_version_1.literaw-preset.json"))
        .expect("read");
    unimplemented!(
        "T-L01-03: call preset loader + migrate_with_chain; verify defaults, readonly_newer=true, \
         LoadReport.clamped, LoadReport.ignored_paths, and E_PRESET_INVALID for params_schema_version < 2"
    );
}

// TC-UNIT-PRESET-006 (AC-L01-01, REQ-L01-14): unknown root fields preserved in `extra` and all
// 40 valid PRESET-SET files load cleanly without panic.
#[test]
#[ignore = "T-L01-03: preset loader preserving unknown root fields in extra not yet implemented"]
fn tc_unit_preset_006_unknown_root_fields_and_valid_set_load() {
    let manifest = load_manifest();
    let root = fixtures_root();
    assert_eq!(manifest.valid.len(), 40);
    let _unknown =
        fs::read(root.join("valid/v26_unknown_root_fields.literaw-preset.json")).expect("read");
    unimplemented!(
        "T-L01-03: load all 40 valid PRESET-SET fixtures via loader and verify v26 keeps \
         future_flag/vendor_meta/x_custom_note unchanged in PresetFile.extra"
    );
}

// TC-UNIT-PRESET-020 (AC-L01-01, REQ-L01-14, REQ-L01-15): all 60 invalid PRESET-SET files return
// E_PRESET_INVALID { reason, pointer } without panic or OOM.
#[test]
#[ignore = "T-L01-03: hardened parser with byte/depth/leaf limits not yet implemented"]
fn tc_unit_preset_020_corrupt_set_returns_e_preset_invalid() {
    let manifest = load_manifest();
    let root = fixtures_root();
    assert_eq!(manifest.invalid.len(), 60);
    for entry in &manifest.invalid {
        let _bytes = fs::read(root.join(&entry.path)).expect("read invalid fixture");
        let _ = (&entry.expected_reason, &entry.expected_pointer);
    }
    unimplemented!(
        "T-L01-03: parse all 60 invalid PRESET-SET fixtures (including 5 MiB, depth 64, 5000 leaves, \
         NaN string) and assert E_PRESET_INVALID with matching reason/pointer and no panic"
    );
}
