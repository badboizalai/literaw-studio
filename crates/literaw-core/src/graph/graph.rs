//! `PipelineGraph` — DAG construction, Kahn topological sort, cycle detection, and
//! RAW/RGB + Preview/Export filtering (REQ-P02-09, REQ-P02-22, REQ-P02-24).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::graph::registry::{NodeDesc, NodeId, NodeRegistry};
use crate::params::SourceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Preview,
    Export,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GraphError {
    #[error("cycle detected involving node {0:?}")]
    Cycle(NodeId),
    #[error("unknown input node {0:?}")]
    UnknownInput(NodeId),
    #[error("duplicate node {0:?}")]
    DuplicateNode(NodeId),
}

#[derive(Debug, Clone)]
pub struct PipelineGraph {
    topo: Vec<NodeId>,
    idx: HashMap<NodeId, usize>,
    edges: HashMap<NodeId, Vec<NodeId>>,
}

impl PipelineGraph {
    /// Builds a validated DAG from `reg`, filtering by `kind` (RAW/RGB) and `purpose`
    /// (Preview/Export).
    ///
    /// # Errors
    /// Returns [`GraphError::DuplicateNode`] if two descriptors share an ID,
    /// [`GraphError::UnknownInput`] if an active node references a missing or disallowed input,
    /// or [`GraphError::Cycle`] if the resulting graph contains a cycle.
    pub fn build(
        reg: &NodeRegistry,
        kind: SourceKind,
        purpose: Purpose,
    ) -> Result<Self, GraphError> {
        let mut all_nodes: HashMap<NodeId, &NodeDesc> = HashMap::with_capacity(reg.nodes.len());
        let mut active: Vec<&NodeDesc> = Vec::with_capacity(reg.nodes.len());
        let mut active_pos: HashMap<NodeId, usize> = HashMap::with_capacity(reg.nodes.len());

        for desc in reg.nodes {
            if all_nodes.insert(desc.id, desc).is_some() {
                return Err(GraphError::DuplicateNode(desc.id));
            }
            if kind == SourceKind::Rgb && desc.raw_only {
                continue;
            }
            if purpose == Purpose::Preview && desc.export_only {
                continue;
            }
            let pos = active.len();
            active.push(desc);
            active_pos.insert(desc.id, pos);
        }

        let n = active.len();
        let mut in_degree = vec![0usize; n];
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut edges: HashMap<NodeId, Vec<NodeId>> = HashMap::with_capacity(n);

        for (v, desc) in active.iter().enumerate() {
            let mut seen_inputs = HashSet::with_capacity(desc.inputs.len());
            for &input_id in desc.inputs {
                if !seen_inputs.insert(input_id) {
                    continue;
                }
                if let Some(&u) = active_pos.get(&input_id) {
                    adj[u].push(v);
                    in_degree[v] += 1;
                    edges.entry(input_id).or_default().push(desc.id);
                } else if let Some(filtered) = all_nodes.get(&input_id) {
                    // Inputs from raw_only nodes are elided when building an RGB graph (REQ-P02-22).
                    if !(kind == SourceKind::Rgb && filtered.raw_only) {
                        return Err(GraphError::UnknownInput(input_id));
                    }
                } else {
                    return Err(GraphError::UnknownInput(input_id));
                }
            }
        }

        // Kahn's algorithm with registry-order tie-breaker for deterministic topo output.
        let mut ready: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
        for (i, &deg) in in_degree.iter().enumerate() {
            if deg == 0 {
                ready.push(Reverse(i));
            }
        }

        let mut topo = Vec::with_capacity(n);
        let mut idx = HashMap::with_capacity(n);
        while let Some(Reverse(u)) = ready.pop() {
            let id = active[u].id;
            idx.insert(id, topo.len());
            topo.push(id);
            for &v in &adj[u] {
                in_degree[v] -= 1;
                if in_degree[v] == 0 {
                    ready.push(Reverse(v));
                }
            }
        }

        if topo.len() != n {
            let cycle_node = active
                .iter()
                .enumerate()
                .find(|(i, _)| in_degree[*i] > 0)
                .map_or(active[0].id, |(_, d)| d.id);
            return Err(GraphError::Cycle(cycle_node));
        }

        Ok(Self { topo, idx, edges })
    }

    #[must_use]
    pub fn topo(&self) -> &[NodeId] {
        &self.topo
    }

    #[must_use]
    pub fn index_of(&self, id: NodeId) -> Option<usize> {
        self.idx.get(&id).copied()
    }

    #[must_use]
    pub fn downstream_of(&self, id: NodeId) -> &[NodeId] {
        self.edges.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Auxiliary nodes and their mask consumers (N14, N15) invalidated by `changed_paths`
    /// (leaf JSON Pointers), in topological order (path-to-node §2.3a).
    #[must_use]
    pub fn aux_dirty(&self, reg: &NodeRegistry, changed_paths: &[String]) -> Vec<NodeId> {
        let reads = |section: &str| {
            let prefix = format!("/{}", section.replace('.', "/"));
            changed_paths.iter().any(|path| {
                path.strip_prefix(&prefix)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        };
        let mut dirty: HashSet<NodeId> = HashSet::new();
        // Topological order, so a node is marked before its consumers are reached.
        for &id in &self.topo {
            let seeded = id.0.starts_with('A')
                && reg
                    .get(id)
                    .is_some_and(|d| d.sections.iter().any(|s| reads(s)));
            if seeded || dirty.contains(&id) {
                dirty.insert(id);
                dirty.extend(
                    self.downstream_of(id)
                        .iter()
                        .filter(|n| n.0.starts_with('A') || matches!(n.0, "N14" | "N15")),
                );
            }
        }
        self.topo
            .iter()
            .copied()
            .filter(|id| dirty.contains(id))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::registry::{CacheClass, NodeKind, default_registry};
    use crate::params::DevelopParams;

    fn zero_halo(_: &DevelopParams) -> u32 {
        0
    }

    // TC-UNIT-PIPE-006
    #[test]
    fn default_registry_builds_preview_and_export_dags_in_expected_topo_order() {
        let reg = default_registry();
        // Every node id must match ^(N\d{2}[DNR]?|A\d{2})$ and N03 must be absent.
        assert!(!reg.nodes.is_empty());
        assert!(reg.nodes.iter().all(|n| n.id.is_valid()));
        assert!(reg.get(NodeId("N03")).is_none());

        let preview = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview)
            .expect("RAW preview graph must be a valid DAG");
        let expected_preview: Vec<NodeId> = [
            "N00", "N01", "N02", "N04", "N04N", "N04R", "N05", "N06", "N07", "N08", "N09", "N10",
            "N10D", "N11", "N12", "N13", "A01", "A02", "A03", "A05", "A04", "N14", "N15", "N16",
            "N17", "N18",
        ]
        .into_iter()
        .map(NodeId)
        .collect();
        assert_eq!(preview.topo(), expected_preview.as_slice());

        let export = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Export)
            .expect("RAW export graph must be a valid DAG");
        let mut expected_export = expected_preview;
        expected_export.push(NodeId("N19"));
        expected_export.push(NodeId("N20"));
        assert_eq!(export.topo(), expected_export.as_slice());
    }

    // TC-UNIT-PIPE-006
    #[test]
    fn cycle_detection_rejects_cyclic_graph_including_ai_side_edges() {
        static CYCLIC_NODES: [NodeDesc; 3] = [
            NodeDesc {
                id: NodeId("A01"),
                name: "AnalysisImage",
                kind: NodeKind::Mixed,
                inputs: &[NodeId("N14")],
                sections: &[],
                impl_version: 1,
                cache: CacheClass::Normal,
                halo_px_at_l0: zero_halo,
                raw_only: false,
                export_only: false,
            },
            NodeDesc {
                id: NodeId("A04"),
                name: "MaskRefine",
                kind: NodeKind::Gpu,
                inputs: &[NodeId("A01")],
                sections: &[],
                impl_version: 1,
                cache: CacheClass::None,
                halo_px_at_l0: zero_halo,
                raw_only: false,
                export_only: false,
            },
            NodeDesc {
                id: NodeId("N14"),
                name: "LocalAdjustments",
                kind: NodeKind::Gpu,
                inputs: &[NodeId("A04")],
                sections: &[],
                impl_version: 1,
                cache: CacheClass::High,
                halo_px_at_l0: zero_halo,
                raw_only: false,
                export_only: false,
            },
        ];
        let reg = NodeRegistry {
            nodes: &CYCLIC_NODES,
        };
        let err = PipelineGraph::build(&reg, SourceKind::Raw, Purpose::Preview)
            .expect_err("cycle A04 -> N14 -> A01 must fail");
        assert!(matches!(err, GraphError::Cycle(_)));
    }

    // TC-UNIT-PIPE-006
    #[test]
    fn unknown_input_is_rejected() {
        static BAD_NODES: [NodeDesc; 1] = [NodeDesc {
            id: NodeId("N05"),
            name: "WhiteBalance",
            kind: NodeKind::Gpu,
            inputs: &[NodeId("N99")],
            sections: &["wb"],
            impl_version: 1,
            cache: CacheClass::None,
            halo_px_at_l0: zero_halo,
            raw_only: false,
            export_only: false,
        }];
        let reg = NodeRegistry { nodes: &BAD_NODES };
        let err = PipelineGraph::build(&reg, SourceKind::Raw, Purpose::Preview)
            .expect_err("unknown input must fail");
        assert_eq!(err, GraphError::UnknownInput(NodeId("N99")));
    }

    // TC-UNIT-PIPE-020
    #[test]
    fn aux_dirty_only_follows_analysis_paths() {
        let reg = default_registry();
        let g = PipelineGraph::build(reg, SourceKind::Raw, Purpose::Preview).expect("graph");
        let dirty = |path: &str| -> Vec<&str> {
            g.aux_dirty(reg, &[path.to_string()])
                .iter()
                .map(|id| id.0)
                .collect()
        };
        let all = ["A01", "A02", "A03", "A05", "A04", "N14", "N15"];
        assert_eq!(dirty("/geometry/orientation"), all);
        assert_eq!(dirty("/lens/profile"), all);
        assert_eq!(dirty("/ai/face/group_mode"), all[1..]);
        assert_eq!(
            dirty("/ai/parsing/capability"),
            ["A03", "A04", "N14", "N15"]
        );
        for path in [
            "/tone/shadows",
            "/exposure/ev",
            "/wb/temp",
            "/hsl/red/hue",
            "/curve/r",
            "/look/film_sim",
            "/geometry/crop/x",
            "/lens/distortion",
            "/masks/0",
            "/retouch/layers",
            "/ai/faceted",
        ] {
            assert!(dirty(path).is_empty(), "{path} must not dirty A*");
        }
    }

    // TC-UNIT-PIPE-006
    #[test]
    fn mask_refine_feeds_local_and_retouch_nodes() {
        let g = PipelineGraph::build(default_registry(), SourceKind::Raw, Purpose::Preview)
            .expect("graph");
        assert_eq!(
            g.downstream_of(NodeId("A04")),
            [NodeId("N14"), NodeId("N15")]
        );
    }

    // TC-UNIT-PIPE-013
    #[test]
    fn rgb_source_filters_out_raw_only_nodes_and_keeps_post_demosaic_and_ai_nodes() {
        let reg = default_registry();
        let rgb_preview = PipelineGraph::build(reg, SourceKind::Rgb, Purpose::Preview)
            .expect("RGB preview graph must be a valid DAG");

        for raw_node in ["N00", "N01", "N02", "N04"] {
            assert!(
                rgb_preview.index_of(NodeId(raw_node)).is_none(),
                "RGB graph must not contain raw_only node {raw_node}"
            );
        }
        for kept in ["N04N", "N04R", "N05", "A01", "A04", "N18"] {
            assert!(
                rgb_preview.index_of(NodeId(kept)).is_some(),
                "RGB graph must keep node {kept}"
            );
        }
        assert_eq!(rgb_preview.topo().first().copied(), Some(NodeId("N04N")));
        assert!(rgb_preview.index_of(NodeId("N19")).is_none());
        assert!(rgb_preview.index_of(NodeId("N20")).is_none());
    }
}
