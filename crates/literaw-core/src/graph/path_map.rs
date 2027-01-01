//! `PathToNodeMap` generated from `params.schema.json` (`x-literaw.node`) and
//! `PipelineGraph::first_dirty` (REQ-P02-10, REQ-P02-11).

use std::collections::HashMap;

use serde_json::Value;

use crate::graph::develop::effects_non_neutral;
use crate::graph::graph::PipelineGraph;
use crate::graph::registry::{NodeId, default_registry};
use crate::params::Effects;

const MAX_REF_DEPTH: usize = 16;

#[derive(Debug, Clone, Default)]
struct TrieNode {
    node: Option<NodeId>,
    children: HashMap<String, TrieNode>,
}

/// Prefix trie mapping JSON Pointer paths to [`NodeId`] using longest-prefix match,
/// built from `x-literaw.node` annotations in `params.schema.json` (REQ-P02-10).
#[derive(Debug, Clone, Default)]
pub struct PathToNodeMap {
    root: TrieNode,
}

impl PathToNodeMap {
    /// Builds a `PathToNodeMap` by walking `schema` (resolving local `$ref`s) and
    /// recording `x-literaw.node` annotations at each path.
    #[must_use]
    pub fn from_schema(schema: &Value) -> Self {
        let mut map = Self::default();
        let mut segments = Vec::new();
        map.collect_from_schema(schema, schema, &mut segments, 0);
        map
    }

    fn collect_from_schema(
        &mut self,
        root: &Value,
        current: &Value,
        segments: &mut Vec<String>,
        depth: usize,
    ) {
        if depth > MAX_REF_DEPTH {
            return;
        }
        let target = resolve_ref(root, current, 0);

        if let Some(node_str) = extract_node_id(current).or_else(|| extract_node_id(target))
            && let Some(node_id) = lookup_node_id(node_str)
        {
            self.insert(segments, node_id);
        }

        if let Some(props) = target.get("properties").and_then(Value::as_object) {
            for (key, prop_schema) in props {
                segments.push(key.clone());
                self.collect_from_schema(root, prop_schema, segments, depth + 1);
                segments.pop();
            }
        }
    }

    fn insert(&mut self, segments: &[String], node_id: NodeId) {
        let mut curr = &mut self.root;
        for seg in segments {
            curr = curr.children.entry(seg.clone()).or_default();
        }
        curr.node = Some(node_id);
    }

    /// Resolves a JSON Pointer (e.g. `"/lens/distortion"`, `"/masks/0/opacity"`) to the
    /// owning [`NodeId`] via longest-prefix match.
    #[must_use]
    pub fn node_of(&self, pointer: &str) -> Option<NodeId> {
        let mut curr = &self.root;
        let mut best = curr.node;

        let trimmed = pointer.strip_prefix('/').unwrap_or(pointer);
        if trimmed.is_empty() {
            return best;
        }

        for raw_seg in trimmed.split('/') {
            let seg = unescape_pointer_segment(raw_seg);
            let Some(next) = curr.children.get(&seg) else {
                break;
            };
            curr = next;
            if let Some(id) = curr.node {
                best = Some(id);
            }
        }
        best
    }

    /// Returns all leaf JSON Pointers in `schema` that do not map to any [`NodeId`].
    #[must_use]
    pub fn unmapped_leaves(&self, schema: &Value) -> Vec<String> {
        let mut unmapped = Vec::new();
        self.collect_unmapped_leaves(schema, schema, "", &mut unmapped, 0);
        unmapped.sort();
        unmapped
    }

    fn collect_unmapped_leaves(
        &self,
        root: &Value,
        current: &Value,
        path: &str,
        out: &mut Vec<String>,
        depth: usize,
    ) {
        if depth > MAX_REF_DEPTH {
            return;
        }
        let target = resolve_ref(root, current, 0);
        if let Some(props) = target.get("properties").and_then(Value::as_object)
            && !props.is_empty()
        {
            for (key, prop_schema) in props {
                let child_path = format!("{path}/{key}");
                self.collect_unmapped_leaves(root, prop_schema, &child_path, out, depth + 1);
            }
            return;
        }

        if !path.is_empty() && self.node_of(path).is_none() {
            out.push(path.to_owned());
        }
    }
}

impl PipelineGraph {
    /// Returns the earliest node in topological order that is dirtied by `changed_paths`
    /// according to `map` (REQ-P02-11).
    #[must_use]
    pub fn first_dirty(&self, changed_paths: &[String], map: &PathToNodeMap) -> Option<NodeId> {
        let min_idx = changed_paths
            .iter()
            .filter_map(|p| map.node_of(p))
            .filter_map(|id| self.index_of(id))
            .min()?;
        self.topo().get(min_idx).copied()
    }

    /// [`Self::first_dirty`] plus the N16 geometry rule (CHG-0097): while N16 is active it reads
    /// the view frame, so a change that moves it re-runs from N16, not N17. `lens.ca` only moves
    /// the R/B samples in N17.
    #[must_use]
    pub fn first_dirty_with_effects(
        &self,
        changed_paths: &[String],
        map: &PathToNodeMap,
        effects: &Effects,
    ) -> Option<NodeId> {
        let first = self.first_dirty(changed_paths, map)?;
        let moves_view = effects_non_neutral(effects)
            && changed_paths
                .iter()
                .any(|p| p != "/lens/ca" && map.node_of(p) == Some(NodeId("N17")));
        let n16 = NodeId("N16");
        if moves_view && self.index_of(n16) < self.index_of(first) {
            return Some(n16);
        }
        Some(first)
    }
}

fn resolve_ref<'a>(root: &'a Value, node: &'a Value, depth: usize) -> &'a Value {
    if depth >= MAX_REF_DEPTH {
        return node;
    }
    if let Some(ref_str) = node.get("$ref").and_then(Value::as_str)
        && let Some(ptr) = ref_str.strip_prefix('#')
        && let Some(target) = root.pointer(ptr)
    {
        return resolve_ref(root, target, depth + 1);
    }
    node
}

fn extract_node_id(schema_node: &Value) -> Option<&str> {
    schema_node
        .get("x-literaw")
        .and_then(|x| x.get("node"))
        .and_then(Value::as_str)
}

fn lookup_node_id(id: &str) -> Option<NodeId> {
    default_registry()
        .nodes
        .iter()
        .find(|desc| desc.id.0 == id)
        .map(|desc| desc.id)
}

fn unescape_pointer_segment(seg: &str) -> String {
    if seg.contains('~') {
        seg.replace("~1", "/").replace("~0", "~")
    } else {
        seg.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::graph::Purpose;
    use crate::graph::registry::default_registry;
    use crate::params::{SourceKind, params_schema};
    use serde_json::json;

    // TC-UNIT-PIPE-008
    #[test]
    fn path_to_node_map_covers_all_leaves_and_matches_path_to_node_table() {
        let schema = params_schema();
        let map = PathToNodeMap::from_schema(&schema);

        // Every leaf in params.schema.json must map to a node.
        let unmapped = map.unmapped_leaves(&schema);
        assert!(
            unmapped.is_empty(),
            "found unmapped schema leaves: {unmapped:?}"
        );

        // Key mappings from contracts/path-to-node.md §1 & REQ-P02-10:
        let expected = [
            ("/lens/vignetting", "N02"),
            ("/lens/profile", "N02"),
            ("/lens/distortion", "N17"),
            ("/lens/ca", "N17"),
            ("/demosaic/method", "N04"),
            ("/exposure/hl_reconstruct", "N04"),
            ("/exposure/ev", "N07"),
            ("/denoise/luma", "N04N"),
            ("/denoise/chroma", "N04N"),
            ("/heal/ops", "N04R"),
            ("/heal/ops/0", "N04R"),
            ("/wb/temp_k", "N05"),
            ("/wb/tint", "N05"),
            ("/profile/id", "N06"),
            ("/tone/shadows", "N08"),
            ("/tone/highlights", "N08"),
            ("/curve/rgb", "N09"),
            ("/presence/clarity", "N10"),
            ("/sharpen/amount", "N10D"),
            ("/hsl/red/h", "N11"),
            ("/vibrance", "N11"),
            ("/saturation", "N11"),
            ("/grading/balance", "N12"),
            ("/look/id", "N13"),
            ("/masks", "N14"),
            ("/masks/0/opacity", "N14"),
            ("/retouch/layers", "N15"),
            ("/retouch/layers/0/strength", "N15"),
            ("/effects/grain/amount", "N16"),
            ("/geometry/crop/x", "N17"),
            ("/geometry/orientation", "N17"),
        ];

        for (ptr, expected_node) in expected {
            assert_eq!(
                map.node_of(ptr),
                Some(NodeId(expected_node)),
                "path {ptr} should map to {expected_node}"
            );
        }

        // Unknown top-level path returns None.
        assert_eq!(map.node_of("/nonexistent/leaf"), None);
    }

    // TC-UNIT-PIPE-008: unmapped_leaves detects leaves without x-literaw.node
    #[test]
    fn unmapped_leaves_reports_missing_node_annotations() {
        let schema = json!({
            "type": "object",
            "properties": {
                "mapped": {
                    "x-literaw": { "node": "N08" },
                    "type": "object",
                    "properties": {
                        "a": { "type": "number" }
                    }
                },
                "orphan": {
                    "type": "object",
                    "properties": {
                        "b": { "type": "number" }
                    }
                }
            }
        });
        let map = PathToNodeMap::from_schema(&schema);
        assert_eq!(map.node_of("/mapped/a"), Some(NodeId("N08")));
        assert_eq!(map.node_of("/orphan/b"), None);
        assert_eq!(map.unmapped_leaves(&schema), vec!["/orphan/b".to_string()]);
    }

    // TC-UNIT-PIPE-008: first_dirty selects minimum topological node
    #[test]
    fn first_dirty_returns_earliest_node_in_topo_order() {
        let schema = params_schema();
        let map = PathToNodeMap::from_schema(&schema);
        let raw_graph = PipelineGraph::build(default_registry(), SourceKind::Raw, Purpose::Preview)
            .expect("RAW preview graph");

        // Empty changes -> None.
        assert_eq!(raw_graph.first_dirty(&[], &map), None);

        // Single path -> its owning node.
        assert_eq!(
            raw_graph.first_dirty(&["/tone/shadows".to_string()], &map),
            Some(NodeId("N08"))
        );

        // Multiple paths -> earliest in topo order (N07 before N17).
        assert_eq!(
            raw_graph.first_dirty(
                &[
                    "/lens/distortion".to_string(),
                    "/exposure/ev".to_string(),
                    "/effects/grain/amount".to_string(),
                ],
                &map
            ),
            Some(NodeId("N07"))
        );

        // /exposure/hl_reconstruct dirties N04 (before N07).
        assert_eq!(
            raw_graph.first_dirty(
                &[
                    "/exposure/ev".to_string(),
                    "/exposure/hl_reconstruct".to_string(),
                ],
                &map
            ),
            Some(NodeId("N04"))
        );

        // In an RGB graph, N04 is filtered out; /exposure/hl_reconstruct alone -> None,
        // combined with /exposure/ev -> N07.
        let rgb_graph = PipelineGraph::build(default_registry(), SourceKind::Rgb, Purpose::Preview)
            .expect("RGB preview graph");
        assert_eq!(
            rgb_graph.first_dirty(&["/exposure/hl_reconstruct".to_string()], &map),
            None
        );
        assert_eq!(
            rgb_graph.first_dirty(
                &[
                    "/exposure/hl_reconstruct".to_string(),
                    "/exposure/ev".to_string(),
                ],
                &map
            ),
            Some(NodeId("N07"))
        );
    }
}
