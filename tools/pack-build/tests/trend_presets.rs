#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::float_cmp,
    clippy::too_many_lines
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use literaw_io::context::{CONTEXT_IDS, ContextCatalog};
use literaw_preset::{
    PresetFile, PresetGroup, PresetName, ProvenanceSource, load_preset, preset_schema_json,
};
use pack_build::{build_all_candidates, find_forbidden_terms, validate_candidate};
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn repo_root() -> &'static Path {
    Path::new(ROOT)
}

fn read_json(rel: &str) -> Value {
    let path = repo_root().join(rel);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// TC-UNIT-TRD-001
#[test]
fn all_40_candidates_match_l01_schema_and_requirements() {
    let candidates = build_all_candidates(repo_root()).expect("build 40 candidates");
    assert_eq!(candidates.len(), 40, "expected 40 trend candidates");

    let schema: Value = serde_json::from_str(&preset_schema_json()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let catalog = ContextCatalog::load_bundled().unwrap().catalog;

    let mut ids = BTreeSet::new();
    for preset in &candidates {
        assert!(ids.insert(preset.id.clone()), "duplicate id {}", preset.id);

        // On-disk file in content/trend/presets/<id>.literaw-preset.json matches generated output.
        let disk_path = repo_root()
            .join("content/trend/presets")
            .join(format!("{}.literaw-preset.json", preset.id));
        let disk_bytes =
            fs::read(&disk_path).unwrap_or_else(|e| panic!("missing {}: {e}", disk_path.display()));
        let loaded = load_preset(&disk_bytes)
            .unwrap_or_else(|e| panic!("load_preset failed for {}: {e:?}", preset.id));
        assert!(
            loaded.report.ignored_paths.is_empty(),
            "{} had ignored_paths: {:?}",
            preset.id,
            loaded.report.ignored_paths
        );
        assert!(
            loaded.report.clamped.is_empty(),
            "{} had clamped values: {:?}",
            preset.id,
            loaded.report.clamped
        );
        assert_eq!(
            &loaded.file, preset,
            "on-disk preset {} differs from generator output",
            preset.id
        );

        // Full JSON Schema 2020-12 check.
        let value = serde_json::to_value(preset).unwrap();
        validator
            .validate(&value)
            .unwrap_or_else(|e| panic!("schema error in {}: {e}", preset.id));

        // REQ-L04-17: provenance, canonical contexts, skin_protect >= max(40, ctx.min), amount <= 100, vi/en Text.
        validate_candidate(preset)
            .unwrap_or_else(|e| panic!("validate_candidate failed for {}: {e}", preset.id));

        assert!(
            matches!(
                preset.provenance.source,
                ProvenanceSource::Research | ProvenanceSource::Internal
            ),
            "{}: source must be research or internal",
            preset.id
        );
        assert!(
            preset.amount_default <= 100,
            "{}: amount_default > 100",
            preset.id
        );
        assert!(
            !preset.context.is_empty(),
            "{}: context must not be empty",
            preset.id
        );

        let mut min_sp: u8 = 40;
        for ctx in &preset.context {
            assert!(
                CONTEXT_IDS.contains(&ctx.as_str()),
                "{}: non-canonical context {ctx}",
                preset.id
            );
            let prof = catalog.get(ctx).expect("canonical profile exists");
            min_sp = min_sp.max(prof.presets.skin_protect_min);
        }
        for ctx in &preset.avoid_context {
            assert!(
                CONTEXT_IDS.contains(&ctx.as_str()),
                "{}: non-canonical avoid_context {ctx}",
                preset.id
            );
            assert!(
                !preset.context.contains(ctx),
                "{}: context {ctx} also in avoid_context",
                preset.id
            );
        }
        let sp = preset.skin_protect.expect("skin_protect must be set");
        assert!(
            sp >= min_sp,
            "{}: skin_protect {sp} < required min {min_sp}",
            preset.id
        );

        match &preset.name {
            PresetName::Text { vi, en } => {
                assert!(!vi.trim().is_empty(), "{}: empty name.vi", preset.id);
                assert!(
                    en.as_deref().is_some_and(|s| !s.trim().is_empty()),
                    "{}: empty name.en",
                    preset.id
                );
            }
            PresetName::Key { .. } => {
                panic!("{}: pack preset must use PresetName::Text", preset.id)
            }
        }
        match &preset.description {
            Some(PresetName::Text { vi, en }) => {
                assert!(!vi.trim().is_empty(), "{}: empty description.vi", preset.id);
                assert!(
                    en.as_deref().is_some_and(|s| !s.trim().is_empty()),
                    "{}: empty description.en",
                    preset.id
                );
            }
            _ => panic!(
                "{}: pack preset must have PresetName::Text description",
                preset.id
            ),
        }
    }
}

// TC-UNIT-TRD-001
#[test]
fn wb_mired_conversion_dropped_fields_and_r03_recipes() {
    let candidates = build_all_candidates(repo_root()).expect("build 40 candidates");
    let by_id = |id: &str| -> &PresetFile {
        candidates
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("missing candidate {id}"))
    };

    // WB mired factor = -3 per research temp unit (L01 amount-rules.md §5).
    // vn-kem-01 has temp: 8, tint: 5 -> temp_mired_delta: -24.0, tint_delta: 5
    let kem = by_id("vn_kem_01");
    assert_eq!(kem.params["wb"]["relative"]["temp_mired_delta"], -24.0);
    assert_eq!(kem.params["wb"]["relative"]["tint_delta"], 5);
    assert!(kem.groups.contains(&PresetGroup::Wb));

    // vn-han-01 has temp: -4, tint: 0 -> temp_mired_delta: 12.0, tint_delta: 0
    let han = by_id("vn_han_01");
    assert_eq!(han.params["wb"]["relative"]["temp_mired_delta"], 12.0);
    assert_eq!(han.params["wb"]["relative"]["tint_delta"], 0);

    // cn-ccd-01 has unsupported chromatic_aberration & date_stamp -> recorded in dropped_fields.
    let ccd = by_id("cn_ccd_01");
    assert!(
        ccd.provenance
            .dropped_fields
            .iter()
            .any(|f| f == "effects.chromatic_aberration")
    );
    assert!(
        ccd.provenance
            .dropped_fields
            .iter()
            .any(|f| f == "effects.date_stamp")
    );

    // cn-qingcheng-01 maps grading.midtones -> grading.mids.
    let qc = by_id("cn_qingcheng_01");
    assert_eq!(qc.params["grading"]["mids"]["h"], 57);
    assert_eq!(qc.params["grading"]["mids"]["s"], 0);

    // Skin-tone presets use opt-in R03 retouch_recipe (REQ-L04-20, DEC-076).
    for id in ["vn_trong_lanh_01", "cn_lengbai_01", "cn_naiyouji_01"] {
        let p = by_id(id);
        let recipe = p
            .retouch_recipe
            .as_ref()
            .unwrap_or_else(|| panic!("{id} must have retouch_recipe"));
        assert!(recipe.skin_tone.is_some(), "{id} must set skin_tone");
        assert!(
            p.groups.contains(&PresetGroup::Retouch),
            "{id} must include opt-in retouch group"
        );
    }

    // vn_src_06 must NOT change skin tone (no retouch_recipe).
    assert!(by_id("vn_src_06").retouch_recipe.is_none());

    // Corporate presets must have no LUT, no grain, no skin_tone != keep (REQ-L04-07).
    for p in candidates
        .iter()
        .filter(|p| p.context.iter().any(|c| c == "corporate"))
    {
        assert!(p.assets.lut.is_none(), "{}: corporate preset has LUT", p.id);
        assert!(
            p.params.pointer("/look/lut_id").is_none(),
            "{}: corporate preset has look.lut_id",
            p.id
        );
        let grain = p
            .params
            .pointer("/effects/grain/amount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        assert_eq!(grain, 0, "{}: corporate preset has grain", p.id);
        assert!(
            p.retouch_recipe
                .as_ref()
                .and_then(|r| r.skin_tone.as_deref())
                .is_none_or(|t| t == "keep"),
            "{}: corporate preset changes skin_tone",
            p.id
        );
    }
}

// TC-UNIT-CTX-006
#[test]
fn forbidden_terms_scanner_and_locale_parity() {
    // Scanner catches forbidden terms (case-insensitive), respects word boundaries for "portra",
    // and allows "đen trắng".
    assert!(!find_forbidden_terms("Tone Douyin trắng sáng").is_empty());
    assert!(!find_forbidden_terms("Film Kodak Portra").is_empty());
    assert!(!find_forbidden_terms("Portra 400").is_empty());
    assert!(!find_forbidden_terms("Morandi muted").is_empty());
    assert!(!find_forbidden_terms("Maillard warm").is_empty());
    assert!(!find_forbidden_terms("王家卫 retro").is_empty());
    assert!(!find_forbidden_terms("Whitening skin").is_empty());
    assert!(find_forbidden_terms("Đen trắng / Monochrome").is_empty());
    assert!(find_forbidden_terms("Soft portraits for weddings").is_empty());

    // Validator rejects bad LUT license, too-low skin_protect, and corporate grain.
    let mut bad_lut = build_all_candidates(repo_root()).unwrap().remove(0);
    bad_lut.assets.lut = Some(literaw_preset::AssetRef {
        file: "assets/luts/test.cube".into(),
        sha256: "0".repeat(64),
        input_space: Some("display_srgb".into()),
        license: "Proprietary-Unknown".into(),
    });
    assert!(validate_candidate(&bad_lut).is_err());

    let mut bad_sp = build_all_candidates(repo_root()).unwrap().remove(0);
    bad_sp.context = vec!["corporate".into()];
    bad_sp.skin_protect = Some(60); // corporate requires >= 80
    assert!(validate_candidate(&bad_sp).is_err());

    let candidates = build_all_candidates(repo_root()).expect("build 40 candidates");
    let vi = read_json("locales/vi.json");
    let en = read_json("locales/en.json");
    let zh = read_json("locales/zh-CN.json");

    // Scan published L04 locale sections (context.*, common.context.*, common.preset.*) across vi/en/zh.
    for (lang, root) in [("vi", &vi), ("en", &en), ("zh-CN", &zh)] {
        for ptr in ["/context", "/common/context", "/common/preset"] {
            if let Some(section) = root.pointer(ptr) {
                let mut stack = vec![section];
                while let Some(node) = stack.pop() {
                    match node {
                        Value::String(s) => {
                            assert!(
                                find_forbidden_terms(s).is_empty(),
                                "{lang} {ptr} contains forbidden term in: {s}"
                            );
                        }
                        Value::Object(map) => stack.extend(map.values()),
                        Value::Array(arr) => stack.extend(arr.iter()),
                        _ => {}
                    }
                }
            }
        }
    }

    // Check every candidate preset has clean vi/en text and matching locale tool-leaf.
    for preset in &candidates {
        if let PresetName::Text { vi: n_vi, en: n_en } = &preset.name {
            assert!(
                find_forbidden_terms(n_vi).is_empty(),
                "{} name.vi has forbidden term: {n_vi}",
                preset.id
            );
            if let Some(s) = n_en {
                assert!(
                    find_forbidden_terms(s).is_empty(),
                    "{} name.en has forbidden term: {s}",
                    preset.id
                );
            }
        }
        if let Some(PresetName::Text { vi: d_vi, en: d_en }) = &preset.description {
            assert!(
                find_forbidden_terms(d_vi).is_empty(),
                "{} description.vi has forbidden term: {d_vi}",
                preset.id
            );
            if let Some(s) = d_en {
                assert!(
                    find_forbidden_terms(s).is_empty(),
                    "{} description.en has forbidden term: {s}",
                    preset.id
                );
            }
        }

        for (lang, root) in [("vi", &vi), ("en", &en)] {
            let leaf = root
                .pointer(&format!("/preset/builtin/{}", preset.id))
                .unwrap_or_else(|| panic!("missing {lang} key preset.builtin.{}", preset.id));
            let label = leaf["label"].as_str().unwrap();
            let short = leaf["tooltip_short"].as_str().unwrap();
            let long = leaf["tooltip_long"].as_str().unwrap();
            let anchor = leaf["guide_anchor"].as_str().unwrap();
            assert!(
                label.chars().count() <= 28,
                "{lang} preset.builtin.{}.label > 28 chars: {label}",
                preset.id
            );
            assert!(
                short.chars().count() <= 80,
                "{lang} preset.builtin.{}.tooltip_short > 80 chars: {short}",
                preset.id
            );
            assert!(!long.trim().is_empty());
            assert_eq!(anchor, "09-preset-va-ngu-canh#goi-preset");

            for text in [label, short, long] {
                assert!(
                    find_forbidden_terms(text).is_empty(),
                    "{lang} preset.builtin.{} has forbidden term in: {text}",
                    preset.id
                );
            }
        }

        // Every tag used by candidate must have common.preset.tag.<tag> in both vi and en.
        for tag in &preset.tags {
            for (lang, root) in [("vi", &vi), ("en", &en)] {
                let val = root
                    .pointer(&format!("/common/preset/tag/{tag}"))
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| panic!("missing {lang} key common.preset.tag.{tag}"));
                assert!(!val.trim().is_empty());
                assert!(
                    find_forbidden_terms(val).is_empty(),
                    "{lang} common.preset.tag.{tag} has forbidden term: {val}"
                );
            }
        }
    }
}
