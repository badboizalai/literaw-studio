//! A03 execution on the analysis worker, with inputs from A01 and A02.

use std::{sync::Arc, time::Instant};

use literaw_ai::{
    face::{AnalysisImage, AnalysisSource, FaceSet},
    parsing::{MaskSet, ParseError},
    runtime::AiError,
};
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use super::PersonParsingPipeline;
use crate::{
    graph::{
        AiCachePort, CacheKey, NodeId, analysis_key, default_registry,
        develop::{FeatureAnalysis, FeatureFace},
    },
    mask::{coord::CoordMap, stroke::GuideSource},
    params::{DevelopParams, params_hash},
};

/// The canonical persistent A03 key and the resolved tier's masks.
pub struct PersonParsingOutput {
    pub key: CacheKey,
    pub masks: MaskSet,
}

impl PersonParsingOutput {
    /// Prepare the inputs consumed on the next preview or export render. The coordinate map
    /// and neutral guide must describe the same A01 context as the parsing inputs.
    #[must_use]
    pub fn into_feature_analysis(
        self,
        source_size_l0: [u32; 2],
        coords: Arc<dyn CoordMap>,
        guide: Arc<dyn GuideSource>,
        faces: Vec<FeatureFace>,
    ) -> FeatureAnalysis {
        // The persistent A03 slot is overwritten in place when A02 produces a different FaceSet.
        // Downstream render caches must still distinguish the two revisions.
        let mut revision = blake3::Hasher::new();
        revision.update(&self.key.0);
        revision.update(&self.masks.faceset_hash);
        FeatureAnalysis {
            key: *revision.finalize().as_bytes(),
            source_size_l0,
            coords,
            guide,
            masks: Arc::new(self.masks),
            faces,
        }
    }
}

/// Resolve registered A03 on the background analysis worker. The pixel executor consumes
/// the result through `DevelopExecutor::set_feature_analysis`.
///
/// # Errors
/// Returns an error if A03 is absent from the registry, the request is cancelled, or parsing fails.
pub fn run_person_parsing(
    source: &dyn AnalysisSource,
    image: &AnalysisImage,
    faces: &FaceSet,
    pipeline: &PersonParsingPipeline,
    params: &DevelopParams,
    cache: &dyn AiCachePort,
    cancel: &CancellationToken,
) -> Result<PersonParsingOutput, ParseError> {
    let node = default_registry()
        .get(NodeId("A03"))
        .ok_or_else(|| AiError::Runtime("node A03 not registered".into()))?;
    let masks = pipeline.parse_cached(source, image, faces, &params.ai.parsing, cache, cancel)?;
    let models: Vec<_> = masks.models.iter().map(String::as_str).collect();
    let key = analysis_key(
        node,
        &params_hash(params, node.sections),
        &image.ctx_hash,
        &models,
    );
    Ok(PersonParsingOutput { key, masks })
}

/// Trace actual dispatches. A valid LRMK read returns before calling this function.
pub(super) fn dispatch_a03(
    models: &[&str],
    infer: impl FnOnce() -> Result<MaskSet, ParseError>,
) -> Result<MaskSet, ParseError> {
    let span = debug_span!(
        "node",
        id = "A03",
        level = 0u8,
        cache = "miss",
        model = field::Empty,
        ms = field::Empty
    );
    if let Some(model) = models.first() {
        span.record("model", model);
    }
    let start = Instant::now();
    let result = span.in_scope(infer);
    span.record("ms", start.elapsed().as_secs_f64() * 1e3);
    result
}
