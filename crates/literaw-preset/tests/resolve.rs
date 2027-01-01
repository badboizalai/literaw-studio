//! SPEC-L01 T-L01-04: Amount engine `resolve()` and WB overlays.
#![allow(clippy::expect_used)]

use literaw_core::nodes::curve::lerp::lerp_points;
use literaw_core::nodes::wb::{WbResolved, WbSource};
use literaw_core::params::{
    ChangeSource, CurvePoints, DevelopParams, ParamMeta, ParamStore, SourceKind, param_catalog,
    params_hash_all,
};
use literaw_preset::{
    AmountRule, ApplyPlan, LoadedPreset, PresetClass, ResolveError, WbOverlay, load_preset,
    resolve, resolve_wb, retouch_scale, rule_of,
};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

fn fixture(name: &str) -> LoadedPreset {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/valid")
        .join(format!("{name}.literaw-preset.json"));
    load_preset(&std::fs::read(path).expect("read fixture")).expect("valid preset")
}

fn flatten(node: &Value, path: &str, out: &mut BTreeMap<String, Value>) {
    match node.as_object() {
        Some(map) => {
            for (key, child) in map {
                flatten(child, &format!("{path}/{key}"), out);
            }
        }
        None => {
            out.insert(path.to_owned(), node.clone());
        }
    }
}

fn plan_from(a: &DevelopParams, b: BTreeMap<String, Value>) -> ApplyPlan {
    let current = serde_json::to_value(a).expect("params");
    let a = b
        .keys()
        .map(|p| (p.clone(), current.pointer(p).expect("known path").clone()))
        .collect();
    ApplyPlan {
        preset_id: "test".into(),
        preset_hash: [0; 32],
        groups: Vec::new(),
        a,
        b,
        wb_a: None,
    }
}

fn plan(a: &DevelopParams, overlay: &Value) -> ApplyPlan {
    let mut b = BTreeMap::new();
    flatten(overlay, "", &mut b);
    plan_from(a, b)
}

/// Applies P(t) like `preset_apply` does; this also validates every value against its range.
fn apply(current: &DevelopParams, plan: &ApplyPlan, t: f32) -> DevelopParams {
    let patch = resolve(plan, t).expect("resolve");
    let mut store = ParamStore::new(current.clone(), SourceKind::Raw);
    store
        .apply_merge_patch(&patch, None, None, ChangeSource::Preset)
        .expect("valid patch");
    store.get().clone()
}

fn as_shot(temp_k: f64, tint: f64) -> WbResolved {
    WbResolved {
        mul: [1.0; 3],
        temp_k,
        tint,
        source: WbSource::AsShot,
    }
}

// TC-UNIT-PRESET-003 (AC-L01-03, REQ-L01-05/06)
#[test]
fn amount_endpoints_midpoint_and_clamp() {
    let mut a = DevelopParams::default();
    a.tone.shadows = -20;
    a.tone.whites = 7;
    let preset = fixture("v04_tone_full").file;
    let plan = plan(&a, &preset.params);

    // 0 gives A back, also when a stronger Amount is applied already.
    let strong = apply(&a, &plan, 2.0);
    assert_eq!(
        params_hash_all(&apply(&strong, &plan, 0.0)),
        params_hash_all(&a)
    );

    let full = serde_json::to_value(apply(&a, &plan, 1.0)).expect("params");
    let b: DevelopParams = serde_json::from_value(preset.params).expect("overlay");
    assert_eq!(full["tone"], serde_json::to_value(&b.tone).expect("tone"));
    assert_eq!(
        full["curve"],
        serde_json::to_value(&b.curve).expect("curve")
    );

    let half = apply(&a, &plan, 0.5);
    assert_eq!(half.tone.shadows, 5); // -20 → 30
    assert_eq!(half.tone.whites, 11); // 7 → 15
    assert_eq!(half.presence.clarity, -4); // 0 → -8
    assert!((half.exposure.ev - 0.18).abs() < 1e-6); // 0 → 0.35, step 0.01, half away from zero

    assert_eq!(strong.tone.shadows, 80);
    let extreme = json!({"tone": {"shadows": 90, "blacks": -90}, "sharpen": {"amount": 0}});
    let clamped = apply(&a, &self::plan(&a, &extreme), 2.0);
    assert_eq!(clamped.tone.shadows, 100);
    assert_eq!(clamped.tone.blacks, -100);
    assert_eq!(clamped.sharpen.amount, 0);
}

// TC-UNIT-PRESET-003: ties round away from zero at every percent (0.29 · 50 = 14.5 in decimal).
#[test]
fn rounding_is_exact_for_integer_percents() {
    let a = DevelopParams::default();
    for (b, t, expected) in [
        (50, 0.29, 15),
        (-50, 0.29, -15),
        (50, 0.07, 4),
        (10, 0.35, 4),
    ] {
        let plan = plan(&a, &json!({"tone": {"contrast": b}}));
        assert_eq!(apply(&a, &plan, t).tone.contrast, expected, "{b} at {t}");
    }
}

// TC-UNIT-PRESET-004 (AC-L01-03, REQ-L01-05): lerp_mired
#[test]
fn temperature_is_interpolated_in_mired() {
    let a: DevelopParams =
        serde_json::from_value(json!({"wb": {"mode": "custom", "temp_k": 3000}})).expect("A");
    let plan = plan(&a, &json!({"wb": {"temp_k": 6000}}));
    assert_eq!(apply(&a, &plan, 0.5).wb.temp_k, 4000);
    assert_eq!(apply(&a, &plan, 2.0).wb.temp_k, 50000);
}

// TC-UNIT-PRESET-004: lerp_polar
#[test]
fn wheels_are_interpolated_as_vectors() {
    let mut a = DevelopParams::default();
    (a.grading.shadows.h, a.grading.shadows.s) = (30, 10);
    let shadows = |overlay: Value, t| {
        let plan = plan(&a, &json!({"grading": {"shadows": overlay}}));
        let w = apply(&a, &plan, t).grading.shadows;
        (w.h, w.s, w.l)
    };
    assert_eq!(
        shadows(json!({"h": 190, "s": 8, "l": 20}), 0.5),
        (78, 2, 10)
    );
    assert_eq!(shadows(json!({"h": 30, "s": 80}), 2.0), (30, 100, 0));
    // One half of the pair: the other half is not touched.
    assert_eq!(shadows(json!({"s": 4}), 0.5), (30, 7, 0));
    assert_eq!(shadows(json!({"s": 4}), 2.0), (30, 0, 0));
    assert_eq!(shadows(json!({"h": 90}), 0.5), (60, 10, 0));
    // Hue stays in [0, 360).
    assert_eq!(shadows(json!({"h": 330, "s": 10}), 0.5), (0, 9, 0));
}

// TC-UNIT-PRESET-004: lerp_points
#[test]
fn curves_follow_lerp_points() {
    let mut a = DevelopParams::default();
    a.curve.rgb = vec![[0.0, 0.1], [1.0, 0.9]];
    let params = fixture("v40_unicode_vi_wheel_curve").file.params;
    let b: CurvePoints = serde_json::from_value(params["curve"]["rgb"].clone()).expect("points");
    let plan = plan(&a, &params);
    for t in [0.5, 2.0] {
        let got = apply(&a, &plan, t).curve.rgb;
        assert_eq!(got, lerp_points(&a.curve.rgb, &b, f64::from(t)), "t = {t}");
    }
}

// TC-UNIT-PRESET-004: scale and discrete
#[test]
fn look_amount_scales_when_the_look_changes() {
    let mut a = DevelopParams::default();
    a.look.lut_id = Some("old_look".into());
    a.look.amount = 40;
    let params = fixture("v06_look_lut_cube").file.params; // another LUT, amount 80
    let plan = plan(&a, &params);
    assert_eq!(apply(&a, &plan, 0.0).look, a.look);
    for (t, amount) in [(0.01, 1), (0.5, 40), (1.0, 80), (2.0, 160)] {
        let look = apply(&a, &plan, t).look;
        assert_eq!(look.lut_id.as_deref(), Some("syn_teal_orange"), "t = {t}");
        assert_eq!(look.amount, amount, "t = {t}");
    }

    // Same LUT and film sim: plain lerp, 40 → 80.
    a.look.lut_id = Some("syn_teal_orange".into());
    assert_eq!(apply(&a, &self::plan(&a, &params), 0.5).look.amount, 60);

    // `null` in A comes back at 0.
    a.look.lut_id = None;
    let plan = self::plan(&a, &params);
    let applied = apply(&a, &plan, 1.0);
    assert_eq!(apply(&applied, &plan, 0.0), a);
}

// TC-UNIT-PRESET-004: bad plans are errors, not panics.
#[test]
fn bad_plans_are_rejected() {
    let a = DevelopParams::default();
    let mut bad = plan(&a, &json!({"tone": {"shadows": 10}}));
    bad.b.insert("/tone/shadows".into(), json!("ten"));
    assert_eq!(
        resolve(&bad, 0.5),
        Err(ResolveError::Type("/tone/shadows".into()))
    );
    bad.a.clear();
    assert_eq!(
        resolve(&bad, 0.0),
        Err(ResolveError::Type("/tone/shadows".into()))
    );
    bad.b.insert("/masks".into(), json!([]));
    assert_eq!(
        resolve(&bad, 0.5),
        Err(ResolveError::UnknownPath("/masks".into()))
    );
}

// TC-UNIT-PRESET-025 (AC-L01-07, REQ-L01-12)
#[test]
fn retouch_and_skin_protect_stop_at_100() {
    let preset = fixture("v18_retouch_recipe_level2").file;
    assert_eq!(preset.retouch_recipe.map(|r| r.level), Some(2));
    assert!((retouch_scale(2.0) - retouch_scale(1.0)).abs() < f32::EPSILON);
    assert!((retouch_scale(0.5) - 0.5).abs() < f32::EPSILON);

    let mut a = DevelopParams::default();
    a.look.skin_protect = 20;
    let plan = plan(
        &a,
        &json!({"vibrance": 10, "look": {"skin_protect": preset.skin_protect}}),
    );
    let double = apply(&a, &plan, 2.0);
    assert_eq!((double.look.skin_protect, double.vibrance), (60, 20));
    assert_eq!(apply(&a, &plan, 0.5).look.skin_protect, 40);

    let mut file = serde_json::to_value(fixture("v18_retouch_recipe_level2").file).expect("json");
    file["amount_default"] = json!(120);
    let error = load_preset(file.to_string().as_bytes()).expect_err("must be rejected");
    assert_eq!(
        (error.reason, error.pointer.as_str()),
        ("out_of_range", "/amount_default")
    );
}

fn wb_plan(
    a: &DevelopParams,
    params: &Value,
    effective: WbResolved,
    shot: &WbResolved,
) -> ApplyPlan {
    let overlay: WbOverlay = serde_json::from_value(params["wb"].clone()).expect("wb");
    ApplyPlan {
        wb_a: Some(effective),
        ..plan_from(a, resolve_wb(&overlay, shot))
    }
}

fn wb(p: &DevelopParams) -> Value {
    serde_json::to_value(&p.wb).expect("wb")
}

// TC-UNIT-PRESET-026 (AC-L01-08, REQ-L01-13)
#[test]
fn relative_wb_starts_from_as_shot() {
    let a = DevelopParams::default(); // as_shot; the stored 5500 K is not the real temperature
    let shot = as_shot(5000.0, 5.0);
    let params = fixture("v12_wb_relative_warm").file.params;
    let plan = wb_plan(&a, &params, shot, &shot);

    let full = apply(&a, &plan, 1.0);
    let expected = json!({"mode": "custom", "temp_k": 5700, "tint": 10});
    assert_eq!(wb(&full), expected);
    // 200 → 175.4 mired, middle 187.7; tint 5 → 10.
    let half = json!({"mode": "custom", "temp_k": 5350, "tint": 8});
    assert_eq!(wb(&apply(&a, &plan, 0.5)), half);
    assert_eq!(
        params_hash_all(&apply(&full, &plan, 0.0)),
        params_hash_all(&a)
    );

    // Applying again does not add up.
    let current = WbResolved {
        source: WbSource::Custom,
        ..as_shot(5700.0, 10.0)
    };
    let again = wb_plan(&full, &params, current, &shot);
    assert_eq!(wb(&apply(&full, &again, 1.0)), expected);
}

// TC-UNIT-PRESET-026: clamping, and the absolute form.
#[test]
fn wb_is_clamped_and_absolute_wb_is_custom() {
    let leaves = |overlay: Value, shot: WbResolved| {
        let overlay: WbOverlay = serde_json::from_value(overlay).expect("wb");
        json!(resolve_wb(&overlay, &shot))
    };
    let relative =
        |k: f32, tint: i16| json!({"relative": {"temp_mired_delta": k, "tint_delta": tint}});
    for (overlay, shot, temp_k, tint) in [
        (relative(-200.0, 150), as_shot(20000.0, 5.0), 50000, 150),
        (relative(200.0, -150), as_shot(2100.0, -5.0), 2000, -150),
    ] {
        assert_eq!(
            leaves(overlay, shot),
            json!({"/wb/mode": "custom", "/wb/temp_k": temp_k, "/wb/tint": tint})
        );
    }

    let loaded = fixture("v29_out_of_range_clamp_wb");
    assert_eq!(loaded.report.clamped.len(), 1);
    assert_eq!(loaded.report.clamped[0].path, "/wb/temp_k");
    let shot = as_shot(5000.0, 5.0);
    assert_eq!(
        leaves(loaded.file.params["wb"].clone(), shot),
        json!({"/wb/mode": "custom", "/wb/temp_k": 50000})
    );
    assert_eq!(
        leaves(json!({"mode": "auto"}), shot),
        json!({"/wb/mode": "auto"})
    );
}

const CURVES: [&str; 4] = ["/curve/rgb", "/curve/r", "/curve/g", "/curve/b"];

/// Every preset leaf; `None` = a curve, which `param_catalog` leaves out.
fn preset_leaves() -> Vec<(String, Option<ParamMeta>)> {
    let mut out: Vec<_> = param_catalog(SourceKind::Raw)
        .into_iter()
        .map(|m| (m.path.clone(), Some(m)))
        .chain(CURVES.map(|p| (p.to_owned(), None)))
        .collect();
    out.retain(|(path, _)| rule_of(path).is_some_and(|r| r.0 != PresetClass::Never));
    out
}

/// A valid value of the leaf, chosen by `seed`.
fn value(path: &str, meta: Option<&ParamMeta>, seed: u32) -> Value {
    let pick = |options: &[Value]| options[seed as usize % options.len()].clone();
    let Some(meta) = meta else {
        let n = seed % 17;
        if n < 2 {
            return json!([]);
        }
        let mut state = seed;
        let points: Vec<Value> = (0..n)
            .map(|i| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                json!([
                    f64::from(i) / f64::from(n - 1),
                    f64::from(state >> 16) / 65535.0
                ])
            })
            .collect();
        return json!(points);
    };
    if let (Some(min), Some(max), Some(step)) = (meta.min, meta.max, meta.step) {
        let v = (min + f64::from(seed % 100_000) / 99_999.0 * (max - min)) / step;
        #[allow(clippy::cast_possible_truncation)]
        return if step >= 1.0 {
            json!((v.round() * step) as i64)
        } else {
            json!(v.round() * step)
        };
    }
    match path {
        "/wb/mode" => pick(&[
            json!("as_shot"),
            json!("auto"),
            json!("custom"),
            json!("picker"),
        ]),
        "/profile/id" => pick(&[json!("vn_neutral"), json!("camera_matrix")]),
        "/curve/parametric/splits" => pick(&[json!([0.25, 0.5, 0.75]), json!([0.1, 0.4, 0.9])]),
        "/look/lut_id" | "/look/film_sim" => pick(&[Value::Null, json!("one"), json!("two")]),
        "/look/skin_protect_scope" => pick(&[json!("lut"), json!("color_stack")]),
        "/effects/glow/mode" => pick(&[json!("bloom"), json!("orton")]),
        "/denoise/mode" => pick(&[json!("classic"), json!("ai")]),
        "/geometry/crop/aspect" => pick(&[json!("original"), json!("4:5"), json!("16:9")]),
        _ if meta.default.is_boolean() => json!(seed.is_multiple_of(2)),
        _ => panic!("no generator for {path}"),
    }
}

fn set(params: &mut Value, path: &str, v: Value) {
    *params.pointer_mut(path).expect("known path") = v;
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    // TC-UNIT-PRESET-022 (AC-L01-03, REQ-L01-05/06)
    #[test]
    fn random_plans_keep_the_amount_contract(
        seeds in prop::collection::vec((any::<u32>(), any::<u32>(), any::<bool>()), 128),
        temp_k in 1500.0f64..60000.0,
        tint in -200.0f64..200.0,
    ) {
        thread_local!(static LEAVES: Vec<(String, Option<ParamMeta>)> = preset_leaves());
        LEAVES.with(|leaves| -> Result<(), TestCaseError> {
            assert!(leaves.len() <= seeds.len());
            let mut a = serde_json::to_value(DevelopParams::default()).expect("params");
            let mut full = a.clone();
            let mut b = BTreeMap::new();
            for ((path, meta), (seed_a, seed_b, in_preset)) in leaves.iter().zip(&seeds) {
                let v = value(path, meta.as_ref(), *seed_a);
                set(&mut a, path, v.clone());
                set(&mut full, path, v);
                if *in_preset {
                    let v = value(path, meta.as_ref(), *seed_b);
                    set(&mut full, path, v.clone());
                    b.insert(path.clone(), v);
                }
            }
            let a: DevelopParams = serde_json::from_value(a).expect("A");
            let full: DevelopParams = serde_json::from_value(full).expect("B");
            let mut plan = plan_from(&a, b);
            if ["as_shot", "auto"].map(Value::from).contains(&wb(&a)["mode"]) {
                plan.wb_a = Some(as_shot(temp_k, tint));
            }

            let half = apply(&a, &plan, 0.5);
            let double = apply(&half, &plan, 2.0);
            prop_assert_eq!(params_hash_all(&apply(&double, &plan, 0.0)), params_hash_all(&a));
            prop_assert_eq!(&apply(&double, &plan, 1.0), &full);
            prop_assert_eq!(double.look.skin_protect, full.look.skin_protect);

            let half = serde_json::to_value(half).expect("half");
            let full = serde_json::to_value(full).expect("full");
            for (path, meta) in leaves {
                let Some(meta) = meta else { continue };
                let Some(b) = plan.b.get(path) else { continue };
                let v = half.pointer(path).expect("known path");
                match meta.amount {
                    // The stored tint of an as-shot A is not where the interpolation starts.
                    AmountRule::Lerp if path != "/wb/tint" => {
                        let (a, b) = (plan.a[path].as_f64(), b.as_f64());
                        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                        let v = v.as_f64().map(|v| (v - 1e-6, v + 1e-6)).expect("number");
                        prop_assert!(lo <= Some(v.1) && Some(v.0) <= hi, "{} = {:?}", path, v);
                    }
                    AmountRule::Discrete => prop_assert_eq!(Some(v), full.pointer(path), "{}", path),
                    _ => {}
                }
            }
            Ok(())
        })?;
    }
}
