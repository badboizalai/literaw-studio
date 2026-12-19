//! SPEC-P02 T-P02-21 — Stage H (highlight reconstruction) at N04: sub-sections,
//! key ext, and dirty propagation (REQ-P02-33..37, AC-P02-22, CHG-003).

use std::collections::{HashMap, HashSet};

use literaw_core::graph::{
    CacheClass, NodeDesc, NodeId, PathToNodeMap, PipelineGraph, Purpose, default_registry,
};
use literaw_core::nodes::demosaic::{CfaKind, DemosaicAlgo, Quality, key_ext, resolve_algo};
use literaw_core::params::{
    DemosaicMethod, DevelopParams, HlReconstruct, SourceKind, params_hash, params_schema,
};
use proptest::prelude::*;

fn node(id: &'static str) -> &'static NodeDesc {
    default_registry()
        .get(NodeId(id))
        .unwrap_or_else(|| panic!("missing node {id}"))
}

/// Computes a deterministic pixel-node key matching REQ-P02-12 + REQ-P02-35 (N04 key ext).
fn compute_node_key(
    desc: &NodeDesc,
    params: &DevelopParams,
    input_keys: &[[u8; 32]],
    n04_ext: Option<[u8; 12]>,
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(desc.id.0.as_bytes());
    h.update(&desc.impl_version.to_le_bytes());
    h.update(&params_hash(params, desc.sections));
    for k in input_keys {
        h.update(k);
    }
    if let Some(ext) = n04_ext {
        h.update(&ext);
    }
    *h.finalize().as_bytes()
}

/// Minimal mock pipeline runner over `PipelineGraph` that caches each node's key and
/// records which nodes missed (re-executed) on each render pass.
struct MockPipeline {
    graph: PipelineGraph,
    cache: HashSet<(NodeId, [u8; 32])>,
}

impl MockPipeline {
    fn new(kind: SourceKind, purpose: Purpose) -> Self {
        let graph = PipelineGraph::build(default_registry(), kind, purpose)
            .unwrap_or_else(|e| panic!("valid pipeline graph: {e}"));
        Self {
            graph,
            cache: HashSet::new(),
        }
    }

    fn render(
        &mut self,
        params: &DevelopParams,
        quality: Quality,
        hl_impl_version: u32,
    ) -> (Vec<NodeId>, HashMap<NodeId, [u8; 32]>) {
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
            let ext = if id == NodeId("N04") {
                let (algo, _) =
                    resolve_algo(params.demosaic.method, CfaKind::Bayer, quality, 0, false);
                let halo = (desc.halo_px_at_l0)(params);
                Some(key_ext(
                    algo,
                    1024,
                    halo,
                    params.exposure.hl_reconstruct,
                    hl_impl_version,
                ))
            } else {
                None
            };
            let key = compute_node_key(desc, params, &in_keys, ext);
            if self.cache.insert((id, key)) {
                misses.push(id);
            }
            keys.insert(id, key);
        }
        (misses, keys)
    }
}

// TC-UNIT-PIPE-022: exposure.hl_reconstruct -> dirty N04 (not N07 independently),
// N04/N07 sub-section params_hash isolation, impl_version >= 2, halo, key_ext (hl_mode=off
// omits HighlightStage.impl_version), and single HighlightStage across Quality (REQ-P02-33..37).
#[test]
fn stage_h_n04_registry_subsections_dirty_and_key_ext() {
    let reg = default_registry();
    let n04 = node("N04");
    let n07 = node("N07");

    // CHG-003 bumped impl_version on N04 and N07 to invalidate pre-CHG-003 caches.
    assert!(n04.impl_version >= 2, "N04 impl_version must be bumped");
    assert!(n07.impl_version >= 2, "N07 impl_version must be bumped");
    assert_eq!(n04.cache, CacheClass::High);
    assert!(n04.raw_only);
    assert_eq!(n04.sections, &["demosaic", "exposure.hl_reconstruct"]);

    // Halo at L0: N04 = 16 (+0 for Off/Clip, +8 for Opposed); N07 = 0.
    let mut p = DevelopParams::defaults_for(SourceKind::Raw);
    p.exposure.hl_reconstruct = HlReconstruct::Off;
    assert_eq!((n04.halo_px_at_l0)(&p), 16);
    p.exposure.hl_reconstruct = HlReconstruct::Clip;
    assert_eq!((n04.halo_px_at_l0)(&p), 16);
    p.exposure.hl_reconstruct = HlReconstruct::Opposed;
    assert_eq!((n04.halo_px_at_l0)(&p), 24);
    assert_eq!((n07.halo_px_at_l0)(&p), 0);

    // Schema & PathToNodeMap: /exposure/hl_reconstruct -> N04, /exposure/ev -> N07.
    let schema = params_schema();
    let map = PathToNodeMap::from_schema(&schema);
    assert_eq!(map.node_of("/exposure/hl_reconstruct"), Some(NodeId("N04")));
    assert_eq!(map.node_of("/exposure/ev"), Some(NodeId("N07")));

    let raw_graph = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview)
        .unwrap_or_else(|e| panic!("graph: {e}"));
    assert_eq!(
        raw_graph.first_dirty(&["/exposure/hl_reconstruct".to_string()], &map),
        Some(NodeId("N04"))
    );
    assert_eq!(
        raw_graph.first_dirty(&["/exposure/ev".to_string()], &map),
        Some(NodeId("N07"))
    );

    // REQ-P02-34: N04 params_hash reads demosaic + exposure.hl_reconstruct (ignores exposure.ev);
    // N07 params_hash reads exposure.* excluding hl_reconstruct (ignores exposure.hl_reconstruct).
    let base = DevelopParams::defaults_for(SourceKind::Raw);
    let mut ev_changed = base.clone();
    ev_changed.exposure.ev = 1.5;
    let mut hl_changed = base.clone();
    hl_changed.exposure.hl_reconstruct = HlReconstruct::Clip;

    assert_eq!(
        params_hash(&base, n04.sections),
        params_hash(&ev_changed, n04.sections),
        "changing exposure.ev must NOT change N04 params_hash"
    );
    assert_ne!(
        params_hash(&base, n04.sections),
        params_hash(&hl_changed, n04.sections),
        "changing exposure.hl_reconstruct MUST change N04 params_hash"
    );

    assert_ne!(
        params_hash(&base, n07.sections),
        params_hash(&ev_changed, n07.sections),
        "changing exposure.ev MUST change N07 params_hash"
    );
    assert_eq!(
        params_hash(&base, n07.sections),
        params_hash(&hl_changed, n07.sections),
        "changing exposure.hl_reconstruct must NOT change N07 params_hash"
    );
}

// TC-UNIT-PIPE-022: key_ext (hl_mode=off omits HighlightStage.impl_version),
// single HighlightStage across Quality (REQ-P02-35, REQ-P02-37, DEC-157), and RGB behavior.
#[test]
fn stage_h_key_ext_quality_and_rgb_defaults() {
    let reg = default_registry();
    let map = PathToNodeMap::from_schema(&params_schema());

    // REQ-P02-35: key_ext changes with hl_mode; when hl_mode=Off, HighlightStage.impl_version is excluded.
    let ext_off_v1 = key_ext(DemosaicAlgo::Hq, 1024, 16, HlReconstruct::Off, 1);
    let ext_off_v9 = key_ext(DemosaicAlgo::Hq, 1024, 16, HlReconstruct::Off, 9);
    assert_eq!(
        ext_off_v1, ext_off_v9,
        "when hl_mode=off, HighlightStage.impl_version must not affect key_ext"
    );

    let ext_clip_v1 = key_ext(DemosaicAlgo::Hq, 1024, 16, HlReconstruct::Clip, 1);
    let ext_clip_v2 = key_ext(DemosaicAlgo::Hq, 1024, 16, HlReconstruct::Clip, 2);
    let ext_opp_v1 = key_ext(DemosaicAlgo::Hq, 1024, 24, HlReconstruct::Opposed, 1);
    let ext_opp_v2 = key_ext(DemosaicAlgo::Hq, 1024, 24, HlReconstruct::Opposed, 2);
    assert_ne!(ext_off_v1, ext_clip_v1);
    assert_ne!(ext_clip_v1, ext_opp_v1);
    assert_ne!(ext_clip_v1, ext_clip_v2);
    assert_ne!(ext_opp_v1, ext_opp_v2);

    // REQ-P02-37 (DEC-157): Stage H uses one implementation across Interactive and Settled;
    // Quality only changes the demosaic algorithm, not the highlight stage portion [4..9].
    let (algo_inter, _) = resolve_algo(
        DemosaicMethod::Auto,
        CfaKind::Bayer,
        Quality::Interactive,
        0,
        false,
    );
    let (algo_settled, _) = resolve_algo(
        DemosaicMethod::Auto,
        CfaKind::Bayer,
        Quality::Settled,
        0,
        false,
    );
    let ext_inter = key_ext(algo_inter, 1024, 24, HlReconstruct::Opposed, 3);
    let ext_settled = key_ext(algo_settled, 1024, 24, HlReconstruct::Opposed, 3);
    assert_eq!(
        ext_inter[4..9],
        ext_settled[4..9],
        "highlight mode + impl_version must be identical for Interactive and Settled"
    );

    // REQ-P02-22: RGB source has no N04 and defaults hl_reconstruct to Off.
    let rgb_graph = PipelineGraph::build(reg, SourceKind::Rgb, Purpose::Preview)
        .unwrap_or_else(|e| panic!("rgb: {e}"));
    assert_eq!(
        rgb_graph.first_dirty(&["/exposure/hl_reconstruct".to_string()], &map),
        None
    );
    assert_eq!(
        DevelopParams::defaults_for(SourceKind::Rgb)
            .exposure
            .hl_reconstruct,
        HlReconstruct::Off
    );
}

// TC-INT-PIPE-021, TC-UNIT-PIPE-001, TC-UNIT-PIPE-002:
// Changing exposure.ev hits N04 (runs N07..N18 only); changing exposure.hl_reconstruct
// misses N04 and propagates downstream (N04..N18) without dirtying N07's own params_hash;
// unrelated downstream changes (crop, tone) keep N04 cached; hl_mode=off ignores hl_impl_version.
#[test]
fn ev_hits_n04_while_hl_reconstruct_misses_n04_and_downstream() {
    let mut pipe = MockPipeline::new(SourceKind::Raw, Purpose::Preview);
    let mut params = DevelopParams::defaults_for(SourceKind::Raw);
    params.exposure.hl_reconstruct = HlReconstruct::Opposed;

    // Initial render: every node runs.
    let (initial_misses, initial_keys) = pipe.render(&params, Quality::Settled, 1);
    assert!(initial_misses.contains(&NodeId("N04")));
    assert!(initial_misses.contains(&NodeId("N07")));

    // 1. TC-INT-PIPE-021 / TC-UNIT-PIPE-001: Change exposure.ev -> N00..N06 (incl. N04) HIT; N07..N18 MISS.
    let mut p_ev = params.clone();
    p_ev.exposure.ev = 1.25;
    let (ev_misses, _) = pipe.render(&p_ev, Quality::Settled, 1);
    for upstream in [
        "N00", "N01", "N02", "N04", "N04N", "N04R", "N05", "N06", "A01", "A02", "A03", "A05", "A04",
    ] {
        assert!(
            !ev_misses.contains(&NodeId(upstream)),
            "changing exposure.ev must hit {upstream}"
        );
    }
    for downstream in [
        "N07", "N08", "N09", "N10", "N10D", "N11", "N12", "N13", "N14", "N15", "N16", "N17", "N18",
    ] {
        assert!(
            ev_misses.contains(&NodeId(downstream)),
            "changing exposure.ev must invalidate {downstream}"
        );
    }

    // 2. TC-UNIT-PIPE-002: Change unrelated downstream params (crop / tone.shadows) -> N04 HIT.
    let mut p_crop = params.clone();
    p_crop.geometry.crop.x = 0.1;
    p_crop.geometry.crop.w = 0.8;
    let (crop_misses, _) = pipe.render(&p_crop, Quality::Settled, 1);
    assert!(!crop_misses.contains(&NodeId("N04")));
    assert_eq!(crop_misses, vec![NodeId("N17"), NodeId("N18")]);

    let mut p_tone = params.clone();
    p_tone.tone.shadows = 35;
    let (tone_misses, _) = pipe.render(&p_tone, Quality::Settled, 1);
    for hit in [
        "N00", "N01", "N02", "N04", "N04N", "N04R", "N05", "N06", "N07",
    ] {
        assert!(
            !tone_misses.contains(&NodeId(hit)),
            "changing tone.shadows must hit {hit}"
        );
    }
    assert!(tone_misses.contains(&NodeId("N08")));

    // 3. TC-INT-PIPE-021: Change exposure.hl_reconstruct -> N00..N02 HIT, N04 and N04N..N18 MISS.
    let mut p_hl = params.clone();
    p_hl.exposure.hl_reconstruct = HlReconstruct::Clip;
    let (hl_misses, _) = pipe.render(&p_hl, Quality::Settled, 1);
    for hit in ["N00", "N01", "N02", "A01", "A02", "A03", "A05", "A04"] {
        assert!(
            !hl_misses.contains(&NodeId(hit)),
            "changing hl_reconstruct must hit {hit}"
        );
    }
    for miss in [
        "N04", "N04N", "N04R", "N05", "N06", "N07", "N08", "N09", "N10", "N10D", "N11", "N12",
        "N13", "N14", "N15", "N16", "N17", "N18",
    ] {
        assert!(
            hl_misses.contains(&NodeId(miss)),
            "changing hl_reconstruct must miss {miss}"
        );
    }
    // N07's own params_hash did not change (it only re-ran via upstream N04 key).
    assert_eq!(
        params_hash(&params, node("N07").sections),
        params_hash(&p_hl, node("N07").sections)
    );

    // 4. REQ-P02-35: When hl_reconstruct=Off, bumping HighlightStage.impl_version hits N04.
    let mut p_off = params.clone();
    p_off.exposure.hl_reconstruct = HlReconstruct::Off;
    let (off_v1_misses, _) = pipe.render(&p_off, Quality::Settled, 1);
    assert!(off_v1_misses.contains(&NodeId("N04")));
    let (off_v2_misses, _) = pipe.render(&p_off, Quality::Settled, 2);
    assert!(
        off_v2_misses.is_empty(),
        "bumping HighlightStage.impl_version with hl_mode=off must hit every node"
    );

    // 5. When hl_reconstruct=Opposed, bumping HighlightStage.impl_version misses N04.
    let (opp_v2_misses, _) = pipe.render(&params, Quality::Settled, 2);
    assert!(opp_v2_misses.contains(&NodeId("N04")));

    // 6. Undo back to initial params + hl_impl_version=1 hits every node.
    let (undo_misses, undo_keys) = pipe.render(&params, Quality::Settled, 1);
    assert!(undo_misses.is_empty());
    assert_eq!(undo_keys, initial_keys);
}

fn hl_strategy() -> impl Strategy<Value = HlReconstruct> {
    prop_oneof![
        Just(HlReconstruct::Off),
        Just(HlReconstruct::Clip),
        Just(HlReconstruct::Opposed),
    ]
}

fn algo_strategy() -> impl Strategy<Value = DemosaicAlgo> {
    prop_oneof![
        Just(DemosaicAlgo::HalfSize),
        Just(DemosaicAlgo::Rcd),
        Just(DemosaicAlgo::Hq),
        Just(DemosaicAlgo::Markesteijn1),
        Just(DemosaicAlgo::Markesteijn3),
    ]
}

// TC-UNIT-PIPE-009 (mở rộng): N04 key equality iff effective inputs are equal
// (with HighlightStage.impl_version normalized to 0 when hl_mode=Off).
proptest! {
    #[test]
    fn n04_key_equal_iff_effective_inputs_equal(
        algo_a in algo_strategy(),
        algo_b in algo_strategy(),
        hl_a in hl_strategy(),
        hl_b in hl_strategy(),
        ver_a in 0u32..4,
        ver_b in 0u32..4,
        ev_a in -50i16..=50i16,
        ev_b in -50i16..=50i16,
    ) {
        let n04 = node("N04");
        let mut pa = DevelopParams::defaults_for(SourceKind::Raw);
        pa.exposure.hl_reconstruct = hl_a;
        pa.exposure.ev = f32::from(ev_a) * 0.1;

        let mut pb = DevelopParams::defaults_for(SourceKind::Raw);
        pb.exposure.hl_reconstruct = hl_b;
        pb.exposure.ev = f32::from(ev_b) * 0.1;

        let ext_a = key_ext(algo_a, 1024, (n04.halo_px_at_l0)(&pa), hl_a, ver_a);
        let ext_b = key_ext(algo_b, 1024, (n04.halo_px_at_l0)(&pb), hl_b, ver_b);
        let key_a = compute_node_key(n04, &pa, &[[0u8; 32]], Some(ext_a));
        let key_b = compute_node_key(n04, &pb, &[[0u8; 32]], Some(ext_b));

        let eff_ver_a = if hl_a == HlReconstruct::Off { 0 } else { ver_a };
        let eff_ver_b = if hl_b == HlReconstruct::Off { 0 } else { ver_b };
        let same_effective = (algo_a, hl_a, eff_ver_a) == (algo_b, hl_b, eff_ver_b);

        // exposure.ev never affects N04 key; hl_impl_version only matters when hl != Off.
        prop_assert_eq!(key_a == key_b, same_effective);
    }
}
