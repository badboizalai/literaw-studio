//! SPEC-P02 T-P02-23 — N04R heal node + per-op dirty propagation & chained patch keys
//! (REQ-P02-40, REQ-P02-41, AC-P02-23, CHG-006, linked to SPEC-M06 `heal_types.rs`).

use std::collections::{HashMap, HashSet};

use literaw_core::graph::registry::{
    HEAL_IMPL_VERSION, HealOpKeyInput, heal_dirty_ops, heal_op_keys, heal_patch_key, roi_intersects,
};
use literaw_core::graph::{
    CacheClass, NodeDesc, NodeId, PathToNodeMap, PipelineGraph, Purpose, Roi, default_registry,
};
use literaw_core::params::{DevelopParams, SourceKind, params_hash, params_schema};
use serde_json::json;

fn node(id: &'static str) -> &'static NodeDesc {
    default_registry()
        .get(NodeId(id))
        .unwrap_or_else(|| panic!("missing node {id}"))
}

fn compute_node_key(desc: &NodeDesc, params: &DevelopParams, input_keys: &[[u8; 32]]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(desc.id.0.as_bytes());
    h.update(&desc.impl_version.to_le_bytes());
    h.update(&params_hash(params, desc.sections));
    for k in input_keys {
        h.update(k);
    }
    *h.finalize().as_bytes()
}

struct MockPipeline {
    graph: PipelineGraph,
    cache: HashSet<(NodeId, [u8; 32])>,
    last_keys: HashMap<NodeId, [u8; 32]>,
}

impl MockPipeline {
    fn new(kind: SourceKind, purpose: Purpose) -> Self {
        let graph = PipelineGraph::build(default_registry(), kind, purpose)
            .unwrap_or_else(|e| panic!("valid pipeline graph: {e}"));
        Self {
            graph,
            cache: HashSet::new(),
            last_keys: HashMap::new(),
        }
    }

    fn render(&mut self, params: &DevelopParams) -> Vec<NodeId> {
        let reg = default_registry();
        let mut keys: HashMap<NodeId, [u8; 32]> = HashMap::new();
        let mut misses = Vec::new();

        for &id in self.graph.topo() {
            let desc = reg
                .get(id)
                .unwrap_or_else(|| panic!("registered node {id:?}"));
            let in_keys: Vec<[u8; 32]> = desc
                .inputs
                .iter()
                .filter_map(|in_id| keys.get(in_id).copied())
                .collect();
            let key = compute_node_key(desc, params, &in_keys);
            if self.cache.insert((id, key)) {
                misses.push(id);
            }
            keys.insert(id, key);
        }
        self.last_keys = keys;
        misses
    }

    fn key_of(&self, id: NodeId) -> [u8; 32] {
        self.last_keys
            .get(&id)
            .copied()
            .unwrap_or_else(|| panic!("missing key for {id:?}"))
    }
}

// TC-UNIT-PIPE-024: NodeId pattern ^(N\d{2}[DNR]?|A\d{2})$, N04R registry placement,
// and /heal/* -> N04R schema mapping (REQ-P02-40, CHG-006).
#[test]
fn n04r_registry_node_id_pattern_and_schema_mapping() {
    // Pattern ^(N\d{2}[DNR]?|A\d{2})$
    for valid in ["N00", "N04", "N04N", "N04R", "N10D", "N20", "A01", "A05"] {
        assert!(NodeId(valid).is_valid(), "{valid} must be a valid NodeId");
    }
    for invalid in ["N04X", "N04RR", "A01R", "N4R", "X04", "N04r", ""] {
        assert!(
            !NodeId(invalid).is_valid(),
            "{invalid} must be rejected by NodeId::is_valid"
        );
    }

    // N04R registry entry: after N04N, before N05, cache High, runs on RGB too.
    let reg = default_registry();
    let n04r = node("N04R");
    assert_eq!(n04r.inputs, &[NodeId("N04N")]);
    assert_eq!(node("N05").inputs, &[NodeId("N04R")]);
    assert_eq!(n04r.sections, &["heal"]);
    assert_eq!(n04r.cache, CacheClass::High);
    assert!(n04r.impl_version >= 1);
    assert!(!n04r.raw_only, "N04R must also run on RGB sources");
    assert!(!n04r.export_only);

    // N15 no longer handles heal/clone/remove (CHG-006).
    assert_eq!(node("N15").sections, &["retouch"]);

    // Schema & PathToNodeMap: /heal/* -> N04R.
    let schema = params_schema();
    assert_eq!(
        schema["properties"]["heal"]["x-literaw"]["node"],
        json!("N04R")
    );
    assert_eq!(
        schema["properties"]["heal"]["x-literaw"]["per_item_cache"],
        json!(true)
    );
    let map = PathToNodeMap::from_schema(&schema);
    for ptr in ["/heal", "/heal/ops", "/heal/ops/0", "/heal/ops/0/shape/r"] {
        assert_eq!(
            map.node_of(ptr),
            Some(NodeId("N04R")),
            "{ptr} must map to N04R"
        );
    }

    let raw_graph = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview)
        .unwrap_or_else(|e| panic!("RAW graph: {e}"));
    let pos_denoise = raw_graph.index_of(NodeId("N04N")).expect("N04N");
    let pos_heal = raw_graph.index_of(NodeId("N04R")).expect("N04R");
    let pos_wb = raw_graph.index_of(NodeId("N05")).expect("N05");
    assert_eq!(pos_denoise + 1, pos_heal);
    assert_eq!(pos_heal + 1, pos_wb);

    assert_eq!(
        raw_graph.first_dirty(&["/heal/ops/3".to_string()], &map),
        Some(NodeId("N04R"))
    );
    assert!(
        raw_graph
            .aux_dirty(reg, &["/heal/ops/3".to_string()])
            .is_empty(),
        "heal ops must not dirty A01..A05"
    );
}

// TC-UNIT-PIPE-024: Per-op dirty propagation — changing heal.ops[k] only dirties op k
// and subsequent overlapping ops (transitively); earlier ops and disjoint later ops stay clean.
#[test]
fn heal_dirty_ops_only_invalidates_target_and_downstream_overlaps() {
    // ROI intersection edge cases: overlap, touching edge (disjoint), empty, u32 overflow safety.
    let a = Roi {
        x: 10,
        y: 10,
        w: 20,
        h: 20,
    };
    let b_overlap = Roi {
        x: 25,
        y: 25,
        w: 20,
        h: 20,
    };
    let b_touching = Roi {
        x: 30,
        y: 10,
        w: 20,
        h: 20,
    };
    let b_empty = Roi {
        x: 15,
        y: 15,
        w: 0,
        h: 20,
    };
    let big_edge = Roi {
        x: u32::MAX - 5,
        y: 0,
        w: 10,
        h: 10,
    };
    let big_overlap = Roi {
        x: u32::MAX - 2,
        y: 0,
        w: 10,
        h: 10,
    };

    assert!(roi_intersects(a, b_overlap));
    assert!(roi_intersects(b_overlap, a));
    assert!(!roi_intersects(a, b_touching), "touching edge is disjoint");
    assert!(!roi_intersects(a, b_empty), "empty ROI never intersects");
    assert!(roi_intersects(big_edge, big_overlap));

    // Chain of 6 ops:
    //   op 0: [0..20, 0..20]   (prior, overlaps op 1)
    //   op 1: [10..30, 0..20]  (overlaps op 0 and op 2)
    //   op 2: [25..45, 0..20]  (overlaps op 1 and op 4, disjoint from op 0)
    //   op 3: [200..220, 0..20](completely disjoint)
    //   op 4: [40..60, 0..20]  (overlaps op 2, disjoint from op 0 and op 1)
    //   op 5: [300..320, 0..20](completely disjoint)
    let rois = [
        Roi {
            x: 0,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 10,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 25,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 200,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 40,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 300,
            y: 0,
            w: 20,
            h: 20,
        },
    ];

    // Modifying op 1: op 0 is BEFORE op 1 so it stays clean even though it overlaps;
    // op 2 (direct overlap) and op 4 (transitive via op 2) become dirty; op 3 & 5 stay clean.
    assert_eq!(heal_dirty_ops(&rois, &[1]), vec![1, 2, 4]);

    // Modifying op 0 propagates through 0 -> 1 -> 2 -> 4; disjoint 3 & 5 stay clean.
    assert_eq!(heal_dirty_ops(&rois, &[0]), vec![0, 1, 2, 4]);

    // Modifying op 3 (disjoint) only dirties op 3.
    assert_eq!(heal_dirty_ops(&rois, &[3]), vec![3]);

    // Modifying op 2 only dirties 2 and 4 (not earlier 0 or 1).
    assert_eq!(heal_dirty_ops(&rois, &[2]), vec![2, 4]);

    // Multiple changed indices + out-of-bounds + duplicates are normalized and sorted.
    assert_eq!(heal_dirty_ops(&rois, &[5, 2, 2, 99]), vec![2, 4, 5]);
    assert!(heal_dirty_ops(&rois, &[]).is_empty());
}

// TC-UNIT-PIPE-024: Chained per-op cache keys match SPEC-M06 `patch_key` (REQ-P02-40, REQ-M06-12)
// and invalidate the exact same set as `heal_dirty_ops`.
#[test]
fn heal_op_keys_chain_overlaps_and_match_m06_patch_key() {
    let upstream = [0x11u8; 32];
    let rois = [
        Roi {
            x: 0,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 10,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 25,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 200,
            y: 0,
            w: 20,
            h: 20,
        },
        Roi {
            x: 40,
            y: 0,
            w: 20,
            h: 20,
        },
    ];

    let base_inputs = [
        HealOpKeyInput {
            roi: rois[0],
            params_canonical: b"op0:v1",
            model_ref: None,
        },
        HealOpKeyInput {
            roi: rois[1],
            params_canonical: b"op1:v1",
            model_ref: None,
        },
        HealOpKeyInput {
            roi: rois[2],
            params_canonical: b"op2:v1",
            model_ref: Some("lama@1.0"),
        },
        HealOpKeyInput {
            roi: rois[3],
            params_canonical: b"op3:v1",
            model_ref: None,
        },
        HealOpKeyInput {
            roi: rois[4],
            params_canonical: b"op4:v1",
            model_ref: None,
        },
    ];
    let base_keys = heal_op_keys(&upstream, &base_inputs);
    assert_eq!(base_keys.len(), base_inputs.len());

    // Exact layout check against SPEC-M06 `heal_types.rs::patch_key`.
    let mut expected_h0 = blake3::Hasher::new();
    expected_h0.update(&HEAL_IMPL_VERSION.to_le_bytes());
    expected_h0.update(&upstream);
    expected_h0.update(b"op0:v1");
    assert_eq!(base_keys[0], *expected_h0.finalize().as_bytes());
    assert_eq!(
        base_keys[2],
        heal_patch_key(&upstream, b"op2:v1", &[base_keys[1]], Some("lama@1.0"))
    );

    // Mutate op 1 -> only indices in heal_dirty_ops(&rois, &[1]) = [1, 2, 4] change keys.
    let mut mod_op1 = base_inputs;
    mod_op1[1].params_canonical = b"op1:v2";
    let mod_keys = heal_op_keys(&upstream, &mod_op1);
    let changed: Vec<usize> = (0..rois.len())
        .filter(|&i| base_keys[i] != mod_keys[i])
        .collect();
    assert_eq!(changed, heal_dirty_ops(&rois, &[1]));
    assert_eq!(base_keys[0], mod_keys[0], "prior op 0 must hit cache");
    assert_eq!(base_keys[3], mod_keys[3], "disjoint op 3 must hit cache");

    // Mutate model_ref on op 2 -> only [2, 4] change keys.
    let mut mod_model = base_inputs;
    mod_model[2].model_ref = Some("lama@2.0");
    let model_keys = heal_op_keys(&upstream, &mod_model);
    let model_changed: Vec<usize> = (0..rois.len())
        .filter(|&i| base_keys[i] != model_keys[i])
        .collect();
    assert_eq!(model_changed, vec![2, 4]);

    // Mutate upstream (e.g. N04N denoise changed) -> every op key changes.
    let new_upstream = [0x22u8; 32];
    let up_keys = heal_op_keys(&new_upstream, &base_inputs);
    assert!((0..rois.len()).all(|i| up_keys[i] != base_keys[i]));
}

// TC-INT-PIPE-023: Changing develop parameters from N05 downstream hits N04R cache
// (REQ-P02-40, REQ-P02-41, AC-P02-23, CHG-006); upstream N04N change invalidates N04R.
#[test]
fn develop_changes_from_n05_downstream_hit_n04r_cache() {
    type ParamMutator = fn(&mut DevelopParams);
    let mut base = DevelopParams::defaults_for(SourceKind::Raw);
    base.heal.ops = vec![
        json!({"id": "01H0", "mode": "heal", "shape": {"kind": "spot", "c": [0.2, 0.2], "r": 0.02}}),
        json!({"id": "01H1", "mode": "clone", "shape": {"kind": "spot", "c": [0.8, 0.8], "r": 0.02}}),
    ];

    let mut raw_pipe = MockPipeline::new(SourceKind::Raw, Purpose::Preview);
    let initial_misses = raw_pipe.render(&base);
    assert_eq!(initial_misses.len(), raw_pipe.graph.topo().len());
    let base_denoise_key = raw_pipe.key_of(NodeId("N04N"));
    let base_heal_key = raw_pipe.key_of(NodeId("N04R"));

    let op_inputs = [
        HealOpKeyInput {
            roi: Roi {
                x: 100,
                y: 100,
                w: 64,
                h: 64,
            },
            params_canonical: b"01H0",
            model_ref: None,
        },
        HealOpKeyInput {
            roi: Roi {
                x: 800,
                y: 800,
                w: 64,
                h: 64,
            },
            params_canonical: b"01H1",
            model_ref: None,
        },
    ];
    let base_op_keys = heal_op_keys(&base_denoise_key, &op_inputs);

    // Every develop change from N05 downstream must hit N04R and keep per-op keys identical.
    let cases: [(&str, ParamMutator); 6] = [
        ("wb.temp_k (N05)", |p| p.wb.temp_k = 6200),
        ("exposure.ev (N07)", |p| p.exposure.ev = 1.25),
        ("tone.shadows (N08)", |p| p.tone.shadows = 40),
        ("sharpen.amount (N10D)", |p| p.sharpen.amount = 75),
        ("look.amount (N13)", |p| p.look.amount = 60),
        ("lens.ca (N17)", |p| p.lens.ca = !p.lens.ca),
    ];

    for (label, mutate) in cases {
        let mut params = base.clone();
        mutate(&mut params);
        let misses = raw_pipe.render(&params);
        assert!(
            !misses.contains(&NodeId("N04R")),
            "changing {label} must hit N04R cache, misses: {misses:?}"
        );
        assert_eq!(raw_pipe.key_of(NodeId("N04R")), base_heal_key);
        assert_eq!(
            heal_op_keys(&raw_pipe.key_of(NodeId("N04N")), &op_inputs),
            base_op_keys,
            "per-op keys must stay identical when changing {label}"
        );
    }

    // Upstream change (N04N denoise) invalidates N04N and N04R, while N04 still hits.
    let mut denoise_changed = base.clone();
    denoise_changed.denoise.luma = 50;
    let denoise_misses = raw_pipe.render(&denoise_changed);
    assert!(!denoise_misses.contains(&NodeId("N04")));
    assert!(denoise_misses.contains(&NodeId("N04N")));
    assert!(denoise_misses.contains(&NodeId("N04R")));
    assert_ne!(
        heal_op_keys(&raw_pipe.key_of(NodeId("N04N")), &op_inputs),
        base_op_keys
    );

    // Changing heal.ops hits N00..N04N and A01..A05, misses from N04R downstream.
    let mut heal_changed = base;
    heal_changed.heal.ops.push(
        json!({"id": "01H2", "mode": "remove", "shape": {"kind": "spot", "c": [0.5, 0.5], "r": 0.03}}),
    );
    let heal_misses = raw_pipe.render(&heal_changed);
    for hit in [
        "N00", "N01", "N02", "N04", "N04N", "A01", "A02", "A03", "A05", "A04",
    ] {
        assert!(
            !heal_misses.contains(&NodeId(hit)),
            "changing heal.ops must hit {hit}, misses: {heal_misses:?}"
        );
    }
    assert_eq!(heal_misses.first().copied(), Some(NodeId("N04R")));
    assert!(heal_misses.contains(&NodeId("N05")));
    assert!(heal_misses.contains(&NodeId("N18")));
}

// TC-INT-PIPE-023: RGB source runs N04R after N04N and hits cache on N05+ develop changes.
#[test]
fn rgb_source_runs_n04r_and_hits_cache_on_downstream_develop_changes() {
    let mut rgb_pipe = MockPipeline::new(SourceKind::Rgb, Purpose::Preview);
    let mut rgb_base = DevelopParams::defaults_for(SourceKind::Rgb);
    rgb_base.heal.ops = vec![
        json!({"id": "01HR", "mode": "heal", "shape": {"kind": "spot", "c": [0.3, 0.3], "r": 0.02}}),
    ];
    let _ = rgb_pipe.render(&rgb_base);

    let mut rgb_tone = rgb_base.clone();
    rgb_tone.tone.highlights = -35;
    let rgb_tone_misses = rgb_pipe.render(&rgb_tone);
    assert!(!rgb_tone_misses.contains(&NodeId("N04N")));
    assert!(!rgb_tone_misses.contains(&NodeId("N04R")));
    assert_eq!(rgb_tone_misses.first().copied(), Some(NodeId("N08")));

    let mut rgb_heal = rgb_base;
    rgb_heal.heal.ops.clear();
    let rgb_heal_misses = rgb_pipe.render(&rgb_heal);
    assert!(!rgb_heal_misses.contains(&NodeId("N04N")));
    assert_eq!(rgb_heal_misses.first().copied(), Some(NodeId("N04R")));
}
