//! [`NodeExec`] and the CPU reference executor over the pixel chain (REQ-P02-11, -18, -19).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use crate::graph::cache::{CacheEntry, CacheKey, NodeCache, Quality, RenderCtx, Roi, cache_key};
use crate::graph::graph::PipelineGraph;
use crate::graph::registry::{NodeId, NodeRegistry};
use crate::params::{DevelopParams, params_hash};

/// What a node gets for one dispatch. `inputs` follows the order of `NodeDesc::inputs`.
pub struct NodeInput<'a> {
    pub inputs: &'a [Arc<CacheEntry>],
    pub roi: Roi,
    pub level: u8,
    pub quality: Quality,
    pub cancel: &'a CancellationToken,
}

#[derive(Debug, thiserror::Error)]
pub enum ExecError {
    #[error("cancelled")]
    Cancelled,
    #[error("oom")]
    Oom,
    #[error("device lost")]
    DeviceLost,
    #[error("{0}")]
    Other(String),
}

pub trait NodeExec: Send + Sync {
    fn id(&self) -> NodeId;

    /// CPU reference, required for golden and parity tests (REQ-P02-18). Implementations check
    /// `input.cancel` at tile or pass boundaries.
    ///
    /// # Errors
    /// [`ExecError`] on cancellation or failure.
    fn run_cpu(&self, p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError>;

    /// `true` khi tham số trung tính: executor bỏ qua node, key và entry là của đầu vào
    /// (REQ-P05-21). Chỉ xét node có đúng một đầu vào.
    fn is_identity(&self, _p: &DevelopParams) -> bool {
        false
    }

    /// GPU path (F02/P11); `None` means the node is CPU only.
    fn run_gpu(
        &self,
        _p: &DevelopParams,
        _input: NodeInput<'_>,
    ) -> Option<Result<CacheEntry, ExecError>> {
        None
    }
}

/// One render of the pixel chain.
pub struct ExecRequest<'a> {
    pub params: &'a DevelopParams,
    pub ctx: &'a RenderCtx,
    pub session: &'a str,
    pub roi: Roi,
    pub level: u8,
    pub quality: Quality,
    pub cancel: &'a CancellationToken,
}

/// Runs the graph in topological order with `run_cpu`, reusing cached outputs. Analysis nodes
/// (A01–A05) run outside the pixel chain and are skipped (REQ-P02-31).
pub struct CpuExecutor<'a> {
    registry: &'a NodeRegistry,
    graph: &'a PipelineGraph,
    nodes: &'a HashMap<NodeId, Box<dyn NodeExec>>,
    cache: &'a dyn NodeCache,
}

impl<'a> CpuExecutor<'a> {
    #[must_use]
    pub fn new(
        registry: &'a NodeRegistry,
        graph: &'a PipelineGraph,
        nodes: &'a HashMap<NodeId, Box<dyn NodeExec>>,
        cache: &'a dyn NodeCache,
    ) -> Self {
        Self {
            registry,
            graph,
            nodes,
            cache,
        }
    }

    /// Returns the output of the last pixel node and emits one `node{id,level,cache,ms}` span per
    /// node.
    ///
    /// # Errors
    /// [`ExecError::Cancelled`] if the token fires before a node, [`ExecError::Oom`] if an output
    /// exceeds the cache budget, [`ExecError::Other`] for a node without descriptor or executor,
    /// and any error of the node itself.
    pub fn run(&self, req: &ExecRequest<'_>) -> Result<Arc<CacheEntry>, ExecError> {
        let mut done: HashMap<NodeId, (CacheKey, Arc<CacheEntry>)> = HashMap::new();
        let mut last = None;
        for &id in self.graph.topo().iter().filter(|id| !id.0.starts_with('A')) {
            if req.cancel.is_cancelled() {
                return Err(ExecError::Cancelled);
            }
            let desc = self
                .registry
                .get(id)
                .ok_or_else(|| ExecError::Other(format!("unregistered node {}", id.0)))?;
            // Skipped A* inputs and raw-only inputs of an RGB graph are absent.
            let (keys, inputs): (Vec<CacheKey>, Vec<Arc<CacheEntry>>) = desc
                .inputs
                .iter()
                .filter_map(|i| done.get(i))
                .map(|(k, e)| (*k, Arc::clone(e)))
                .unzip();
            if let ([key], [entry]) = (keys.as_slice(), inputs.as_slice())
                && self
                    .nodes
                    .get(&id)
                    .is_some_and(|n| n.is_identity(req.params))
            {
                last = Some(Arc::clone(entry));
                done.insert(id, (*key, Arc::clone(entry)));
                continue;
            }
            let key = cache_key(
                desc,
                &params_hash(req.params, desc.sections),
                &keys,
                &[],
                req.roi,
                req.level,
                req.quality,
                req.ctx,
            );
            let cached = self.cache.get(&key);
            let span = debug_span!(
                "node",
                id = id.0,
                level = req.level,
                cache = if cached.is_some() { "hit" } else { "miss" },
                ms = field::Empty
            );
            let _entered = span.enter();
            let start = Instant::now();
            let entry = if let Some(entry) = cached {
                entry
            } else {
                let exec = self
                    .nodes
                    .get(&id)
                    .ok_or_else(|| ExecError::Other(format!("no executor for {}", id.0)))?;
                let mut entry = exec.run_cpu(
                    req.params,
                    NodeInput {
                        inputs: &inputs,
                        roi: req.roi,
                        level: req.level,
                        quality: req.quality,
                        cancel: req.cancel,
                    },
                )?;
                req.session.clone_into(&mut entry.session);
                // Every output is kept, `CacheClass::None` included (a GPU fusion hint): AC-P02-08
                // needs N05/N07 to hit when only a later node changes.
                self.cache.insert(key, entry).map_err(|_| ExecError::Oom)?
            };
            span.record("ms", start.elapsed().as_secs_f64() * 1e3);
            last = Some(Arc::clone(&entry));
            done.insert(id, (key, entry));
        }
        last.ok_or_else(|| ExecError::Other("empty graph".into()))
    }
}
