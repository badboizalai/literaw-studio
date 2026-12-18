//! Cache keys and the persistent AI cache port for the auxiliary analysis nodes A01–A05
//! (REQ-P02-26, REQ-P02-28). The pixel-node `cache_key` and `NodeCache` belong to T-P02-09.

use crate::graph::registry::NodeDesc;

/// Long edge of the A01 analysis image in pixels.
pub const ANALYSIS_LONG_EDGE: u32 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CacheKey(pub [u8; 32]);

/// Region in pixels at a pyramid level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Roi {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Persistent AI result cache, implemented by SPEC-M02 `AiResultCache` (REQ-P02-28).
///
/// Entries hold no source image, absolute path or identifying data; a corrupt entry reads as
/// `None`.
pub trait AiCachePort: Send + Sync {
    fn get(&self, key: &CacheKey) -> Option<Vec<u8>>;
    fn put(&self, key: CacheKey, bytes: &[u8]);
}

/// Context shared by all analysis nodes; independent of creative params and working space.
#[must_use]
pub fn analysis_ctx_hash(
    a01: &NodeDesc,
    source_fast_hash: &str,
    orientation: u8,
    lens_profile_hash: &[u8; 32],
) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"analysis_ctx");
    update_str(&mut h, source_fast_hash);
    h.update(&[orientation]);
    h.update(lens_profile_hash);
    h.update(&ANALYSIS_LONG_EDGE.to_le_bytes());
    h.update(&a01.impl_version.to_le_bytes());
    *h.finalize().as_bytes()
}

/// Length-prefixed so that adjacent strings cannot be confused.
fn update_str(h: &mut blake3::Hasher, s: &str) {
    h.update(&(s.len() as u64).to_le_bytes());
    h.update(s.as_bytes());
}

fn node_hasher(node: &NodeDesc) -> blake3::Hasher {
    let mut h = blake3::Hasher::new();
    update_str(&mut h, node.id.0);
    h.update(&node.impl_version.to_le_bytes());
    h
}

/// Key of A01–A03 and A05. `models` are `id@version` strings from `models.lock`.
/// `provider_class` is deliberately not an input (DEC-033, DEC-069).
#[must_use]
pub fn analysis_key(
    node: &NodeDesc,
    params_hash: &[u8; 32],
    ctx_hash: &[u8; 32],
    models: &[&str],
) -> CacheKey {
    let mut h = node_hasher(node);
    h.update(params_hash);
    h.update(ctx_hash);
    for model in models {
        update_str(&mut h, model);
    }
    CacheKey(*h.finalize().as_bytes())
}

/// Key of an A04 mask tile: the A03 (or A05) key plus `(class, face_idx, level, roi)`.
#[must_use]
pub fn mask_key(
    node: &NodeDesc,
    source: &CacheKey,
    class: &str,
    face_idx: u32,
    level: u8,
    roi: Roi,
) -> CacheKey {
    let mut h = node_hasher(node);
    h.update(&source.0);
    update_str(&mut h, class);
    h.update(&face_idx.to_le_bytes());
    h.update(&[level]);
    for v in [roi.x, roi.y, roi.w, roi.h] {
        h.update(&v.to_le_bytes());
    }
    CacheKey(*h.finalize().as_bytes())
}

/// Returns the cached result for `key`, running `infer` and storing its output only on a miss.
///
/// # Errors
/// Propagates the error of `infer`; nothing is stored in that case.
pub fn run_cached<E>(
    port: &dyn AiCachePort,
    key: CacheKey,
    infer: impl FnOnce() -> Result<Vec<u8>, E>,
) -> Result<Vec<u8>, E> {
    if let Some(bytes) = port.get(&key) {
        return Ok(bytes);
    }
    let bytes = infer()?;
    port.put(key, &bytes);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::graph::{PipelineGraph, Purpose};
    use crate::graph::registry::{NodeId, default_registry};
    use crate::params::SourceKind;
    use proptest::prelude::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemPort(Mutex<HashMap<CacheKey, Vec<u8>>>);

    impl AiCachePort for MemPort {
        fn get(&self, key: &CacheKey) -> Option<Vec<u8>> {
            self.0.lock().expect("lock").get(key).cloned()
        }
        fn put(&self, key: CacheKey, bytes: &[u8]) {
            self.0.lock().expect("lock").insert(key, bytes.to_vec());
        }
    }

    fn node(id: &'static str) -> &'static NodeDesc {
        default_registry().get(NodeId(id)).expect("node")
    }

    type KeyInput = (usize, u32, u8, u8, Vec<String>);

    fn key_of((id, impl_version, params, ctx, models): &KeyInput) -> CacheKey {
        let mut desc = *node(["A01", "A02", "A03", "A05"][*id]);
        desc.impl_version = *impl_version;
        let models: Vec<&str> = models.iter().map(String::as_str).collect();
        analysis_key(&desc, &[*params; 32], &[*ctx; 32], &models)
    }

    fn key_input() -> impl Strategy<Value = KeyInput> {
        (
            0usize..4,
            1u32..3,
            0u8..2,
            0u8..2,
            prop::collection::vec("[ab@;]{0,3}", 0..3),
        )
    }

    proptest! {
        // TC-UNIT-PIPE-021, TC-UNIT-PIPE-009
        #[test]
        fn analysis_keys_are_equal_iff_inputs_are_equal(a in key_input(), b in key_input()) {
            prop_assert_eq!(key_of(&a), key_of(&a));
            prop_assert_eq!(key_of(&a) == key_of(&b), a == b);
        }
    }

    // TC-UNIT-PIPE-021
    #[test]
    fn analysis_ctx_hash_changes_with_each_input() {
        let a01 = node("A01");
        let base = analysis_ctx_hash(a01, "b3:aa", 1, &[0; 32]);
        assert_eq!(base, analysis_ctx_hash(a01, "b3:aa", 1, &[0; 32]));
        assert_ne!(base, analysis_ctx_hash(a01, "b3:ab", 1, &[0; 32]));
        assert_ne!(base, analysis_ctx_hash(a01, "b3:aa", 6, &[0; 32]));
        assert_ne!(base, analysis_ctx_hash(a01, "b3:aa", 1, &[1; 32]));
        let mut bumped = *a01;
        bumped.impl_version += 1;
        assert_ne!(base, analysis_ctx_hash(&bumped, "b3:aa", 1, &[0; 32]));
    }

    // TC-UNIT-PIPE-021
    #[test]
    fn mask_key_changes_with_each_input() {
        let a04 = node("A04");
        let roi = Roi {
            x: 0,
            y: 0,
            w: 8,
            h: 8,
        };
        let src = CacheKey([1; 32]);
        let base = mask_key(a04, &src, "skin", 0, 0, roi);
        assert_eq!(base, mask_key(a04, &src, "skin", 0, 0, roi));
        for other in [
            mask_key(a04, &CacheKey([2; 32]), "skin", 0, 0, roi),
            mask_key(a04, &src, "hair", 0, 0, roi),
            mask_key(a04, &src, "skin", 1, 0, roi),
            mask_key(a04, &src, "skin", 0, 1, roi),
            mask_key(a04, &src, "skin", 0, 0, Roi { x: 1, ..roi }),
        ] {
            assert_ne!(base, other);
        }
    }

    #[test]
    fn failed_inference_is_not_cached() {
        let port = MemPort::default();
        let key = CacheKey([7; 32]);
        assert_eq!(run_cached(&port, key, || Err("boom")), Err("boom"));
        assert_eq!(port.get(&key), None);
    }

    // TC-INT-PIPE-020 (mock executor; background cancellation needs the T-P02-11 scheduler)
    #[test]
    fn repeated_renders_reuse_analysis_and_orientation_reruns_it() {
        let port = MemPort::default();
        let graph = PipelineGraph::build(default_registry(), SourceKind::Raw, Purpose::Preview)
            .expect("graph");
        let mut runs: Vec<NodeId> = Vec::new();
        let mut run = |orientation: u8| {
            let ctx = analysis_ctx_hash(node("A01"), "b3:aa", orientation, &[0; 32]);
            for &id in graph
                .topo()
                .iter()
                .filter(|id| ["A01", "A02", "A03"].contains(&id.0))
            {
                let key = analysis_key(node(id.0), &[0; 32], &ctx, &["m@1"]);
                run_cached(&port, key, || {
                    runs.push(id);
                    Ok::<_, ()>(vec![1])
                })
                .expect("mock inference");
            }
        };
        // Tone params are not an input of any analysis key, so 50 drags hit the cache.
        for _ in 0..50 {
            run(1);
        }
        run(6);
        let expected = ["A01", "A02", "A03", "A01", "A02", "A03"].map(NodeId);
        assert_eq!(runs, expected);
    }
}
