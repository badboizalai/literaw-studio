use literaw_core::params::{
    AmountRule, DevelopParams, PARAMS_SCHEMA_VERSION, ParamError, SourceKind, param_catalog,
    params_schema,
};
use serde_json::{Value, json};

// TC-UNIT-FX-011
#[test]
fn effects_v1_schema_and_catalog() {
    assert_eq!(PARAMS_SCHEMA_VERSION, 2);
    let schema = params_schema();
    let effects = &schema["properties"]["effects"]["properties"];
    let seed = &effects["grain"]["properties"]["seed"];
    let highlights = &effects["vignette"]["properties"]["highlights"];
    let mode = &effects["glow"]["properties"]["mode"];
    assert_eq!(seed["type"], "integer");
    assert_eq!(seed["minimum"], 0);
    assert_eq!(seed["maximum"], u32::MAX);
    assert_eq!(highlights["type"], "integer");
    assert_eq!(highlights["minimum"], 0);
    assert_eq!(highlights["maximum"], 100);
    assert_eq!(mode["type"], "string");
    assert_eq!(mode["enum"], json!(["bloom", "orton"]));

    for kind in [SourceKind::Raw, SourceKind::Rgb] {
        let catalog = param_catalog(kind);
        let leaf = |path| catalog.iter().find(|m| m.path == path).unwrap();
        for (path, expected, amount, step, key) in [
            (
                "/effects/grain/seed",
                json!(0),
                AmountRule::Discrete,
                Some(1.0),
                None,
            ),
            (
                "/effects/vignette/highlights",
                json!(0),
                AmountRule::Lerp,
                Some(1.0),
                Some("effects.vignette.highlights"),
            ),
            (
                "/effects/glow/mode",
                json!("bloom"),
                AmountRule::Discrete,
                None,
                Some("effects.glow.mode"),
            ),
        ] {
            let meta = leaf(path);
            assert_eq!(meta.node, "N16");
            assert_eq!(meta.tier, "advanced");
            assert_eq!(meta.default, expected);
            assert_eq!(meta.neutral, expected);
            assert_eq!(meta.amount, amount);
            assert_eq!(meta.step, step);
            assert_eq!(meta.i18n.as_deref(), key);
        }
        for (path, key) in [
            ("/effects/vignette/feather", "effects.vignette.feather"),
            ("/effects/vignette/roundness", "effects.vignette.roundness"),
            ("/effects/glow/radius", "effects.glow.radius"),
            ("/effects/glow/threshold", "effects.glow.threshold"),
            ("/effects/halation/radius", "effects.halation.radius"),
        ] {
            assert_eq!(leaf(path).i18n.as_deref(), Some(key));
        }
    }
}

// TC-UNIT-FX-011
#[test]
fn invalid_effects_report_the_leaf_pointer() {
    for (path, patch, range) in [
        ("/effects/grain/seed", json!({"grain": {"seed": -1}}), false),
        (
            "/effects/grain/seed",
            json!({"grain": {"seed": 4_294_967_296_u64}}),
            false,
        ),
        (
            "/effects/vignette/highlights",
            json!({"vignette": {"highlights": 101}}),
            true,
        ),
        (
            "/effects/glow/mode",
            json!({"glow": {"mode": "future"}}),
            false,
        ),
    ] {
        let err = DevelopParams::from_sparse_json(&json!({"effects": patch}), SourceKind::Raw)
            .unwrap_err();
        let expected = if range {
            ParamError::Range {
                path: path.into(),
                min: 0.0,
                max: 100.0,
            }
        } else {
            ParamError::Type {
                path: path.into(),
                expected: "valid parameter value",
            }
        };
        assert_eq!(err, expected);
    }
    let patch = json!({"effects": {
        "grain": {"seed": u32::MAX},
        "vignette": {"highlights": 100},
        "glow": {"mode": "orton"}
    }});
    let p = DevelopParams::from_sparse_json(&patch, SourceKind::Raw).unwrap();
    assert_eq!(p.to_sparse_json(SourceKind::Raw), patch);
    assert_eq!(
        DevelopParams::default().to_sparse_json(SourceKind::Raw)["effects"],
        Value::Null
    );
}
