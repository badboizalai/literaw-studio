#![allow(clippy::float_cmp, clippy::unwrap_used, clippy::expect_used)]

use literaw_io::context::{
    CONTEXT_IDS, ContextCatalog, ContextLoadError, ContextProfilesFile, ToneDefaults, canonical_id,
    context_profile_schema_json,
};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeSet, fmt::Write, fs, path::Path, sync::Once};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const SPEC: &str = "specs/features/SPEC-L04-context-profiles-trend-pack/contracts";

thread_local! {
    static WARN_EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct WarnCapture;

struct FieldRecorder(String);

impl tracing::field::Visit for FieldRecorder {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, "{}={value:?};", field.name());
    }
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        let _ = write!(self.0, "{}={value};", field.name());
    }
}

impl tracing::Subscriber for WarnCapture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if *event.metadata().level() == tracing::Level::WARN {
            let mut rec = FieldRecorder(String::new());
            event.record(&mut rec);
            WARN_EVENTS.with(|w| w.borrow_mut().push(rec.0));
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

fn capture_warns<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        tracing::subscriber::set_global_default(WarnCapture).expect("first subscriber");
    });
    WARN_EVENTS.with(|w| w.borrow_mut().clear());
    let out = f();
    let warns = WARN_EVENTS.with(|w| w.borrow().clone());
    (out, warns)
}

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

// TC-UNIT-CTX-001
#[test]
fn generated_schema_matches_committed_and_validates_catalog() {
    let generated = context_profile_schema_json();
    let committed =
        fs::read_to_string(Path::new(ROOT).join(format!("{SPEC}/context_profile.schema.json")))
            .unwrap();
    assert_eq!(
        generated, committed,
        "context_profile.schema.json is out of date; run cargo run -p gen-contracts"
    );

    let schema: Value = serde_json::from_str(&generated).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let valid = catalog();
    validator.validate(&valid).unwrap();

    // Rejects wrong schema_version.
    let mut bad = valid.clone();
    bad["schema_version"] = json!(2);
    assert!(validator.validate(&bad).is_err());

    // Rejects unknown top-level field.
    let mut bad = valid.clone();
    bad["extra"] = json!(true);
    assert!(validator.validate(&bad).is_err());

    // Rejects invalid context_id.
    let mut bad = valid.clone();
    bad["profiles"][0]["id"] = json!("landscape");
    assert!(validator.validate(&bad).is_err());

    // Rejects out-of-range tone_defaults.
    let mut bad = valid.clone();
    bad["profiles"][0]["tone_defaults"]["contrast_delta"] = json!(25);
    assert!(validator.validate(&bad).is_err());

    // Rejects bad guard_rules key.
    let mut bad = valid.clone();
    bad["profiles"][0]["retouch"]["guard_rules"] = json!({"G99": true});
    assert!(validator.validate(&bad).is_err());
}

// TC-UNIT-CTX-001
#[test]
fn strict_loader_deserializes_bundled_catalog_and_hands_off_retouch() {
    let raw =
        fs::read_to_string(Path::new(ROOT).join("resources/context/profiles.v1.json")).unwrap();
    let file = ContextProfilesFile::from_json_strict(&raw).unwrap();
    assert_eq!(file.schema_version, 1);
    assert_eq!(file.data_version, "1.0.0");
    assert_eq!(file.profiles.len(), 15);

    let (loaded, warns) = capture_warns(|| ContextCatalog::load_bundled().unwrap());
    assert_eq!(loaded.faults, 0);
    assert!(warns.is_empty());
    assert_eq!(loaded.catalog.data_version(), "1.0.0");
    assert_eq!(loaded.catalog.profiles().len(), 15);

    // Profiles are ordered by ui.order and retain exact retouch Value for R06 handoff.
    let ids: Vec<&str> = loaded
        .catalog
        .profiles()
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(ids, CONTEXT_IDS);

    let corp = loaded.catalog.get("corporate").unwrap();
    assert_eq!(corp.tone_defaults, ToneDefaults::default());
    let retouch = corp.retouch_value().unwrap();
    assert_eq!(retouch["max_delta_L"], json!(4));
    assert_eq!(retouch["retouch_level_default"], json!(1));
    assert_eq!(retouch["guard_rules"], json!({"G07": true, "G11": true}));
}

// TC-UNIT-CTX-002
#[test]
fn alias_normalization_and_lookup() {
    assert_eq!(canonical_id("male"), Some("mens"));
    assert_eq!(canonical_id("studio"), Some("prewedding"));
    assert_eq!(canonical_id("co_phuc"), Some("aodai"));
    for id in CONTEXT_IDS {
        assert_eq!(canonical_id(id), Some(id));
    }
    for unknown in ["none", "", "landscape", "MALE", "wedding "] {
        assert_eq!(canonical_id(unknown), None, "{unknown:?}");
    }

    let loaded = ContextCatalog::load_bundled().unwrap();
    assert_eq!(loaded.catalog.get("male").unwrap().id.as_str(), "mens");
    assert_eq!(
        loaded.catalog.get("studio").unwrap().id.as_str(),
        "prewedding"
    );
    assert_eq!(loaded.catalog.get("co_phuc").unwrap().id.as_str(), "aodai");
    assert!(loaded.catalog.get("none").is_none());
    assert!(loaded.catalog.get("unknown").is_none());

    // Record using alias id in JSON is normalized to canonical id on load.
    let mut doc = catalog();
    let mens = doc["profiles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["id"] == "mens")
        .unwrap();
    mens["id"] = json!("male");
    let (res, warns) = capture_warns(|| ContextCatalog::load_str(&doc.to_string()).unwrap());
    assert_eq!(res.faults, 0);
    assert!(warns.is_empty());
    assert_eq!(res.catalog.get("mens").unwrap().id.as_str(), "mens");
    assert_eq!(res.catalog.get("male").unwrap().id.as_str(), "mens");
}

fn fault_catalog_fixture() -> Value {
    json!({
        "schema_version": 1,
        "data_version": "1.0.0",
        "profiles": [
            {
                "id": "SECRET_UNKNOWN_ID",
                "name_key": "context.profile.x.label",
                "goal_key": "common.context.goal.x",
                "avoid": [],
                "retouch": {},
                "tone_defaults": {"contrast_delta": 0, "saturation_delta": 0, "warmth_delta": 0},
                "presets": {"recommended": [], "skin_protect_min": 50},
                "ui": {"icon": "star", "order": 0},
                "provenance": {"source": "internal", "confidence": "estimate"}
            },
            {
                "id": "wedding",
                "name_key": "context.profile.wedding.label",
                "goal_key": "common.context.goal.wedding",
                "avoid": ["common.context.avoid.wedding_1"],
                "retouch": { "retouch_level_default": 99, "bad_nested": "SECRET_RETOUCH" },
                "tone_defaults": {
                    "contrast_delta": 50,
                    "saturation_delta": -99,
                    "warmth_delta": 5.5
                },
                "presets": {
                    "recommended": ["valid_01", "BAD-ID!", "valid_01", "p2", "p3", "p4", "p5", "p6"],
                    "avoid_tags": ["ok_tag", "BAD TAG"],
                    "skin_protect_min": 10
                },
                "ui": {"icon": "heart", "order": 0},
                "provenance": {"source": "research", "confidence": "estimate"}
            },
            {
                "id": "graduation",
                "name_key": "context.profile.graduation.label",
                "goal_key": "common.context.goal.graduation",
                "avoid": [],
                "tone_defaults": {
                    "contrast_delta": 1.5,
                    "saturation_delta": "high",
                    "warmth_delta": null
                },
                "presets": {
                    "recommended": [],
                    "skin_protect_min": 150
                },
                "ui": {"icon": "cap", "order": 1},
                "provenance": {"source": "research", "confidence": "estimate"}
            },
            {
                "id": "mens",
                "name_key": "context.profile.mens.label",
                "goal_key": "common.context.goal.mens",
                "avoid": [],
                "ui": {"icon": "user", "order": 2},
                "provenance": {"source": "research", "confidence": "estimate"}
            },
            {
                "id": "male",
                "name_key": "context.profile.mens.label",
                "goal_key": "common.context.goal.mens",
                "avoid": [],
                "ui": {"icon": "user", "order": 3},
                "provenance": {"source": "research", "confidence": "estimate"}
            }
        ]
    })
}

// TC-UNIT-CTX-003
#[test]
fn fault_tolerant_loader_clamps_repairs_skips_unknown_and_logs_static_only() {
    let doc = fault_catalog_fixture();

    let (res, warns) = capture_warns(|| ContextCatalog::load_str(&doc.to_string()).unwrap());
    assert!(res.faults > 0);
    assert_eq!(warns.len(), res.faults as usize);

    // Unknown id skipped; duplicate alias "male" after "mens" skipped.
    assert_eq!(res.catalog.profiles().len(), 3);
    assert!(res.catalog.get("SECRET_UNKNOWN_ID").is_none());

    // Clamped tone_defaults, filtered/deduped/capped recommended (<=5), clamped skin_protect_min.
    let wedding = res.catalog.get("wedding").unwrap();
    assert_eq!(wedding.tone_defaults.contrast_delta, 20);
    assert_eq!(wedding.tone_defaults.saturation_delta, -20);
    assert_eq!(wedding.tone_defaults.warmth_delta, 2.0);
    assert_eq!(
        wedding.presets.recommended,
        ["valid_01", "p2", "p3", "p4", "p5"]
    );
    assert_eq!(wedding.presets.avoid_tags, ["ok_tag"]);
    assert_eq!(wedding.presets.skin_protect_min, 40);
    // Raw retouch object is preserved for R06::resolve() to repair/clamp.
    assert_eq!(
        wedding.retouch_value().unwrap()["retouch_level_default"],
        json!(99)
    );

    // Wrong types in tone_defaults fall back to 0; missing retouch preserved as None; skin_protect_min clamped to 100.
    let grad = res.catalog.get("graduation").unwrap();
    assert_eq!(grad.tone_defaults, ToneDefaults::default());
    assert!(grad.retouch_value().is_none());
    assert_eq!(grad.presets.skin_protect_min, 100);

    // Missing tone_defaults + presets fall back cleanly without panic.
    let mens = res.catalog.get("mens").unwrap();
    assert_eq!(mens.tone_defaults, ToneDefaults::default());
    assert!(mens.presets.recommended.is_empty());
    assert_eq!(mens.presets.skin_protect_min, 40);

    // Logs contain only static field/reason codes, never dynamic input values.
    for entry in &warns {
        assert!(!entry.contains("SECRET_UNKNOWN_ID"), "leaked id: {entry}");
        assert!(!entry.contains("SECRET_RETOUCH"), "leaked payload: {entry}");
        assert!(!entry.contains("BAD-ID!"), "leaked preset: {entry}");
        assert!(
            entry.contains("field=") && entry.contains("reason="),
            "{entry}"
        );
    }
}

// TC-UNIT-CTX-004
#[test]
fn removed_stored_id_resolves_to_none_and_version_handling() {
    let loaded = ContextCatalog::load_bundled().unwrap();

    // `None` and `Some("none")` resolve to None with 0 warnings.
    let (res, warns) = capture_warns(|| {
        (
            loaded.catalog.resolve_stored_id(None),
            loaded.catalog.resolve_stored_id(Some("none")),
        )
    });
    assert_eq!(res, (None, None));
    assert!(warns.is_empty());

    // Alias resolves to canonical ContextId with 0 warnings.
    let (res, warns) = capture_warns(|| loaded.catalog.resolve_stored_id(Some("studio")));
    assert_eq!(res.unwrap().as_str(), "prewedding");
    assert!(warns.is_empty());

    // Removed/unknown stored id resolves to None (`none` fallback) and logs static warn only.
    let stored = String::from("removed_profile_v0");
    let (res, warns) = capture_warns(|| loaded.catalog.resolve_stored_id(Some(&stored)));
    assert_eq!(res, None);
    assert_eq!(stored, "removed_profile_v0");
    assert_eq!(warns.len(), 1);
    assert!(!warns[0].contains("removed_profile_v0"));
    assert!(warns[0].contains("field=context_id"));
    assert!(warns[0].contains("reason=unknown"));

    // Unsupported schema_version is rejected with static warn.
    let mut bad_ver = catalog();
    bad_ver["schema_version"] = json!(2);
    let (err, warns) = capture_warns(|| ContextCatalog::load_str(&bad_ver.to_string()));
    assert!(matches!(
        err,
        Err(ContextLoadError::UnsupportedSchemaVersion {
            found: Some(2),
            expected: 1
        })
    ));
    assert_eq!(warns.len(), 1);

    // Bumped data_version loads cleanly and is exposed.
    let mut bumped = catalog();
    bumped["data_version"] = json!("1.2.0");
    let strict = ContextProfilesFile::from_json_strict(&bumped.to_string()).unwrap();
    assert_eq!(strict.data_version, "1.2.0");
    let (res, warns) = capture_warns(|| ContextCatalog::load_str(&bumped.to_string()).unwrap());
    assert_eq!(res.catalog.data_version(), "1.2.0");
    assert_eq!(res.faults, 0);
    assert!(warns.is_empty());

    // Invalid data_version fails strict validation.
    let mut bad_data_ver = catalog();
    bad_data_ver["data_version"] = json!("v1");
    assert!(ContextProfilesFile::from_json_strict(&bad_data_ver.to_string()).is_err());
}
