//! Deterministic tiled CPU nodes standing in for the real algorithms of P03–P10.

use rayon::prelude::*;
use std::collections::HashMap;

use crate::graph::cache::{CacheEntry, CachePayload};
use crate::graph::exec_cpu::{ExecError, NodeExec, NodeInput};
use crate::graph::graph::PipelineGraph;
use crate::graph::registry::NodeId;
use crate::params::DevelopParams;

const TILE: usize = 256 * 256;

/// One-channel node: `0.5 · Σ inputs + seed(id) + position`.
pub struct MockNode(pub NodeId);

impl NodeExec for MockNode {
    fn id(&self) -> NodeId {
        self.0
    }

    fn run_cpu(&self, _p: &DevelopParams, input: NodeInput<'_>) -> Result<CacheEntry, ExecError> {
        let sources = input
            .inputs
            .iter()
            .map(|e| match &e.payload {
                CachePayload::Cpu(data) => Ok(data),
                _ => Err(ExecError::Other("mock node needs f32 input".into())),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let seed = f32::from(self.0.0.bytes().fold(0u8, u8::wrapping_add)) / 255.0;
        let mut out = vec![0.0f32; input.roi.w as usize * input.roi.h as usize];
        out.par_chunks_mut(TILE)
            .enumerate()
            .try_for_each(|(t, tile)| {
                if input.cancel.is_cancelled() {
                    return Err(ExecError::Cancelled);
                }
                for (i, v) in tile.iter_mut().enumerate() {
                    let at = t * TILE + i;
                    let sum: f32 = sources.iter().filter_map(|s| s.get(at)).sum();
                    #[allow(clippy::cast_precision_loss)]
                    let pos = (at % 997) as f32 / 997.0;
                    *v = 0.5 * sum + seed + pos;
                }
                Ok(())
            })?;
        let bytes = size_of_val(out.as_slice()) as u64;
        Ok(CacheEntry::new(
            CachePayload::Cpu(out.into()),
            bytes,
            self.0,
            input.level,
            String::new(),
        ))
    }
}

/// A [`MockNode`] for every node of `graph`.
#[must_use]
pub fn mock_executors(graph: &PipelineGraph) -> HashMap<NodeId, Box<dyn NodeExec>> {
    graph
        .topo()
        .iter()
        .map(|&id| (id, Box::new(MockNode(id)) as Box<dyn NodeExec>))
        .collect()
}
