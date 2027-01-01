//! Executors for graph nodes A01 (analysis image) and A02 (face analysis).

use std::time::Instant;

use literaw_ai::face::{AnalysisImage, FaceError, FaceOptions, FacePipeline, FaceSet};
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use super::PyramidSource;
use crate::graph::ANALYSIS_LONG_EDGE;
use crate::params::DevelopParams;

impl PyramidSource<'_> {
    pub(super) fn run_a01(
        &self,
        long_edge: u32,
        cancel: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        let (w, h, level) = self.frame(long_edge);
        let span = debug_span!("node", id = "A01", level, cache = "miss", ms = field::Empty);
        let start = Instant::now();
        let result = span.in_scope(|| {
            let gain = self.gain(cancel)?;
            let full = [
                [1.0 / f64::from(w), 0.0, 0.0],
                [0.0, 1.0 / f64::from(h), 0.0],
            ];
            let px = self
                .resample(full, level)?
                .run((w, h), cancel, |rgb| self.encoder.srgb8(rgb, gain))?;
            Ok(AnalysisImage {
                w,
                h,
                rgb8: px.into_flattened(),
                space: self.space,
                exposure_gain: gain,
                ctx_hash: self.ctx_hash,
            })
        });
        span.record("ms", start.elapsed().as_secs_f64() * 1e3);
        result
    }
}

/// Runs A02 on the session's analysis worker. The source must describe the same
/// image, orientation and lens profile as this analysis request. Only `ai.face`
/// options affect A02. The M02 cache in `pipeline` is checked before rendering A01.
/// The returned flag reports a cache hit.
///
/// # Errors
/// Propagates cancellation, source errors and model errors from the face pipeline.
pub fn run_face_analysis(
    source: &PyramidSource<'_>,
    pipeline: &FacePipeline,
    params: &DevelopParams,
    cancel: &CancellationToken,
) -> Result<(FaceSet, bool), FaceError> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 1..=32
    let opts = FaceOptions {
        analysis_long_edge: ANALYSIS_LONG_EDGE,
        group_mode: params.ai.face.group_mode,
        max_landmark_faces: params.ai.face.max_landmark_faces.clamp(1, 32) as u8,
        ..FaceOptions::default()
    };
    let span = debug_span!(
        "node",
        id = "A02",
        level = 0u8,
        cache = field::Empty,
        model = field::Empty,
        ms = field::Empty
    );
    let start = Instant::now();
    let result =
        span.in_scope(|| pipeline.analyze_with_ctx(source, &source.ctx_hash, &opts, cancel));
    span.record("ms", start.elapsed().as_secs_f64() * 1e3);
    if let Ok((set, hit)) = &result {
        span.record("cache", if *hit { "hit" } else { "miss" });
        if let Some(model) = set.models.first() {
            span.record("model", model.as_str());
        }
    }
    result
}
