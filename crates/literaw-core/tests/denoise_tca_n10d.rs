//! SPEC-P02 T-P02-22 — N04N denoise after demosaic, TCA at N17, official N10D
//! (REQ-P02-38, REQ-P02-39, REQ-P02-10, AC-P02-23, CHG-005).

use std::collections::{HashMap, HashSet};

use literaw_core::graph::{
    CacheClass, NodeDesc, NodeId, PathToNodeMap, PipelineGraph, Purpose, default_registry,
};
use literaw_core::params::{DenoiseMode, DevelopParams, SourceKind, params_hash, params_schema};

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
        misses
    }
}

// TC-INT-PIPE-022: N03 is omitted; N04N metadata & schema mapping; N10D is officially
// placed between N10 and N11 (DEC-054, DEC-055, REQ-P02-38, REQ-P02-39, CHG-005).
#[test]
fn registry_omits_n03_and_places_n04n_and_n10d() {
    let reg = default_registry();

    // N03 is intentionally omitted and never reused (DEC-054, CHG-005).
    assert!(reg.get(NodeId("N03")).is_none(), "N03 must be omitted");

    // N04N metadata matches path-to-node.md §1 & REQ-P02-38/39.
    let denoise_node = node("N04N");
    assert_eq!(denoise_node.inputs, &[NodeId("N04")]);
    assert_eq!(denoise_node.sections, &["denoise"]);
    assert_eq!(denoise_node.cache, CacheClass::High);
    assert!(denoise_node.impl_version >= 1);
    assert!(
        !denoise_node.raw_only,
        "N04N must run on RGB sources too (REQ-P02-39)"
    );
    assert!(!denoise_node.export_only);
    let raw_defaults = DevelopParams::defaults_for(SourceKind::Raw);
    assert_eq!((denoise_node.halo_px_at_l0)(&raw_defaults), 126);

    // N10D official placement: N10 -> N10D -> N11 (DEC-055, CHG-005).
    let sharpen_node = node("N10D");
    assert_eq!(sharpen_node.inputs, &[NodeId("N10")]);
    assert_eq!(sharpen_node.sections, &["sharpen"]);
    assert_eq!(node("N11").inputs, &[NodeId("N10D")]);
    let mut sharp_p = raw_defaults;
    sharp_p.sharpen.radius = 2.0;
    assert_eq!((sharpen_node.halo_px_at_l0)(&sharp_p), 6);
    // CHG-0023 / REQ-P09-13: mask > 0 needs at least 4 px; mask == 0 stays ceil(3*sigma).
    for (radius, mask, halo) in [(1.0, 0, 3), (1.0, 1, 4), (2.0, 50, 6)] {
        sharp_p.sharpen.radius = radius;
        sharp_p.sharpen.mask = mask;
        assert_eq!((sharpen_node.halo_px_at_l0)(&sharp_p), halo);
    }

    // PathToNodeMap: every /denoise/* leaf -> N04N, every /sharpen/* leaf -> N10D.
    let schema = params_schema();
    let map = PathToNodeMap::from_schema(&schema);
    for ptr in [
        "/denoise/luma",
        "/denoise/luma_detail",
        "/denoise/chroma",
        "/denoise/mode",
        "/denoise/ai_strength",
    ] {
        assert_eq!(
            map.node_of(ptr),
            Some(NodeId("N04N")),
            "{ptr} must map to N04N"
        );
    }
    for ptr in [
        "/sharpen/amount",
        "/sharpen/radius",
        "/sharpen/detail",
        "/sharpen/mask",
    ] {
        assert_eq!(
            map.node_of(ptr),
            Some(NodeId("N10D")),
            "{ptr} must map to N10D"
        );
    }

    let raw_graph = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview)
        .unwrap_or_else(|e| panic!("valid RAW graph: {e}"));
    let pos_demosaic = raw_graph.index_of(NodeId("N04")).expect("N04 in RAW");
    let pos_denoise = raw_graph.index_of(NodeId("N04N")).expect("N04N in RAW");
    let pos_wb = raw_graph.index_of(NodeId("N05")).expect("N05 in RAW");
    let pos_presence = raw_graph.index_of(NodeId("N10")).expect("N10 in RAW");
    let pos_sharpen = raw_graph.index_of(NodeId("N10D")).expect("N10D in RAW");
    let pos_hsl = raw_graph.index_of(NodeId("N11")).expect("N11 in RAW");
    assert!(pos_demosaic < pos_denoise && pos_denoise < pos_wb);
    assert_eq!(pos_presence + 1, pos_sharpen);
    assert_eq!(pos_sharpen + 1, pos_hsl);
}

// TC-INT-PIPE-022: Changing denoise.* hits N04 cache and only recomputes from N04N
// downstream (REQ-P02-38); RGB source runs N04N on loaded image (REQ-P02-39).
#[test]
fn denoise_change_hits_n04_and_runs_from_n04n_downstream() {
    let schema = params_schema();
    let map = PathToNodeMap::from_schema(&schema);
    let raw_defaults = DevelopParams::defaults_for(SourceKind::Raw);

    // RAW preview mock pipeline: warm up cache, then tweak denoise.*.
    let mut raw_pipe = MockPipeline::new(SourceKind::Raw, Purpose::Preview);
    let initial_misses = raw_pipe.render(&raw_defaults);
    assert_eq!(initial_misses.len(), raw_pipe.graph.topo().len());

    // Modify denoise.luma -> N00, N01, N02, N04 hit; N04N and downstream pixel nodes miss.
    let mut denoise_luma = raw_defaults;
    denoise_luma.denoise.luma = 45;
    assert_eq!(
        raw_pipe
            .graph
            .first_dirty(&["/denoise/luma".to_string()], &map),
        Some(NodeId("N04N"))
    );
    let misses = raw_pipe.render(&denoise_luma);
    for hit_node in [
        "N00", "N01", "N02", "N04", "A01", "A02", "A03", "A05", "A04",
    ] {
        assert!(
            !misses.contains(&NodeId(hit_node)),
            "changing denoise.luma must hit {hit_node}, misses: {misses:?}"
        );
    }
    assert_eq!(misses.first().copied(), Some(NodeId("N04N")));
    assert!(misses.contains(&NodeId("N04R")));
    assert!(misses.contains(&NodeId("N05")));
    assert!(misses.contains(&NodeId("N18")));

    // Modify denoise.mode + denoise.chroma -> N04 still hits.
    let mut denoise_ai = denoise_luma;
    denoise_ai.denoise.mode = DenoiseMode::Ai;
    denoise_ai.denoise.chroma = 60;
    let misses_ai = raw_pipe.render(&denoise_ai);
    assert!(!misses_ai.contains(&NodeId("N04")));
    assert_eq!(misses_ai.first().copied(), Some(NodeId("N04N")));

    // REQ-P02-39: RGB source runs N04N on loaded image (no N00..N04).
    let mut rgb_pipe = MockPipeline::new(SourceKind::Rgb, Purpose::Preview);
    for raw_only in ["N00", "N01", "N02", "N04"] {
        assert!(rgb_pipe.graph.index_of(NodeId(raw_only)).is_none());
    }
    assert_eq!(rgb_pipe.graph.topo().first().copied(), Some(NodeId("N04N")));

    let rgb_defaults = DevelopParams::defaults_for(SourceKind::Rgb);
    let _ = rgb_pipe.render(&rgb_defaults);
    let mut rgb_denoise = rgb_defaults;
    rgb_denoise.denoise.luma = 30;
    let rgb_misses = rgb_pipe.render(&rgb_denoise);
    assert_eq!(rgb_misses.first().copied(), Some(NodeId("N04N")));
    assert!(!rgb_misses.contains(&NodeId("A01")));
    assert!(rgb_misses.contains(&NodeId("N18")));
}

// TC-UNIT-PIPE-023: lens.ca (and lens.distortion) dirty N17, NOT N02; N02 params_hash
// excludes lens.ca and lens.distortion; impl_version bumped on N02/N17 (REQ-P02-10,
// AC-P02-23, CHG-005).
#[test]
fn lens_ca_dirties_n17_without_invalidating_n02() {
    let reg = default_registry();
    let n02 = node("N02");
    let n17 = node("N17");

    // CHG-005 bumped impl_version on N02 and N17 to invalidate pre-CHG-005 caches.
    assert!(n02.impl_version >= 2, "N02 impl_version must be bumped");
    assert!(n17.impl_version >= 2, "N17 impl_version must be bumped");
    assert_eq!(n17.sections, &["geometry", "lens.distortion", "lens.ca"]);

    // Schema & PathToNodeMap: /lens/ca and /lens/distortion -> N17; vignette/enable/profile_id -> N02.
    let schema = params_schema();
    let map = PathToNodeMap::from_schema(&schema);
    assert_eq!(map.node_of("/lens/ca"), Some(NodeId("N17")));
    assert_eq!(map.node_of("/lens/distortion"), Some(NodeId("N17")));
    assert_eq!(map.node_of("/lens/vignette"), Some(NodeId("N02")));
    assert_eq!(map.node_of("/lens/enable"), Some(NodeId("N02")));
    assert_eq!(map.node_of("/lens/profile_id"), Some(NodeId("N02")));

    let raw_graph = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview)
        .unwrap_or_else(|e| panic!("graph: {e}"));
    assert_eq!(
        raw_graph.first_dirty(&["/lens/ca".to_string()], &map),
        Some(NodeId("N17"))
    );
    assert_eq!(
        raw_graph.first_dirty(&["/lens/distortion".to_string()], &map),
        Some(NodeId("N17"))
    );
    assert_eq!(
        raw_graph.first_dirty(&["/lens/vignette".to_string()], &map),
        Some(NodeId("N02"))
    );

    // params_hash isolation: changing lens.ca or lens.distortion MUST NOT change N02's hash.
    let base = DevelopParams::defaults_for(SourceKind::Raw);
    let mut ca_changed = base.clone();
    ca_changed.lens.ca = !base.lens.ca;
    let mut dist_changed = base.clone();
    dist_changed.lens.distortion = 50;
    let mut vig_changed = base.clone();
    vig_changed.lens.vignette = 40;

    assert_eq!(
        params_hash(&base, n02.sections),
        params_hash(&ca_changed, n02.sections),
        "lens.ca change must not change N02 params_hash"
    );
    assert_ne!(
        params_hash(&base, n17.sections),
        params_hash(&ca_changed, n17.sections),
        "lens.ca change must change N17 params_hash"
    );

    assert_eq!(
        params_hash(&base, n02.sections),
        params_hash(&dist_changed, n02.sections),
        "lens.distortion change must not change N02 params_hash"
    );
    assert_ne!(
        params_hash(&base, n17.sections),
        params_hash(&dist_changed, n17.sections),
        "lens.distortion change must change N17 params_hash"
    );

    assert_ne!(
        params_hash(&base, n02.sections),
        params_hash(&vig_changed, n02.sections),
        "lens.vignette change must change N02 params_hash"
    );
    assert_eq!(
        params_hash(&base, n17.sections),
        params_hash(&vig_changed, n17.sections),
        "lens.vignette change must not change N17 params_hash"
    );

    // Mock RAW pipeline: toggling lens.ca only misses N17 and N18 (N02..N16 hit).
    let mut pipe = MockPipeline::new(SourceKind::Raw, Purpose::Preview);
    let _ = pipe.render(&base);

    let ca_misses = pipe.render(&ca_changed);
    assert_eq!(
        ca_misses,
        vec![NodeId("N17"), NodeId("N18")],
        "lens.ca change must only miss N17 and N18, not N02..N16"
    );

    let dist_misses = pipe.render(&dist_changed);
    assert_eq!(
        dist_misses,
        vec![NodeId("N17"), NodeId("N18")],
        "lens.distortion change must only miss N17 and N18, not N02..N16"
    );

    let vig_misses = pipe.render(&vig_changed);
    assert_eq!(vig_misses.first().copied(), Some(NodeId("N02")));
    assert!(vig_misses.contains(&NodeId("N04")));
    assert!(vig_misses.contains(&NodeId("N18")));
}
