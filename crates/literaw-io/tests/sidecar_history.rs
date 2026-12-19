//! History patch ops (T-P13-09, REQ-P13-17).
#![allow(clippy::unwrap_used)]
use literaw_io::sidecar::{
    ParamChangeLite, PatchError, PatchOp, apply_ops, inverse_ops, ops_from_change,
};
use proptest::prelude::*;
use serde_json::{Map, Value, json};

const PATHS: [&str; 7] = [
    "/exposure/ev",
    "/tone/shadows",
    "/tone/highlights",
    "/curve/points",
    "/masks",
    "/retouch/layers",
    "/heal/ops",
];

fn set(root: &mut Value, path: &str, v: Value) {
    let mut node = root;
    for key in path[1..].split('/') {
        node = node
            .as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert_with(|| Value::Object(Map::new()));
    }
    *node = v;
}

/// Sparse params and the matching sidecar document.
fn build(leaves: &[Option<Value>]) -> (Value, Value) {
    let (mut params, mut doc) = (json!({}), json!({ "ext": 1, "params": {} }));
    for (path, v) in PATHS.iter().zip(leaves) {
        let Some(v) = v else { continue };
        set(&mut params, path, v.clone());
        let root = ["/masks", "/retouch", "/heal"]
            .iter()
            .any(|s| path.starts_with(s));
        let prefix = if root { "" } else { "/params" };
        set(&mut doc, &format!("{prefix}{path}"), v.clone());
    }
    (params, doc)
}

fn change(before: Value, after: Value, paths: &[&str]) -> ParamChangeLite {
    ParamChangeLite {
        changed_paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        before,
        after,
        label: None,
        coalesce_key: None,
        source: "ui",
    }
}

fn leaves() -> impl Strategy<Value = Vec<Option<Value>>> {
    let value = prop_oneof![
        (-3i64..3).prop_map(Value::from),
        prop::collection::vec(0u8..3, 0..3).prop_map(|v| json!(v)),
    ];
    prop::collection::vec(prop::option::of(value), PATHS.len())
}

proptest! {
    // TC-UNIT-SIDE-013
    #[test]
    fn apply_then_inverse_is_identity(a in leaves(), b in leaves()) {
        let ((before, doc_a), (after, doc_b)) = (build(&a), build(&b));
        let ops = ops_from_change(&change(before, after, &PATHS));
        let mut doc = doc_a.clone();
        apply_ops(&mut doc, &ops, true).unwrap();
        prop_assert_eq!(&doc, &doc_b);
        apply_ops(&mut doc, &inverse_ops(&ops), true).unwrap();
        prop_assert_eq!(&doc, &doc_a);
        for op in &ops {
            prop_assert_eq!(&op.inverse().inverse(), op);
        }
    }
}

// TC-UNIT-SIDE-013
#[test]
fn stale_old_or_bad_path_applies_nothing() {
    let original = json!({ "params": { "a": 1, "b": 2 }, "masks": [{ "opacity": 5 }] });
    let good = PatchOp::Replace {
        path: "/params/a".into(),
        value: json!(10),
        old: json!(1),
    };
    let stale = [
        PatchOp::Replace {
            path: "/params/b".into(),
            value: json!(3),
            old: json!(99),
        },
        PatchOp::Remove {
            path: "/masks/0/opacity".into(),
            old: json!(99),
        },
        PatchOp::Add {
            path: "/params/b".into(),
            value: json!(3),
        },
    ];
    for bad in stale {
        let mut doc = original.clone();
        let err = apply_ops(&mut doc, &[good.clone(), bad], true).unwrap_err();
        assert!(matches!(err, PatchError::OldMismatch(_)), "{err}");
        assert_eq!(doc, original);
    }
    for path in ["params/a", "/params/a/x", "/masks/7", "/masks/-", "/nope/x"] {
        let mut doc = original.clone();
        let bad = PatchOp::Remove {
            path: path.into(),
            old: json!(1),
        };
        let err = apply_ops(&mut doc, &[good.clone(), bad], true).unwrap_err();
        assert!(matches!(err, PatchError::Path(_)), "{path}: {err}");
        assert_eq!(doc, original);
    }
}

// TC-UNIT-SIDE-013
#[test]
fn array_index_escapes_and_unverified_apply() {
    let original = json!({ "masks": [{ "a/b~c": 1 }, { "x": 1 }] });
    let ops = [
        PatchOp::Replace {
            path: "/masks/0/a~1b~0c".into(),
            value: json!(2),
            old: json!(1),
        },
        PatchOp::Remove {
            path: "/masks/1".into(),
            old: json!({ "x": 1 }),
        },
    ];
    let mut doc = original.clone();
    apply_ops(&mut doc, &ops, true).unwrap();
    assert_eq!(doc, json!({ "masks": [{ "a/b~c": 2 }] }));
    apply_ops(&mut doc, &inverse_ops(&ops), true).unwrap();
    assert_eq!(doc, original);

    let stale = PatchOp::Replace {
        path: "/masks/1/x".into(),
        value: json!(3),
        old: json!(99),
    };
    apply_ops(&mut doc, &[stale], false).unwrap();
    assert_eq!(doc["masks"][1]["x"], 3);
}
