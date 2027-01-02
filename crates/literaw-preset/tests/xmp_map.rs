#![allow(clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use literaw_core::params::params_schema;
use literaw_preset::xmp::{
    ALLOWED_SOURCES, CRS_NS, L01_RELATIVE_WB_TARGETS, MapKind, Transform, XMP_MAP_TOML,
    XmpMapError, default_xmp_map, validate_xmp_map_toml,
};
use literaw_preset::{PresetClass, rule_of};
use serde_json::Value;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn collect_schema_leaves(root: &Value, node: &Value, path: &str, out: &mut BTreeSet<String>) {
    let target = node["$ref"]
        .as_str()
        .and_then(|r| root.pointer(r.trim_start_matches('#')))
        .unwrap_or(node);
    match target["properties"].as_object() {
        Some(props) => {
            for (key, child) in props {
                collect_schema_leaves(root, child, &format!("{path}/{key}"), out);
            }
        }
        None => {
            out.insert(path.to_owned());
        }
    }
}

// TC-UNIT-XMP-002: xmp_map.toml v1 parses, passes validator, and satisfies all key invariants.
#[test]
fn xmp_map_toml_validates_and_matches_schema_targets() {
    let map = default_xmp_map().expect("embedded xmp_map.toml must be valid");
    assert_eq!(map.version, 1);
    assert_eq!(map.namespace, CRS_NS);
    assert_eq!(
        map.common_set.len(),
        68,
        "COMMON_SET must contain 68 fields"
    );

    let root = params_schema();
    let mut leaves = BTreeSet::new();
    collect_schema_leaves(&root, &root, "", &mut leaves);

    for entry in &map.entry {
        if let Some(target) = &entry.target
            && !target.starts_with('@')
        {
            if L01_RELATIVE_WB_TARGETS.contains(&target.as_str()) {
                continue;
            }
            let pointer = format!("/{}", target.replace('.', "/"));
            assert!(
                leaves.contains(&pointer),
                "target {target} ({pointer}) missing from params_schema()"
            );
            let (class, group) =
                rule_of(&pointer).unwrap_or_else(|| panic!("unclassified target {pointer}"));
            assert_ne!(
                class,
                PresetClass::Never,
                "target {target} must not be PresetClass::Never"
            );
            assert!(group.is_some(), "target {target} must have a PresetGroup");
        }
    }

    // Required CHG-0107 entries
    let tint = map.lookup("Tint").expect("Tint entry");
    assert_eq!(tint.kind, MapKind::Approx);
    assert_eq!(tint.target.as_deref(), Some("wb.tint"));
    assert_eq!(
        tint.transform,
        Some(Transform::PiecewiseLinear {
            points: vec![[0.0, 0.0], [50.0, 50.0], [100.0, 100.0], [150.0, 150.0]],
        })
    );

    let vig_hl = map
        .lookup("PostCropVignetteHighlightContrast")
        .expect("PostCropVignetteHighlightContrast entry");
    assert_eq!(vig_hl.kind, MapKind::Approx);
    assert_eq!(
        vig_hl.target.as_deref(),
        Some("effects.vignette.highlights")
    );

    let vig_style = map
        .lookup("PostCropVignetteStyle")
        .expect("PostCropVignetteStyle entry");
    assert_eq!(vig_style.kind, MapKind::Approx);
    assert_eq!(vig_style.target, None);
    assert_eq!(
        vig_style.note_key.as_deref(),
        Some("common.xmp_import.note.vignette_style_fixed")
    );

    let incr_temp = map
        .lookup("IncrementalTemperature")
        .expect("IncrementalTemperature entry");
    assert_eq!(
        incr_temp.target.as_deref(),
        Some("wb.relative.temp_mired_delta")
    );
    assert_eq!(incr_temp.transform, Some(Transform::Scale { k: -3.0 }));

    let grain_freq = map.lookup("GrainFrequency").expect("GrainFrequency entry");
    assert_eq!(
        grain_freq.target.as_deref(),
        Some("effects.grain.roughness")
    );
    assert_eq!(
        grain_freq.transform,
        Some(Transform::Affine { a: -1.0, b: 100.0 })
    );

    // Prefix lookups work
    assert_eq!(
        map.lookup("Table_0123456789ABCDEF").map(|e| e.kind),
        Some(MapKind::Unsupported)
    );
    assert_eq!(
        map.lookup("DefringePurpleAmount").map(|e| e.kind),
        Some(MapKind::Unsupported)
    );
    assert_eq!(
        map.lookup("UprightVersion").map(|e| e.kind),
        Some(MapKind::Unsupported)
    );

    // Every common_set field resolves in the map
    for field in &map.common_set {
        assert!(
            map.lookup(field).is_some(),
            "common_set field {field} is not matched by any entry"
        );
    }
}

// TC-UNIT-XMP-002: AC-L02-02 — validator fails with line number on unknown target or Never-class target.
#[test]
fn validator_rejects_bad_targets_and_reports_line_numbers() {
    let unknown_target_toml = r#"
version = 1
namespace = "http://ns.adobe.com/camera-raw-settings/1.0/"
common_set = []

[[entry]]
crs = "FakeSlider"
kind = "approx"
target = "tone.does_not_exist"
transform = { op = "id" }
source = ["S3"]
"#;
    let err = validate_xmp_map_toml(unknown_target_toml).expect_err("must reject unknown target");
    match err {
        XmpMapError::Validation(errs) => {
            assert!(
                errs.iter()
                    .any(|e| e.message.contains("tone.does_not_exist") && e.line == Some(9)),
                "expected line 9 error for unknown target, got {errs:?}"
            );
        }
        other @ XmpMapError::Parse(_) => panic!("expected validation error, got {other:?}"),
    }

    let never_target_toml = r#"
version = 1
namespace = "http://ns.adobe.com/camera-raw-settings/1.0/"
common_set = []

[[entry]]
crs = "CropLeft"
kind = "exact"
target = "geometry.crop.x"
transform = { op = "id" }
source = ["R1"]

[[entry]]
crs = "GrainSeed"
kind = "approx"
target = "effects.grain.seed"
transform = { op = "id" }
source = ["R1"]
"#;
    let err = validate_xmp_map_toml(never_target_toml).expect_err("must reject Never targets");
    match err {
        XmpMapError::Validation(errs) => {
            assert!(
                errs.iter()
                    .any(|e| e.message.contains("geometry.crop.x") && e.line == Some(9)),
                "expected line 9 error for geometry.crop.x, got {errs:?}"
            );
            assert!(
                errs.iter()
                    .any(|e| e.message.contains("effects.grain.seed") && e.line == Some(16)),
                "expected line 16 error for effects.grain.seed, got {errs:?}"
            );
        }
        other @ XmpMapError::Parse(_) => panic!("expected validation error, got {other:?}"),
    }

    let bad_source_toml = r#"
version = 1
namespace = "http://ns.adobe.com/camera-raw-settings/1.0/"
common_set = []

[[entry]]
crs = "Exposure2012"
kind = "exact"
target = "exposure.ev"
transform = { op = "id" }
source = ["SDK"]
"#;
    assert!(
        validate_xmp_map_toml(bad_source_toml).is_err(),
        "must reject unknown source code"
    );
}

const BANDS: &[&str] = &[
    "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta",
];

/// Parses the human-readable `contracts/xmp-map.md` into `(crs_or_prefix -> expected MapKind)`
/// and extracts the 68-field `COMMON_SET` from §7.
fn parse_human_contract(md: &str) -> (BTreeMap<String, MapKind>, Vec<String>) {
    let mut section = 0u32;
    let mut expected: BTreeMap<String, MapKind> = BTreeMap::new();
    let mut common_set: Vec<String> = Vec::new();
    let mut in_common_set = false;

    for line in md.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            in_common_set = false;
            section = rest
                .chars()
                .next()
                .and_then(|c| c.to_digit(10))
                .unwrap_or(0);
            if section == 7 {
                in_common_set = true;
            }
            continue;
        }

        if in_common_set {
            if line.trim().is_empty() || line.starts_with("Ghi chú") {
                if !common_set.is_empty() {
                    in_common_set = false;
                }
                continue;
            }
            // Extract backticked CSV segments and expand "24 trường HSL".
            for part in line.split('`').skip(1).step_by(2) {
                for item in part.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    common_set.push(item.to_owned());
                }
            }
            if line.contains("24 trường HSL") {
                // Insert the 24 HSL fields right after ParametricHighlights.
                if let Some(pos) = common_set.iter().position(|s| s == "ParametricHighlights") {
                    let mut hsl = Vec::with_capacity(24);
                    for prefix in [
                        "HueAdjustment",
                        "SaturationAdjustment",
                        "LuminanceAdjustment",
                    ] {
                        for band in BANDS {
                            hsl.push(format!("{prefix}{band}"));
                        }
                    }
                    let insert_at = pos + 1;
                    common_set.splice(insert_at..insert_at, hsl);
                }
            }
            continue;
        }

        if !(1..=6).contains(&section) || !line.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = line.split('|').map(str::trim).collect();
        if cols.len() < 4
            || cols[1] == "crs"
            || cols[1].starts_with("---")
            || cols[1].starts_with('(')
        {
            continue;
        }

        let crs_col = cols[1];
        let kind = if section == 6 {
            MapKind::Unsupported
        } else {
            match cols[2] {
                "E" => MapKind::Exact,
                "A" => MapKind::Approx,
                "U" => MapKind::Unsupported,
                "M" => MapKind::Metadata,
                _ => continue,
            }
        };

        let mut tokens: Vec<String> = Vec::new();
        let crs_part = crs_col.split("không kèm").next().unwrap_or(crs_col);
        for tok in crs_part.split('`').skip(1).step_by(2) {
            expand_crs_token(tok, &mut tokens);
        }
        for tok in tokens {
            // WhiteBalance appears in 4 rows in §3 (M, A, E, U); in xmp_map.toml it is one Approx entry.
            if tok == "WhiteBalance" {
                expected.insert(tok, MapKind::Approx);
            } else {
                expected.insert(tok, kind);
            }
        }
    }

    (expected, common_set)
}

fn expand_crs_token(tok: &str, out: &mut Vec<String>) {
    match tok {
        "ToneCurvePV2012Red/Green/Blue" => {
            for c in ["Red", "Green", "Blue"] {
                out.push(format!("ToneCurvePV2012{c}"));
            }
        }
        "ParametricShadows/Darks/Lights/Highlights" => {
            for s in ["Shadows", "Darks", "Lights", "Highlights"] {
                out.push(format!("Parametric{s}"));
            }
        }
        "ParametricShadowSplit/MidtoneSplit/HighlightSplit" => {
            for s in ["ShadowSplit", "MidtoneSplit", "HighlightSplit"] {
                out.push(format!("Parametric{s}"));
            }
        }
        "HueAdjustment{Band}" => {
            for b in BANDS {
                out.push(format!("HueAdjustment{b}"));
            }
        }
        "SaturationAdjustment{Band}" => {
            for b in BANDS {
                out.push(format!("SaturationAdjustment{b}"));
            }
        }
        "LuminanceAdjustment{Band}" => {
            for b in BANDS {
                out.push(format!("LuminanceAdjustment{b}"));
            }
        }
        "ColorGrade{Shadow,Midtone,Highlight,Global}Hue" => {
            for w in ["Shadow", "Midtone", "Highlight", "Global"] {
                out.push(format!("ColorGrade{w}Hue"));
            }
        }
        "ColorGrade{…}Sat" => {
            for w in ["Shadow", "Midtone", "Highlight", "Global"] {
                out.push(format!("ColorGrade{w}Sat"));
            }
        }
        "ColorGrade{Shadow,Midtone,Highlight,Global}Lum" => {
            for w in ["Shadow", "Midtone", "Highlight", "Global"] {
                out.push(format!("ColorGrade{w}Lum"));
            }
        }
        "SplitToningShadowHue/Saturation" => {
            out.push("SplitToningShadowHue".into());
            out.push("SplitToningShadowSaturation".into());
        }
        "SplitToningHighlightHue/Saturation" => {
            out.push("SplitToningHighlightHue".into());
            out.push("SplitToningHighlightSaturation".into());
        }
        "PostCropVignetteAmount/Midpoint/Feather/Roundness" => {
            for s in ["Amount", "Midpoint", "Feather", "Roundness"] {
                out.push(format!("PostCropVignette{s}"));
            }
        }
        "PerspectiveVertical/Horizontal/Rotate/Scale/Aspect/X/Y" => {
            for s in [
                "Vertical",
                "Horizontal",
                "Rotate",
                "Scale",
                "Aspect",
                "X",
                "Y",
            ] {
                out.push(format!("Perspective{s}"));
            }
        }
        "GrayMixer{Band}" => {
            for b in BANDS {
                out.push(format!("GrayMixer{b}"));
            }
        }
        "CropTop/Left/Bottom/Right/Angle" => {
            for s in ["Top", "Left", "Bottom", "Right", "Angle"] {
                out.push(format!("Crop{s}"));
            }
        }
        "rdf:Alt" => {}
        other => out.push(other.to_owned()),
    }
}

// TC-UNIT-XMP-002: human table contracts/xmp-map.md and machine table resources/xmp/xmp_map.toml match 1-to-1.
#[test]
fn xmp_map_matches_human_contract_table() {
    let md_path = repo_root().join("specs/features/SPEC-L02-xmp-import/contracts/xmp-map.md");
    let md = fs::read_to_string(&md_path).expect("read xmp-map.md");
    let (human_entries, human_common_set) = parse_human_contract(&md);

    let map = validate_xmp_map_toml(XMP_MAP_TOML).expect("valid xmp_map.toml");

    // 1. Compare COMMON_SET
    assert_eq!(human_common_set.len(), 68, "parsed human COMMON_SET len");
    assert_eq!(
        map.common_set, human_common_set,
        "xmp_map.toml common_set must match contracts/xmp-map.md §7"
    );

    // 2. Build machine table key -> MapKind (using `<prefix>*` for crs_prefix entries)
    let mut machine_entries: BTreeMap<String, MapKind> = BTreeMap::new();
    for entry in &map.entry {
        let key = match (&entry.crs, &entry.crs_prefix) {
            (Some(c), None) => c.clone(),
            (None, Some(p)) => format!("{p}*"),
            other => panic!("entry must have exactly one of crs or crs_prefix: {other:?}"),
        };
        let prev = machine_entries.insert(key.clone(), entry.kind);
        assert!(prev.is_none(), "duplicate entry key {key} in xmp_map.toml");
    }

    let missing_in_toml: Vec<_> = human_entries
        .keys()
        .filter(|k| !machine_entries.contains_key(*k))
        .collect();
    let extra_in_toml: Vec<_> = machine_entries
        .keys()
        .filter(|k| !human_entries.contains_key(*k))
        .collect();
    assert!(
        missing_in_toml.is_empty() && extra_in_toml.is_empty(),
        "human/machine table mismatch:\n  missing in toml: {missing_in_toml:?}\n  extra in toml: {extra_in_toml:?}"
    );

    for (key, expected_kind) in &human_entries {
        let actual_kind = machine_entries[key];
        assert_eq!(
            actual_kind, *expected_kind,
            "kind mismatch for {key}: toml={actual_kind:?}, md={expected_kind:?}"
        );
    }
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk_files(&p, out);
            } else {
                out.push(p);
            }
        }
    }
}

fn parse_logged_crs(sources_md: &str) -> BTreeSet<String> {
    let section4 = sources_md
        .split("## 4.")
        .nth(1)
        .expect("section 4 exists")
        .split("## 5.")
        .next()
        .expect("section 5 follows");

    let mut logged_crs: BTreeSet<String> = BTreeSet::new();
    for line in section4.lines().filter(|l| l.starts_with('|')) {
        let first_col = line.split('|').nth(1).unwrap_or("").trim();
        if first_col == "crs" || first_col.starts_with("---") {
            continue;
        }
        for tok in first_col.split('`').skip(1).step_by(2) {
            if tok == "MidtoneSplit" || tok == "HighlightSplit" {
                logged_crs.insert(format!("Parametric{tok}"));
            } else {
                logged_crs.insert(tok.to_owned());
            }
        }
    }
    logged_crs
}

// TC-UNIT-XMP-007: clean-room sources, transform §4 log, dependency scan, and resources/ hygiene.
#[test]
fn clean_room_sources_transform_log_and_resources_hygiene() {
    let root = repo_root();
    let map = default_xmp_map().expect("embedded xmp_map.toml must be valid");

    // 1. Every entry's source ⊆ {S1, S2, S3, R1, R2}; Exact/Approx must declare non-empty source.
    for entry in &map.entry {
        for src in &entry.source {
            assert!(
                ALLOWED_SOURCES.contains(&src.as_str()),
                "forbidden source {src:?} on entry {:?}",
                entry.crs.as_deref().or(entry.crs_prefix.as_deref())
            );
        }
        if matches!(entry.kind, MapKind::Exact | MapKind::Approx) {
            assert!(
                !entry.source.is_empty(),
                "Exact/Approx entry {:?} must declare clean-room source",
                entry.crs.as_deref().or(entry.crs_prefix.as_deref())
            );
        }
    }

    // 2. Every numeric/calibration transform != id has a row in contracts/clean-room-sources.md §4.
    let sources_md = fs::read_to_string(
        root.join("specs/features/SPEC-L02-xmp-import/contracts/clean-room-sources.md"),
    )
    .expect("read clean-room-sources.md");
    let logged_crs = parse_logged_crs(&sources_md);

    for entry in &map.entry {
        let needs_log = matches!(
            entry.transform,
            Some(
                Transform::Scale { .. }
                    | Transform::Affine { .. }
                    | Transform::PiecewiseLinear { .. }
                    | Transform::Div100
            )
        ) || (entry.kind == MapKind::Approx && entry.target.is_none());

        if needs_log {
            let name = entry.crs.as_deref().expect("crs name");
            assert!(
                logged_crs.contains(name),
                "entry {name} with transform {:?} is missing from clean-room-sources.md §4",
                entry.transform
            );
        }
    }

    // 3. No prohibited crate names in Cargo.lock.
    let lock = fs::read_to_string(root.join("Cargo.lock")).expect("read Cargo.lock");
    for line in lock.lines() {
        if let Some(pkg) = line.strip_prefix("name = \"") {
            let lower = pkg.trim_end_matches('"').to_ascii_lowercase();
            for banned in ["adobe", "xmp-toolkit", "dng-sdk"] {
                assert!(
                    !lower.contains(banned),
                    "Cargo.lock contains prohibited crate {lower}"
                );
            }
        }
    }

    // 4. resources/ contains no .dcp, .lrtemplate, or .xmp files.
    let mut resource_files = Vec::new();
    walk_files(&root.join("resources"), &mut resource_files);
    for path in resource_files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        assert!(
            !matches!(ext.as_str(), "dcp" | "lrtemplate" | "xmp"),
            "prohibited file in resources/: {}",
            path.display()
        );
    }

    // 5. testdata/xmp/README.md lists every fixture in testdata/xmp/{hostile,set}.
    let readme = fs::read_to_string(root.join("testdata/xmp/README.md")).expect("read README");
    for sub in ["hostile", "set"] {
        let dir = root.join("testdata/xmp").join(sub);
        if !dir.exists() {
            continue;
        }
        let mut fixtures = Vec::new();
        walk_files(&dir, &mut fixtures);
        for f in fixtures {
            let rel = format!(
                "{sub}/{}",
                f.file_name().expect("file name").to_string_lossy()
            );
            assert!(
                readme.contains(&format!("`{rel}`")),
                "fixture {rel} missing from testdata/xmp/README.md"
            );
        }
    }
}
