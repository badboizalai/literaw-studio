//! T-P13-02 — sidecar loader.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use literaw_io::sidecar::{
    LoadWarning, Loaded, MAX_SIDECAR_BYTES, Recovered, SidecarError, load, load_recovering,
};
use serde_json::{Value, json};

const HASH: &str = "b3:9f2c4e1a0b7d6c5e8f9a1b2c3d4e5f60";
const SIZE: u64 = 52_428_800;
const V3_FULL: &str = include_str!("fixtures/sidecars/v3/full.literaw.json");
const V1_FULL: &str = include_str!("fixtures/sidecars/v1/full.literaw.json");

/// Temp sidecar file, removed on drop.
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let p = std::env::temp_dir().join(format!(
            "literaw-load-{}-{name}.literaw.json",
            std::process::id()
        ));
        std::fs::write(&p, bytes).unwrap();
        Self(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn open(name: &str, doc: &Value) -> Result<Loaded, SidecarError> {
    let f = Tmp::new(name, doc.to_string().as_bytes());
    load(&f.0, HASH, SIZE).map(Option::unwrap)
}

fn minimal(params: &Value) -> Value {
    json!({
        "schema_version": 3,
        "source": { "filename": "a.RAF", "size": SIZE, "fast_hash": HASH, "kind": "raw" },
        "params": params,
    })
}

// TC-UNIT-SIDE-008: unknown fields survive open -> edit -> save at every level.
#[test]
fn unknown_fields_survive_edit_and_save() {
    let mut raw: Value = serde_json::from_str(V3_FULL).unwrap();
    raw["params"]["tone"]["future_knob"] = json!(7);
    raw["params"]["future_section"] = json!({ "a": [1] });
    raw["params"]["ai"] = json!({ "face": { "future_ai": true } });
    raw["ext"]["plugin_x"] = json!({ "v": 1 });
    raw["ai_meta"] = json!({ "m": "x" });
    raw["retouch"]["future_env"] = json!("keep");

    let mut l = open("008", &raw).unwrap();
    assert!(
        l.warnings
            .contains(&LoadWarning::UnknownFieldsKept { count: 4 })
    );
    l.doc.params.tone.shadows = 40;

    let saved = l.doc.to_value().unwrap();
    assert_eq!(saved["params"]["tone"]["shadows"], 40);
    assert_eq!(saved["params"]["tone"]["future_knob"], 7);
    assert_eq!(saved["params"]["future_section"], json!({ "a": [1] }));
    assert_eq!(saved["params"]["ai"]["face"]["future_ai"], true);
    assert_eq!(saved["ext"]["plugin_x"], json!({ "v": 1 }));
    assert_eq!(saved["ai_meta"], json!({ "m": "x" }));
    assert_eq!(saved["retouch"]["future_env"], "keep");
    assert_eq!(saved["retouch"]["layers"], raw["retouch"]["layers"]);

    // and survive a second round trip.
    let again = open("008b", &saved).unwrap();
    assert_eq!(again.doc.to_value().unwrap(), saved);
}

// TC-UNIT-SIDE-009: out-of-range is clamped, wrong type falls back to default, both warned.
#[test]
fn lenient_params_clamp_and_drop() {
    let l = open(
        "009",
        &minimal(&json!({ "tone": { "shadows": 250 }, "wb": { "mode": "x" } })),
    )
    .unwrap();
    assert_eq!(l.doc.params.tone.shadows, 100);
    assert_eq!(l.doc.params.wb, literaw_core::params::Wb::default());
    assert_eq!(
        l.warnings,
        vec![
            LoadWarning::DroppedInvalid {
                path: "/wb/mode".into()
            },
            LoadWarning::Clamped {
                path: "/tone/shadows".into()
            },
        ]
    );
}

// TC-UNIT-SIDE-009: nested arrays, cross-field rules and non-object sections never fail the load.
#[test]
fn lenient_params_handle_constraints() {
    let l = open(
        "009b",
        &minimal(&json!({
            "exposure": { "ev": -99.5 },
            "curve": { "rgb": [[0.6, 0.1], [0.2, 0.9]], "r": [[0.0, 1.5], [1.0, 1.0]] },
            "geometry": { "crop": { "x": 0.5, "w": 0.9 }, "rotate": 45 },
            "sharpen": { "radius": 1e39 },
            "tone": 5,
        })),
    )
    .unwrap();
    let p = l.doc.params;
    assert!((p.exposure.ev + 5.0).abs() < f32::EPSILON);
    assert!(p.curve.rgb.is_empty());
    assert_eq!(p.curve.r, vec![[0.0, 1.0], [1.0, 1.0]]);
    assert_eq!(p.geometry, literaw_core::params::Geometry::default());
    assert!((p.sharpen.radius - 1.0).abs() < f32::EPSILON);
    assert_eq!(l.warnings.len(), 7);

    // A key that looks like a pointer is an unknown field, not the leaf it names.
    let l = open("009e", &minimal(&json!({ "tone/shadows": 50 }))).unwrap();
    assert_eq!(l.doc.params.tone.shadows, 0);

    // A valid cross-field pair is not "fixed".
    let l = open(
        "009c",
        &minimal(&json!({ "geometry": { "crop": { "x": 0.5, "w": 0.5 } } })),
    )
    .unwrap();
    assert!(l.warnings.is_empty());
}

// TC-UNIT-SIDE-009: a broken root section is corrupt, never silently emptied.
#[test]
fn broken_root_sections_are_corrupt() {
    for (key, bad) in [
        ("masks", json!({})),
        ("masks", json!(vec![json!({}); 33])),
        ("retouch", json!({ "layers": 3 })),
        ("heal", json!([])),
    ] {
        let mut raw = minimal(&json!({}));
        raw[key] = bad;
        assert!(
            matches!(open("009d", &raw), Err(SidecarError::Corrupt(_))),
            "{key}"
        );
    }
}

// TC-UNIT-SIDE-012: changed source still applies params, warns, and the next save updates `source`.
#[test]
fn source_changed_warns_and_updates_source() {
    let mut raw = minimal(&json!({ "tone": { "shadows": 25 } }));
    raw["source"]["fast_hash"] = json!("b3:00000000000000000000000000000000");
    raw["source"]["size"] = json!(1);
    let l = open("012", &raw).unwrap();
    assert_eq!(l.doc.params.tone.shadows, 25);
    assert_eq!(l.warnings, vec![LoadWarning::SourceChanged]);
    let saved = l.doc.to_value().unwrap();
    assert_eq!(saved["source"]["fast_hash"], HASH);
    assert_eq!(saved["source"]["size"], SIZE);
}

// REQ-P13-26: size and depth limits, garbage input, missing file, newer and older versions.
#[test]
fn read_limits_and_versions() {
    let missing = std::env::temp_dir().join("literaw-load-missing.literaw.json");
    assert!(load(&missing, HASH, SIZE).unwrap().is_none());

    let big = vec![b' '; usize::try_from(MAX_SIDECAR_BYTES).unwrap() + 1];
    let f = Tmp::new("big", &big);
    assert!(matches!(
        load(&f.0, HASH, SIZE),
        Err(SidecarError::Corrupt("too_large"))
    ));

    let nest = |n: usize| (0..n).fold(json!(1), |v, _| json!([v]));
    let mut raw = minimal(&json!({}));
    raw["deep"] = nest(63); // root object + 63 arrays = 64
    assert!(open("deep-ok", &raw).is_ok());
    raw["deep"] = nest(64);
    assert!(matches!(
        open("deep", &raw),
        Err(SidecarError::Corrupt("too_deep"))
    ));

    for bytes in [&b"{\"schema_version\": 3"[..], &[0xff, 0xfe], b"[]", b""] {
        let f = Tmp::new("junk", bytes);
        assert!(matches!(
            load(&f.0, HASH, SIZE),
            Err(SidecarError::Corrupt(_))
        ));
    }

    assert!(matches!(
        open("newer", &json!({ "schema_version": 99 })),
        Err(SidecarError::Newer(99))
    ));

    let l = open("v1", &serde_json::from_str(V1_FULL).unwrap()).unwrap();
    assert_eq!(l.migrated_from, Some(1));
    assert_eq!(l.doc.schema_version_on_disk, 1);
}

fn recover(side: &std::path::Path) -> Recovered {
    load_recovering(side, HASH, SIZE, "20261219T093000").unwrap()
}

// TC-UNIT-SIDE-004: corrupt sidecar -> bytes kept as `.corrupt-<ts>`, valid `.bak` is used.
#[test]
fn corrupt_sidecar_recovers_from_bak() {
    let dir = std::env::temp_dir().join(format!("literaw-recover-bak-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let side = dir.join("a.RAF.literaw.json");
    let bak = dir.join("a.RAF.literaw.json.bak");
    let broken = b"{\"schema_version\": 3, \"params\": {";
    std::fs::write(&side, broken).unwrap();
    std::fs::write(
        &bak,
        minimal(&json!({ "tone": { "shadows": 42 } })).to_string(),
    )
    .unwrap();

    let r = recover(&side);
    assert!(r.from_bak);
    assert_eq!(r.loaded.unwrap().doc.params.tone.shadows, 42);
    let corrupt = r.corrupt.unwrap();
    assert!(
        corrupt
            .to_string_lossy()
            .contains(".corrupt-20261219T093000")
    );
    assert_eq!(std::fs::read(&corrupt).unwrap(), broken);
    assert!(bak.exists(), "the good backup must survive recovery");
    let _ = std::fs::remove_dir_all(&dir);
}

// TC-UNIT-SIDE-004: corrupt sidecar without a usable `.bak` -> no loaded doc (default), no crash.
#[test]
fn corrupt_sidecar_without_bak_falls_back_to_default() {
    let dir = std::env::temp_dir().join(format!("literaw-recover-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let side = dir.join("b.RAF.literaw.json");
    let broken = b"not json at all";
    std::fs::write(&side, broken).unwrap();
    std::fs::write(dir.join("b.RAF.literaw.json.bak"), b"also broken").unwrap();

    let r = recover(&side);
    assert!(!r.from_bak);
    assert!(r.loaded.is_none());
    assert_eq!(std::fs::read(r.corrupt.unwrap()).unwrap(), broken);
    assert!(!side.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// TC-UNIT-FX-011
#[test]
fn old_effects_sidecar_defaults_and_keeps_unknown_leaves() {
    let mut raw = minimal(&json!({"effects": {
        "grain": {"amount": 12, "future_grain": {"value": 8}},
        "glow": {"amount": 25}
    }}));
    let mut loaded = open("fx-old", &raw).unwrap();
    let effects = serde_json::to_value(&loaded.doc.params.effects).unwrap();
    assert_eq!(effects["grain"]["seed"], 0);
    assert_eq!(effects["vignette"]["highlights"], 0);
    assert_eq!(effects["glow"]["mode"], "bloom");
    assert_eq!(loaded.doc.to_value().unwrap()["params"], raw["params"]);

    raw["params"]["effects"]["grain"]["seed"] = json!(u32::MAX);
    raw["params"]["effects"]["vignette"]["highlights"] = json!(46);
    raw["params"]["effects"]["glow"]["mode"] = json!("orton");
    loaded = open("fx-new", &raw).unwrap();
    let saved = loaded.doc.to_value().unwrap();
    assert_eq!(saved["schema_version"], 3);
    assert_eq!(saved["params"], raw["params"]);
    assert_eq!(
        serde_json::to_value(&loaded.doc.params.effects).unwrap()["grain"]["seed"],
        u32::MAX
    );
}
