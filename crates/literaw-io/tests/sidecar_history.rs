//! History patch ops and History stack (T-P13-09, T-P13-10, REQ-P13-17/18/20).
#![allow(clippy::unwrap_used)]
use std::time::{Duration, Instant};

use literaw_io::sidecar::{
    COALESCE_WINDOW, EntrySource, HISTORY_MIN_ENTRIES, HISTORY_PERSIST_DEFAULT,
    HISTORY_PERSIST_MAX, HISTORY_RAM_BYTES, History, ParamChangeLite, PatchError, PatchOp,
    RecordResult, SIDECAR_SCHEMA_JSON, SidecarDoc, apply_ops, inverse_ops, ops_from_change,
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

const V3_MINIMAL: &str = include_str!("fixtures/sidecars/v3/minimal.literaw.json");
const PARAMS_SCHEMA: &str = include_str!(
    "../../../specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json"
);

fn schema_validator() -> jsonschema::Validator {
    let params: Value = serde_json::from_str(PARAMS_SCHEMA).unwrap();
    let id = params["$id"].as_str().unwrap().to_owned();
    let registry = jsonschema::Registry::new()
        .add(id, params)
        .unwrap()
        .prepare()
        .unwrap();
    let root: Value = serde_json::from_str(SIDECAR_SCHEMA_JSON).unwrap();
    jsonschema::options()
        .with_registry(&registry)
        .build(&root)
        .unwrap()
}

fn slider_change(
    path: &str,
    old: Option<Value>,
    new: Option<Value>,
    key: Option<&str>,
    source: &'static str,
) -> ParamChangeLite {
    let mut before = json!({});
    let mut after = json!({});
    if let Some(v) = old {
        set(&mut before, path, v);
    }
    if let Some(v) = new {
        set(&mut after, path, v);
    }
    ParamChangeLite {
        changed_paths: vec![path.to_owned()],
        before,
        after,
        label: Some("edit.basic.shadows".to_owned()),
        coalesce_key: key.map(str::to_owned),
        source,
    }
}

// TC-UNIT-SIDE-005 (AC-P13-14): 60 patches 16 ms apart coalesce into 1 entry;
// patch after 900 ms starts a new entry; returning to initial value drops the entry.
#[test]
fn coalesce_800ms_and_drop_noop() {
    let mut hist = History::new();
    let t0 = Instant::now();
    let key = Some("slider:/params/tone/shadows");

    // 60 patches spaced by 16 ms (960 ms total, every gap <= 800 ms) from 10 -> 70.
    for step in 1..=60i64 {
        let now = t0 + Duration::from_millis(u64::try_from(step).unwrap() * 16);
        let ch = slider_change(
            "/tone/shadows",
            Some(json!(10 + step - 1)),
            Some(json!(10 + step)),
            key,
            "ui",
        );
        let res = hist.record(&ch, now);
        let expected = if step == 1 {
            RecordResult::Appended
        } else {
            RecordResult::Coalesced
        };
        assert_eq!(res, expected, "step {step}");
    }
    assert_eq!(hist.len(), 1);
    assert_eq!(hist.head(), 1);
    assert_eq!(
        hist.entries[0].patch,
        vec![PatchOp::Replace {
            path: "/params/tone/shadows".into(),
            value: json!(70),
            old: json!(10),
        }]
    );

    // Patch after 900 ms (> COALESCE_WINDOW) appends a new entry.
    let t_after = t0 + Duration::from_millis(60 * 16 + 900);
    assert_eq!(
        hist.record(
            &slider_change("/tone/shadows", Some(json!(70)), Some(json!(75)), key, "ui"),
            t_after,
        ),
        RecordResult::Appended
    );
    assert_eq!(hist.len(), 2);
    assert_eq!(hist.head(), 2);

    // Dragging back to 70 within 800 ms makes entry 2 a no-op -> dropped.
    assert_eq!(
        hist.record(
            &slider_change("/tone/shadows", Some(json!(75)), Some(json!(70)), key, "ui"),
            t_after + Duration::from_millis(100),
        ),
        RecordResult::DroppedNoop
    );
    assert_eq!(hist.len(), 1);
    assert_eq!(hist.head(), 1);
}

// TC-UNIT-SIDE-005 (REQ-P13-17, -18): no-key coalescing matches identical path sets up to 800 ms,
// drops add+remove no-ops, rejects 801 ms gaps, and ignores undo/redo sources.
#[test]
fn coalesce_without_key_and_ignore_undo_redo() {
    let mut hist = History::new();
    let t0 = Instant::now();

    // Starting from absent (default): Add(25) then Replace(40) at exact 800 ms coalesces.
    assert_eq!(
        hist.record(
            &slider_change("/tone/highlights", None, Some(json!(25)), None, "ui"),
            t0,
        ),
        RecordResult::Appended
    );
    assert_eq!(
        hist.record(
            &slider_change(
                "/tone/highlights",
                Some(json!(25)),
                Some(json!(40)),
                None,
                "ui"
            ),
            t0 + COALESCE_WINDOW,
        ),
        RecordResult::Coalesced
    );
    assert_eq!(hist.len(), 1);
    assert_eq!(
        hist.entries[0].patch,
        vec![PatchOp::Add {
            path: "/params/tone/highlights".into(),
            value: json!(40),
        }]
    );

    // Returning to default within 800 ms removes the entry.
    assert_eq!(
        hist.record(
            &slider_change("/tone/highlights", Some(json!(40)), None, None, "ui"),
            t0 + COALESCE_WINDOW + Duration::from_millis(50),
        ),
        RecordResult::DroppedNoop
    );
    assert!(hist.is_empty());

    // Sources `undo` and `redo` are ignored (REQ-P13-17).
    for src in ["undo", "redo"] {
        let ch = slider_change("/tone/shadows", Some(json!(70)), Some(json!(80)), None, src);
        assert_eq!(
            hist.record(&ch, t0 + Duration::from_secs(5)),
            RecordResult::Ignored
        );
    }
    assert!(hist.is_empty());

    // 801 ms gap does NOT coalesce.
    let t_edge = t0 + Duration::from_secs(10);
    assert_eq!(
        hist.record(
            &slider_change("/tone/whites", None, Some(json!(5)), None, "ui"),
            t_edge,
        ),
        RecordResult::Appended
    );
    assert_eq!(
        hist.record(
            &slider_change("/tone/whites", Some(json!(5)), Some(json!(9)), None, "ui"),
            t_edge + COALESCE_WINDOW + Duration::from_millis(1),
        ),
        RecordResult::Appended
    );
    assert_eq!(hist.len(), 2);
}

// TC-UNIT-SIDE-005 (REQ-P13-17): recording after undo cuts the redo branch and never coalesces
// into the pre-branch entry.
#[test]
fn record_after_undo_cuts_redo_branch() {
    let mut hist = History::new();
    let t0 = Instant::now();
    let mut doc = json!({ "params": {} });
    let key = Some("slider:/params/tone/shadows");

    for (k, (old, new)) in [
        (None, Some(json!(10))),
        (Some(json!(10)), Some(json!(20))),
        (Some(json!(20)), Some(json!(30))),
    ]
    .into_iter()
    .enumerate()
    {
        let ch = slider_change("/tone/shadows", old, new, key, "ui");
        let ops = ops_from_change(&ch);
        apply_ops(&mut doc, &ops, true).unwrap();
        assert_eq!(
            hist.record(&ch, t0 + Duration::from_secs(k as u64 * 2)),
            RecordResult::Appended
        );
    }
    assert_eq!(hist.len(), 3);
    assert_eq!(hist.head(), 3);

    // Undo twice -> shadows = 10, head = 1, can_redo = true.
    for _ in 0..2 {
        let ops = hist.undo().unwrap();
        apply_ops(&mut doc, &ops, true).unwrap();
    }
    assert_eq!(hist.head(), 1);
    assert!(hist.can_redo());
    assert_eq!(doc["params"]["tone"]["shadows"], 10);

    // Record a new change within 10 ms and same coalesce_key -> must cut redo, not coalesce.
    let ch = slider_change("/tone/shadows", Some(json!(10)), Some(json!(99)), key, "ui");
    let ops = ops_from_change(&ch);
    apply_ops(&mut doc, &ops, true).unwrap();
    assert_eq!(
        hist.record(&ch, t0 + Duration::from_millis(10)),
        RecordResult::Appended
    );
    assert_eq!(hist.len(), 2);
    assert_eq!(hist.head(), 2);
    assert!(!hist.can_redo());

    let undo_ops = hist.undo().unwrap();
    apply_ops(&mut doc, &undo_ops, true).unwrap();
    assert_eq!(doc["params"]["tone"]["shadows"], 10);
}

// TC-UNIT-SIDE-005 (AC-P13-16, REQ-P13-20): 5 000 patches stay <= 16 MB with >= 1 000 undoable;
// persisted(50) keeps the last 50 entries and validates against sidecar.schema.json;
// persisted(0) omits history from the sidecar; persisted(n) around head keeps <= n/2 redo.
#[test]
fn five_thousand_patches_budget_and_persisted() {
    let mut hist = History::new();
    let t0 = Instant::now();
    let mut doc = json!({ "params": {} });

    for step in 0..5_000usize {
        let path = format!("/tone/p_{step}");
        let ch = slider_change(&path, None, Some(json!(step)), None, "ui");
        let ops = ops_from_change(&ch);
        apply_ops(&mut doc, &ops, true).unwrap();
        let res = hist.record(&ch, t0 + Duration::from_secs(step as u64));
        assert_eq!(res, RecordResult::Appended);
    }

    assert!(hist.approx_bytes() <= HISTORY_RAM_BYTES);
    assert!(hist.len() >= HISTORY_MIN_ENTRIES);
    assert_eq!(hist.len(), 5_000);

    // persisted(50): last 50 entries, head = 50, truncated_before = 4950.
    let (p_head, p_entries, truncated) = hist.persisted(HISTORY_PERSIST_DEFAULT);
    assert_eq!(p_head, 50);
    assert_eq!(p_entries.len(), 50);
    assert_eq!(truncated, 4_950);
    assert_eq!(p_entries.first().unwrap().i, 4_951);
    assert_eq!(p_entries.last().unwrap().i, 5_000);

    // Sidecar serialization with persist = 50 validates against schema and has 50 entries.
    let validator = schema_validator();
    let mut sidecar = SidecarDoc::from_value(serde_json::from_str(V3_MINIMAL).unwrap()).unwrap();
    sidecar.history = hist.persisted_history(HISTORY_PERSIST_DEFAULT);
    let saved = sidecar.to_value().unwrap();
    let errs: Vec<String> = validator
        .iter_errors(&saved)
        .map(|e| e.to_string())
        .collect();
    assert!(errs.is_empty(), "{errs:#?}");
    assert_eq!(saved["history"]["entries"].as_array().unwrap().len(), 50);
    assert_eq!(saved["history"]["head"], 50);
    assert_eq!(saved["history"]["truncated_before"], 4_950);

    // history_persist = 0 -> no `history` / `history.entries` in sidecar.
    let (z_head, z_entries, _) = hist.persisted(0);
    assert_eq!(z_head, 0);
    assert!(z_entries.is_empty());
    sidecar.history = hist.persisted_history(0);
    let saved_zero = sidecar.to_value().unwrap();
    assert!(saved_zero.get("history").is_none());
    assert!(validator.is_valid(&saved_zero));

    // Requesting > 200 is clamped to HISTORY_PERSIST_MAX (200).
    let (_, clamped, _) = hist.persisted(300);
    assert_eq!(clamped.len(), HISTORY_PERSIST_MAX);

    // At least 1 000 most recent entries can be undone cleanly with verify_old = true.
    for _ in 0..HISTORY_MIN_ENTRIES {
        let ops = hist.undo().unwrap();
        apply_ops(&mut doc, &ops, true).unwrap();
    }
    assert_eq!(hist.head(), 4_000);
    assert!(doc["params"]["tone"].get("p_4000").is_none());
    assert_eq!(doc["params"]["tone"]["p_3999"], 3_999);

    // persisted(50) around head = 4000 (with 1000 redo entries) keeps at most n/2 = 25 redo.
    let (mid_head, mid_entries, mid_trunc) = hist.persisted(50);
    assert_eq!(mid_entries.len(), 50);
    assert_eq!(mid_head, 25);
    assert_eq!(mid_entries.len() - mid_head, 25);
    assert_eq!(mid_trunc, 3_975);
}

// TC-UNIT-SIDE-005 (REQ-P13-20): RAM budget (16 MB) evicts oldest entries while keeping
// remaining entries undoable and updating truncated_before.
#[test]
fn ram_budget_evicts_oldest_entries_at_16mb() {
    let mut hist = History::new();
    let t0 = Instant::now();
    let mut doc = json!({ "params": {} });
    // ~16 KiB payload per entry; 1 200 entries ≈ 19.2 MiB > 16 MiB.
    let payload = "x".repeat(16 * 1024);

    for step in 0..1_200usize {
        let path = format!("/tone/big_{step}");
        let ch = slider_change(&path, None, Some(json!(payload)), None, "ui");
        let ops = ops_from_change(&ch);
        apply_ops(&mut doc, &ops, true).unwrap();
        hist.record(&ch, t0 + Duration::from_secs(step as u64));
        assert!(
            hist.approx_bytes() <= HISTORY_RAM_BYTES,
            "exceeded 16 MiB at step {step}: {}",
            hist.approx_bytes()
        );
    }

    assert!(hist.len() < 1_200, "oldest entries must have been evicted");
    assert!(hist.truncated_before.unwrap_or(0) > 0);
    assert_eq!(
        hist.len() + usize::try_from(hist.truncated_before.unwrap_or(0)).unwrap(),
        1_200
    );
    assert_eq!(hist.head(), hist.len());

    // Every remaining entry can still be undone accurately.
    let remaining = hist.len();
    for _ in 0..remaining {
        let ops = hist.undo().unwrap();
        apply_ops(&mut doc, &ops, true).unwrap();
    }
    assert!(!hist.can_undo());
    assert!(hist.can_redo());

    // persisted(50) adds prior truncated_before to the window offset.
    let (p_head, p_entries, p_trunc) = hist.persisted(50);
    assert_eq!(p_head, 0);
    assert_eq!(p_entries.len(), 50);
    assert_eq!(
        p_trunc,
        usize::try_from(hist.truncated_before.unwrap_or(0)).unwrap()
    );
}

// TC-UNIT-SIDE-005: deserialized history hydrates next_i/approx_bytes and never coalesces with
// prior-session entries; persisted(n) handles small head, near-tip head, and len <= n.
#[test]
fn deserialized_history_and_persisted_windows() {
    let mut loaded: History = serde_json::from_value(json!({
        "head": 1,
        "entries": [{
            "i": 7,
            "t": "2026-03-01T10:00:00Z",
            "label_key": "edit.basic.shadows",
            "source": "ui",
            "coalesce_key": "slider:/params/tone/shadows",
            "patch": [{ "op": "add", "path": "/params/tone/shadows", "value": 10 }]
        }]
    }))
    .unwrap();
    assert!(loaded.approx_bytes() > 0);
    assert!(loaded.can_undo());
    assert!(!loaded.can_redo());

    let t0 = Instant::now();
    let ch = slider_change(
        "/tone/shadows",
        Some(json!(10)),
        Some(json!(20)),
        Some("slider:/params/tone/shadows"),
        "ui",
    );
    // Loaded entry has no runtime Instant -> must start a new entry with i = 8.
    assert_eq!(loaded.record(&ch, t0), RecordResult::Appended);
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded.entries[1].i, 8);
    assert!(loaded.goto(2).is_none());
    assert!(loaded.goto(3).is_none());

    // Build 100 entries and verify persisted(50) windows at head = 10 and head = 95.
    let mut hist = History::new();
    for step in 0..100usize {
        let ch = slider_change(
            &format!("/tone/k_{step}"),
            None,
            Some(json!(step)),
            None,
            "ui",
        );
        hist.record(&ch, t0 + Duration::from_secs(step as u64));
    }
    let (h_all, e_all, t_all) = hist.persisted(150);
    assert_eq!((h_all, e_all.len(), t_all), (100, 100, 0));

    hist.goto(10).unwrap();
    let (h_low, e_low, t_low) = hist.persisted(50);
    assert_eq!((h_low, e_low.len(), t_low), (10, 50, 0));

    hist.goto(95).unwrap();
    let (h_hi, e_hi, t_hi) = hist.persisted(50);
    assert_eq!((h_hi, e_hi.len(), t_hi), (45, 50, 50));
}

#[derive(Debug, Clone)]
enum ModelOp {
    Patch {
        path_idx: usize,
        value: Option<i64>,
        dt_ms: u64,
        use_key: bool,
        snapshot: bool,
    },
    Undo,
    Redo,
    Goto(usize),
}

fn model_op_strategy() -> impl Strategy<Value = ModelOp> {
    prop_oneof![
        5 => (
            0..PATHS.len(),
            prop::option::of(-4i64..4),
            prop_oneof![Just(16u64), Just(200u64), Just(900u64)],
            any::<bool>(),
            prop::bool::weighted(0.15),
        )
            .prop_map(|(path_idx, value, dt_ms, use_key, snapshot)| ModelOp::Patch {
                path_idx,
                value,
                dt_ms,
                use_key,
                snapshot,
            }),
        2 => Just(ModelOp::Undo),
        2 => Just(ModelOp::Redo),
        2 => (0usize..40).prop_map(ModelOp::Goto),
    ]
}

fn sparse_from_leaves(leaves: &[Option<i64>]) -> (Value, Value) {
    let vals: Vec<Option<Value>> = leaves.iter().map(|v| v.map(Value::from)).collect();
    build(&vals)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    // TC-UNIT-SIDE-013 (AC-P13-15): model-based test of 500 random operations
    // {patch, undo, redo, goto, snapshot restore} against a reference Vec<State> model.
    #[test]
    fn history_model_based_500_ops(ops in prop::collection::vec(model_op_strategy(), 500)) {
        let mut hist = History::new();
        let mut now = Instant::now();
        let mut cur_leaves: Vec<Option<i64>> = vec![None; PATHS.len()];
        let (mut cur_params, mut doc) = sparse_from_leaves(&cur_leaves);
        let mut states: Vec<Value> = vec![doc.clone()];
        let mut model_head: usize = 0;

        for op in ops {
            match op {
                ModelOp::Patch { path_idx, value, dt_ms, use_key, snapshot } => {
                    now += Duration::from_millis(dt_ms);
                    let mut next_leaves = cur_leaves.clone();
                    if snapshot {
                        // Snapshot restore replaces multiple paths at once.
                        for (i, slot) in next_leaves.iter_mut().enumerate() {
                            *slot = value.map(|v| v + i64::try_from(i).unwrap());
                        }
                    } else {
                        next_leaves[path_idx] = value;
                    }
                    let (next_params, next_doc) = sparse_from_leaves(&next_leaves);
                    let changed_paths: Vec<String> = if snapshot {
                        PATHS.iter().map(|p| (*p).to_owned()).collect()
                    } else {
                        vec![PATHS[path_idx].to_owned()]
                    };
                    let change = ParamChangeLite {
                        changed_paths,
                        before: cur_params.clone(),
                        after: next_params.clone(),
                        label: Some(if snapshot {
                            "common.history.snapshot_restore".to_owned()
                        } else {
                            "edit.basic.shadows".to_owned()
                        }),
                        coalesce_key: if !snapshot && use_key {
                            Some(format!("slider:{}", PATHS[path_idx]))
                        } else {
                            None
                        },
                        source: if snapshot { "snapshot" } else { "ui" },
                    };
                    let patch_ops = ops_from_change(&change);
                    apply_ops(&mut doc, &patch_ops, true).unwrap();
                    prop_assert_eq!(&doc, &next_doc);

                    match hist.record(&change, now) {
                        RecordResult::Appended => {
                            states.truncate(model_head + 1);
                            states.push(doc.clone());
                            model_head += 1;
                            if snapshot {
                                prop_assert_eq!(
                                    hist.entries[model_head - 1].source,
                                    EntrySource::Snapshot
                                );
                            }
                        }
                        RecordResult::Coalesced => {
                            prop_assert!(!snapshot);
                            prop_assert_eq!(model_head + 1, states.len());
                            states[model_head] = doc.clone();
                        }
                        RecordResult::DroppedNoop => {
                            if patch_ops.is_empty() {
                                // Pure no-op change leaves model untouched.
                            } else {
                                // Coalesced back to the state before the top entry.
                                prop_assert!(model_head > 0);
                                prop_assert_eq!(&doc, &states[model_head - 1]);
                                states.pop();
                                model_head -= 1;
                            }
                        }
                        RecordResult::Ignored => {
                            prop_assert!(false, "ui/snapshot source must not be ignored");
                        }
                    }
                    cur_leaves = next_leaves;
                    cur_params = next_params;
                }
                ModelOp::Undo => {
                    if let Some(patch_ops) = hist.undo() {
                        prop_assert!(model_head > 0);
                        apply_ops(&mut doc, &patch_ops, true).unwrap();
                        model_head -= 1;
                        // Re-sync sparse params view from doc.
                        cur_leaves = extract_leaves(&doc);
                        cur_params = sparse_from_leaves(&cur_leaves).0;
                    } else {
                        prop_assert_eq!(model_head, 0);
                    }
                }
                ModelOp::Redo => {
                    if let Some(patch_ops) = hist.redo() {
                        prop_assert!(model_head + 1 < states.len());
                        apply_ops(&mut doc, &patch_ops, true).unwrap();
                        model_head += 1;
                        cur_leaves = extract_leaves(&doc);
                        cur_params = sparse_from_leaves(&cur_leaves).0;
                    } else {
                        prop_assert_eq!(model_head + 1, states.len());
                    }
                }
                ModelOp::Goto(raw_target) => {
                    let target = if states.len() > 1 && raw_target < 35 {
                        raw_target % states.len()
                    } else {
                        raw_target
                    };
                    if let Some(patch_ops) = hist.goto(target) {
                        prop_assert!(target < states.len() && target != model_head);
                        apply_ops(&mut doc, &patch_ops, true).unwrap();
                        model_head = target;
                        cur_leaves = extract_leaves(&doc);
                        cur_params = sparse_from_leaves(&cur_leaves).0;
                    } else {
                        prop_assert!(target >= states.len() || target == model_head);
                    }
                }
            }

            prop_assert_eq!(hist.head(), model_head);
            prop_assert_eq!(hist.len() + 1, states.len());
            prop_assert_eq!(hist.can_undo(), model_head > 0);
            prop_assert_eq!(hist.can_redo(), model_head + 1 < states.len());
            prop_assert_eq!(&doc, &states[model_head]);
        }

        // Verify full sweep undo -> 0 -> redo -> end satisfies undo ∘ redo = id.
        while let Some(patch_ops) = hist.undo() {
            apply_ops(&mut doc, &patch_ops, true).unwrap();
            model_head -= 1;
            prop_assert_eq!(&doc, &states[model_head]);
        }
        prop_assert_eq!(model_head, 0);
        while let Some(patch_ops) = hist.redo() {
            apply_ops(&mut doc, &patch_ops, true).unwrap();
            model_head += 1;
            prop_assert_eq!(&doc, &states[model_head]);
        }
        prop_assert_eq!(model_head + 1, states.len());
    }
}

fn extract_leaves(doc: &Value) -> Vec<Option<i64>> {
    PATHS
        .iter()
        .map(|path| {
            let root = ["/masks", "/retouch", "/heal"]
                .iter()
                .any(|s| path.starts_with(s));
            let ptr = if root {
                (*path).to_owned()
            } else {
                format!("/params{path}")
            };
            doc.pointer(&ptr).and_then(Value::as_i64)
        })
        .collect()
}
