//! TC-UNIT-BLM-005: R02 layer params, generated schema, spot ids, level defaults.
#![allow(clippy::expect_used)]

use literaw_retouch::blemish::{
    BlemishKind, BlemishLayerParams, BlemishParamsError, BlemishProposal, BlemishSpot,
    DarkCircleParams, R02Defaults, SpotSource, blemish_schema_json, level_defaults, spot_id,
};
use serde_json::{Value, json};

const CONTRACTS: &str = "../../specs/features";

fn read_text(rel: &str) -> String {
    let path = format!("{}/{CONTRACTS}/{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("read contract")
}

fn read(rel: &str) -> Value {
    serde_json::from_str(&read_text(rel)).expect("json")
}

fn validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&blemish_schema_json()).expect("json");
    let p02 = read("SPEC-P02-processing-graph-params/contracts/params.schema.json");
    let p13 = read("SPEC-P13-sidecar-history/contracts/sidecar.schema.json");
    let registry = jsonschema::Registry::new()
        .add("https://literaw.app/schema/params/2.json", p02)
        .expect("p02")
        .add("https://literaw.app/schema/sidecar/3.json", p13)
        .expect("p13")
        .prepare()
        .expect("registry");
    jsonschema::options()
        .with_registry(&registry)
        .build(&schema)
        .expect("compile schema")
}

fn layer(kind: &str, classes: &[&str], params: &Value) -> Value {
    json!({
        "id": "r1", "type": kind,
        "ai": { "task": "face_parts", "classes": classes, "model": "m@1.0.0", "capability": "full" },
        "face_ref": { "faceId": "0123456789abcdef", "bboxNorm": [0.1, 0.1, 0.5, 0.5] },
        "params": params
    })
}

fn blemish(params: &Value) -> Value {
    layer("blemish", &["face_skin", "protect"], params)
}

fn spot(selected: bool, src: Option<SpotSource>) -> BlemishSpot {
    BlemishSpot {
        id: "0123456789ab".into(),
        x: 0.25,
        y: 0.5,
        r: 0.01,
        kind: BlemishKind::DarkSpot,
        selected,
        src,
    }
}

fn params(spots: Vec<BlemishSpot>) -> BlemishLayerParams {
    BlemishLayerParams {
        amount: 100,
        sensitivity: 50,
        keep_moles: true,
        keep_freckles: true,
        spots,
    }
}

// TC-UNIT-BLM-005
#[test]
fn committed_schema_matches_generator() {
    let committed = read_text("SPEC-R02-blemish-wrinkle-dark-circle/contracts/blemish.schema.json");
    assert_eq!(committed, blemish_schema_json(), "run gen-contracts");
}

// TC-UNIT-BLM-005
#[test]
fn params_round_trip_with_defaults() {
    let v = validator();
    let full = params(vec![
        spot(true, Some(SpotSource { x: 0.3, y: 0.5 })),
        spot(false, None),
    ]);
    full.validate().expect("valid");
    let wire = serde_json::to_value(&full).expect("ser");
    assert!(wire["spots"][1].get("src").is_none());
    assert_eq!(wire["spots"][0]["kind"], "dark_spot");
    assert!(v.is_valid(&blemish(&wire)), "{wire}");
    let back: BlemishLayerParams = serde_json::from_value(wire).expect("de");
    assert_eq!(back, full);

    let minimal = json!({ "spots": [] });
    assert!(v.is_valid(&blemish(&minimal)));
    let got: BlemishLayerParams = serde_json::from_value(minimal).expect("de");
    assert_eq!(got, params(vec![]));

    let circle = DarkCircleParams { amount: 30 };
    circle.validate().expect("valid");
    let wire = serde_json::to_value(&circle).expect("ser");
    let classes = ["under_eye_l", "under_eye_r"];
    assert!(v.is_valid(&layer("dark_circle", &classes, &wire)));
    assert_eq!(
        serde_json::from_value::<DarkCircleParams>(wire).expect("de"),
        circle
    );
}

// TC-UNIT-BLM-005
#[test]
fn applied_spot_without_source_is_rejected() {
    let bad = params(vec![spot(true, None)]);
    assert_eq!(bad.validate(), Err(BlemishParamsError::MissingSource));
    let wire = serde_json::to_value(&bad).expect("ser");
    assert!(!validator().is_valid(&blemish(&wire)));
}

type Edit = fn(&mut BlemishLayerParams);

// TC-UNIT-BLM-005
#[test]
fn out_of_range_values_are_rejected() {
    let v = validator();
    let good = spot(false, None);
    let edits: [(&str, Edit); 9] = [
        ("amount", |p| p.amount = 101),
        ("sensitivity", |p| p.sensitivity = 101),
        ("id", |p| p.spots[0].id = "0123456789AB".into()),
        ("x", |p| p.spots[0].x = -0.1),
        ("y", |p| p.spots[0].y = 1.1),
        ("r", |p| p.spots[0].r = 0.003),
        ("r", |p| p.spots[0].r = 0.031),
        ("src", |p| {
            p.spots[0].src = Some(SpotSource { x: 2.0, y: 0.0 });
        }),
        ("spots", |p| p.spots = vec![p.spots[0].clone(); 1001]),
    ];
    for (field, edit) in edits {
        let mut p = params(vec![good.clone()]);
        edit(&mut p);
        assert_eq!(p.validate(), Err(BlemishParamsError::OutOfRange(field)));
        let wire = serde_json::to_value(&p).expect("ser");
        assert!(!v.is_valid(&blemish(&wire)), "{field}");
    }
    for r in [0.004, 0.03] {
        let mut p = params(vec![good.clone()]);
        p.spots[0].r = r;
        p.validate().expect("bound");
        assert!(v.is_valid(&blemish(&serde_json::to_value(&p).expect("ser"))));
    }
    assert_eq!(
        DarkCircleParams { amount: 101 }.validate(),
        Err(BlemishParamsError::OutOfRange("amount"))
    );
}

// TC-UNIT-BLM-005
#[test]
fn proposal_wire_form_and_redacted_debug() {
    let p = BlemishProposal {
        id: "0123456789ab".into(),
        face_id: "0123456789abcdef".into(),
        x: 0.123_456,
        y: 0.654_321,
        r: 0.01,
        kind: BlemishKind::FreckleField,
        score: 0.75,
        keep_default: true,
        selected: false,
    };
    let wire = serde_json::to_value(&p).expect("ser");
    assert_eq!(wire["faceId"], "0123456789abcdef");
    assert_eq!(wire["keepDefault"], true);
    assert_eq!(wire["kind"], "freckle_field");
    assert_eq!(
        serde_json::from_value::<BlemishProposal>(wire).expect("de"),
        p
    );
    let text = format!(
        "{p:?} {:?}",
        params(vec![spot(true, Some(SpotSource { x: 0.111, y: 0.222 }))])
    );
    for coord in ["0.123", "0.654", "0.25", "0.111", "0.222"] {
        assert!(!text.contains(coord), "{coord} leaked: {text}");
    }
}

// TC-UNIT-BLM-005
#[test]
fn spot_ids_are_stable_and_position_dependent() {
    let face = "0123456789abcdef";
    let id = spot_id(face, 0.5, 0.5, BlemishKind::Acne);
    assert_eq!(id, spot_id(face, 0.5, 0.5, BlemishKind::Acne));
    assert_eq!(id.len(), 12);
    assert!(id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    // One pixel apart on a 45 MP long edge.
    let px = 1.0 / 8192.0;
    for other in [
        spot_id(face, 0.5 + px, 0.5, BlemishKind::Acne),
        spot_id(face, 0.5, 0.5 + px, BlemishKind::Acne),
        spot_id(face, 0.5, 0.5, BlemishKind::Mole),
        spot_id("fedcba9876543210", 0.5, 0.5, BlemishKind::Acne),
    ] {
        assert_ne!(id, other);
    }
}

// TC-UNIT-BLM-005
#[test]
fn level_and_context_defaults() {
    use BlemishKind::{Acne, DarkSpot};
    let of = |kinds: &[BlemishKind], dark_circle| {
        Some(R02Defaults {
            kinds: kinds.to_vec(),
            dark_circle,
        })
    };
    assert_eq!(level_defaults(0, None), None);
    assert_eq!(level_defaults(4, None), None);
    assert_eq!(level_defaults(1, None), of(&[Acne], None));
    assert_eq!(level_defaults(2, None), of(&[Acne, DarkSpot], Some(30)));
    assert_eq!(level_defaults(3, None), of(&[Acne, DarkSpot], Some(50)));
    assert_eq!(level_defaults(3, Some("unknown")), level_defaults(3, None));
    for level in 0..=3 {
        assert_eq!(level_defaults(level, Some("newborn")), None);
    }
    assert_eq!(
        level_defaults(3, Some("elderly")),
        of(&[Acne, DarkSpot], Some(20))
    );
    assert_eq!(level_defaults(1, Some("elderly")), of(&[Acne], None));
    for ctx in ["mens", "male", "corporate"] {
        assert_eq!(level_defaults(3, Some(ctx)), of(&[Acne], Some(50)), "{ctx}");
    }
}
