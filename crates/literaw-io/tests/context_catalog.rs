use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const SPEC: &str = "specs/features/SPEC-L04-context-profiles-trend-pack/contracts";

fn read_json(path: &str) -> Value {
    let contents = fs::read_to_string(Path::new(ROOT).join(path))
        .unwrap_or_else(|err| panic!("{path}: {err}"));
    serde_json::from_str(&contents).unwrap_or_else(|err| panic!("{path}: {err}"))
}

fn catalog() -> Value {
    read_json("resources/context/profiles.v1.json")
}

// TC-UNIT-CTX-001
#[test]
fn catalog_matches_schema_and_research() {
    let catalog = catalog();
    let schema = read_json(&format!("{SPEC}/context_profile.schema.json"));
    jsonschema::validator_for(&schema)
        .unwrap()
        .validate(&catalog)
        .unwrap();

    let research = read_json("docs/06-research/context_profiles.json");
    let source = research["contexts"].as_array().unwrap();
    let profiles = catalog["profiles"].as_array().unwrap();
    let ids: BTreeSet<_> = profiles.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 15);
    assert_eq!(
        ids,
        source
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect::<BTreeSet<_>>()
    );

    for (order, profile) in profiles.iter().enumerate() {
        let id = profile["id"].as_str().unwrap();
        let row = source.iter().find(|row| row["id"] == id).unwrap();
        let retouch = &profile["retouch"];
        assert_eq!(profile["ui"]["order"], json!(order), "{id}");
        assert_eq!(profile["tone_defaults"], row["tone"], "{id}");
        assert_eq!(
            retouch["retouch_level_default"], row["skin_retouch_level"],
            "{id}"
        );
        for field in ["default_smoothing_pct", "liquify_max_pct", "grain_level"] {
            assert_eq!(retouch[field], row[field], "{id}.{field}");
        }
        let targets = &research["global_skin_targets"];
        let target = if id == "corporate" {
            "max_delta_L_corporate"
        } else {
            "max_delta_L_default"
        };
        assert_eq!(retouch["max_delta_L"], targets[target], "{id}");
        assert_eq!(
            profile["provenance"]["confidence"], row["confidence"],
            "{id}"
        );
        assert_eq!(
            profile["avoid"].as_array().unwrap().len(),
            row["avoid"].as_array().unwrap().len(),
            "{id}"
        );
    }
}

// TC-UNIT-CTX-001
#[test]
fn retouch_matches_r06_snapshot() {
    let snapshot = include_str!(
        "../../../specs/features/SPEC-R06-beauty-guardrails/contracts/context-defaults.md"
    );
    for profile in catalog()["profiles"].as_array().unwrap() {
        let id = profile["id"].as_str().unwrap();
        let row = snapshot
            .lines()
            .find(|line| line.starts_with(&format!("| {id} |")))
            .unwrap();
        let expected: Vec<u64> = row
            .split('|')
            .skip(2)
            .take(7)
            .map(|cell| cell.trim().parse().unwrap())
            .collect();
        let retouch = &profile["retouch"];
        let liquify = &retouch["liquify_max_pct"];
        let actual = [
            &retouch["retouch_level_default"],
            &retouch["default_smoothing_pct"],
            &liquify["face"],
            &liquify["eye"],
            &liquify["body"],
            &retouch["max_delta_L"],
            &retouch["grain_level"],
        ];
        assert_eq!(
            actual.map(|n| n.as_u64().unwrap()).as_slice(),
            expected,
            "{id}"
        );
        let guards = match id {
            "corporate" => json!({"G07": true, "G11": true}),
            "graduation" => json!({"G10": true}),
            "beauty_ad" | "fashion" => json!({"G09": true}),
            "night_neon" => json!({"G06": false}),
            _ => json!({}),
        };
        assert_eq!(retouch["guard_rules"], guards, "{id}");
    }
}

// TC-UNIT-CTX-001
#[test]
fn catalog_keys_have_vietnamese_and_english_copy() {
    let catalog = catalog();
    let research = read_json("docs/06-research/context_profiles.json");
    for lang in ["vi", "en"] {
        let locale = read_json(&format!("locales/{lang}.json"));
        let lookup = |key: &str| {
            key.split('.')
                .fold(&locale, |value, part| &value[part])
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| panic!("{lang}: missing {key}"))
        };
        lookup("context.profile.select.label");
        for profile in catalog["profiles"].as_array().unwrap() {
            let id = profile["id"].as_str().unwrap();
            let base = format!("context.profile.{id}");
            assert_eq!(profile["name_key"], format!("{base}.label"));
            assert_eq!(profile["goal_key"], format!("common.context.goal.{id}"));
            let label = lookup(&format!("{base}.label"));
            assert!(label.chars().count() <= 28);
            let source = research["contexts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == id)
                .unwrap()["name"][lang]
                .as_str()
                .unwrap();
            let overrides = profile["provenance"]["overrides"].as_array().unwrap();
            let recorded = overrides
                .iter()
                .find(|entry| entry["field"] == format!("name.{lang}"));
            if label == source {
                assert!(recorded.is_none(), "{id}.{lang}");
            } else {
                let entry = recorded.expect("label change must be recorded");
                assert_eq!(entry["from"], source);
                assert_eq!(entry["to"], label);
            }
            assert!(lookup(&format!("{base}.tooltip_short")).chars().count() <= 80);
            lookup(&format!("{base}.tooltip_long"));
            assert_eq!(
                lookup(&format!("{base}.guide_anchor")),
                "09-preset-va-ngu-canh#ngu-canh"
            );
            lookup(profile["goal_key"].as_str().unwrap());
            for (index, key) in profile["avoid"].as_array().unwrap().iter().enumerate() {
                assert_eq!(*key, format!("common.context.avoid.{id}_{}", index + 1));
                lookup(key.as_str().unwrap());
            }
        }
    }
}
