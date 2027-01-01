//! SPEC-M05 T-M05-05 — A05 trên analysis worker: khóa DEC-033, cache LRMK, giao plane cho A04.

use std::{collections::BTreeMap, sync::Arc, time::Instant};

use literaw_ai::{
    face::{AnalysisImage, AnalysisSource, FaceSet},
    parsing::{Capability, MaskClass, MaskSet, MaskSource, ParseError, PersonSegmenter},
    runtime::AiError,
};
use tokio_util::sync::CancellationToken;
use tracing::{debug_span, field};

use super::{
    CLASSIC_SKY_IMPL_VERSION, check_cancel, classic_sky_from_analysis, segment_person,
    segment_subject,
};
use crate::{
    analysis::parsing::faceset_hash,
    graph::{
        ANALYSIS_LONG_EDGE, AiCachePort, CacheKey, NodeDesc, NodeId, analysis_key,
        default_registry, develop::FeatureAnalysis,
    },
    mask::{coord::CoordMap, stroke::GuideSource},
    params::{DevelopParams, params_hash},
};

/// Task chuẩn hóa trước khi lấy khóa A05. Nền dùng Subject rồi đảo ở M01.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegTask {
    Person,
    Subject,
    Sky,
}

impl SegTask {
    fn class(self) -> MaskClass {
        match self {
            Self::Person => MaskClass::Person,
            Self::Subject => MaskClass::Subject,
            Self::Sky => MaskClass::Sky,
        }
    }
}

/// Đường tính A05, trả `MaskSet` chỉ có plane toàn cục.
pub trait SceneSegmenter: Send + Sync {
    /// # Errors
    /// Lỗi nguồn ảnh, suy luận, hủy, hoặc Segmenter chưa khả dụng.
    fn run(
        &self,
        source: &dyn AnalysisSource,
        faces: Option<&FaceSet>,
        task: SegTask,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError>;
}

/// Segmenter đã qua gate M02 (nếu có) và đường cổ điển.
pub struct SceneSegmentationPipeline {
    segmenter: Option<(Arc<dyn PersonSegmenter>, String)>,
}

impl SceneSegmentationPipeline {
    /// `segmenter` là adapter kèm phiên bản model; `None` khi chưa khả dụng.
    #[must_use]
    pub fn new(segmenter: Option<(Arc<dyn PersonSegmenter>, String)>) -> Self {
        Self { segmenter }
    }

    /// `id@version` của model tham gia đường tính; trời cổ điển không dùng model.
    fn models(&self, task: SegTask) -> Vec<String> {
        self.segmenter
            .iter()
            .filter(|_| task != SegTask::Sky)
            .map(|(model, version)| format!("{}@{version}", model.model_id()))
            .collect()
    }

    fn person(
        &self,
        source: &dyn AnalysisSource,
        faces: Option<&FaceSet>,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError> {
        let (segmenter, version) = self
            .segmenter
            .as_ref()
            .ok_or_else(|| AiError::ProviderUnavailable("person segmenter".into()))?;
        segment_person(source, faces, segmenter.as_ref(), version, cancel)
    }
}

impl SceneSegmenter for SceneSegmentationPipeline {
    fn run(
        &self,
        source: &dyn AnalysisSource,
        faces: Option<&FaceSet>,
        task: SegTask,
        cancel: &CancellationToken,
    ) -> Result<MaskSet, ParseError> {
        check_cancel(cancel)?;
        let plane = match task {
            SegTask::Person => return self.person(source, faces, cancel),
            SegTask::Sky => {
                let image = source.analysis_image(ANALYSIS_LONG_EDGE, cancel)?;
                classic_sky_from_analysis(&image, cancel)?
            }
            SegTask::Subject => match self.person(source, faces, cancel) {
                Ok(set) => {
                    let person = set
                        .global
                        .get(&MaskClass::Person)
                        .ok_or_else(|| AiError::Runtime("person plane missing".into()))?;
                    segment_subject(source, faces, Ok(person), cancel)?.plane
                }
                Err(error) => segment_subject(source, faces, Err(error), cancel)?.plane,
            },
        };
        Ok(MaskSet {
            capability: if plane.source == MaskSource::Classic {
                Capability::Basic
            } else {
                Capability::Reduced
            },
            faceset_hash: faces
                .filter(|_| task != SegTask::Sky)
                .map_or([0; 32], faceset_hash),
            mask_w: plane.w,
            mask_h: plane.h,
            global: BTreeMap::from([(task.class(), plane)]),
            faces: Vec::new(),
            face_owner: None,
            models: self.models(task),
            impl_version: 1,
        })
    }
}

/// Khóa RAM/đĩa của A05. Provider/precision không tham gia; trời không phụ thuộc A02, còn người và
/// chủ thể phân biệt "chưa có A02" với `FaceSet` rỗng.
#[must_use]
pub fn a05_cache_key(
    node: &NodeDesc,
    params: &DevelopParams,
    ctx_hash: &[u8; 32],
    task: SegTask,
    faces: Option<&FaceSet>,
    models: &[&str],
) -> CacheKey {
    let mut h = blake3::Hasher::new();
    h.update(&params_hash(params, node.sections));
    h.update(&[task as u8]);
    h.update(&CLASSIC_SKY_IMPL_VERSION.to_le_bytes());
    if let Some(faces) = faces.filter(|_| task != SegTask::Sky) {
        h.update(&faceset_hash(faces));
    }
    analysis_key(node, h.finalize().as_bytes(), ctx_hash, models)
}

/// Kết quả A05 và khóa đĩa của nó.
pub struct SceneSegOutput {
    pub key: CacheKey,
    pub masks: MaskSet,
    pub cache_hit: bool,
}

impl SceneSegOutput {
    /// Giao plane toàn cục cho A04 qua `FeatureAnalysis::mask_at` với `face = None`.
    #[must_use]
    pub fn into_feature_analysis(
        self,
        source_size_l0: [u32; 2],
        coords: Arc<dyn CoordMap>,
        guide: Arc<dyn GuideSource>,
    ) -> FeatureAnalysis {
        FeatureAnalysis {
            key: self.key.0,
            source_size_l0,
            coords,
            guide,
            masks: Arc::new(self.masks),
            faces: Vec::new(),
        }
    }
}

/// Chạy A05 đã đăng ký: đọc `AiCachePort` trước, chỉ mở span khi thật sự tính.
///
/// # Errors
/// Thiếu node A05, hủy, lỗi nguồn ảnh hoặc suy luận. Lỗi không ghi cache.
#[allow(clippy::too_many_arguments)] // cùng dạng với run_person_parsing, thêm task
pub fn run_scene_segmentation(
    source: &dyn AnalysisSource,
    image: &AnalysisImage,
    faces: Option<&FaceSet>,
    task: SegTask,
    pipeline: &SceneSegmentationPipeline,
    params: &DevelopParams,
    cache: &dyn AiCachePort,
    cancel: &CancellationToken,
) -> Result<SceneSegOutput, ParseError> {
    check_cancel(cancel)?;
    let node = default_registry()
        .get(NodeId("A05"))
        .ok_or_else(|| AiError::Runtime("node A05 not registered".into()))?;
    let models = pipeline.models(task);
    let model_refs: Vec<_> = models.iter().map(String::as_str).collect();
    let key = a05_cache_key(node, params, &image.ctx_hash, task, faces, &model_refs);

    // LRMK hỏng hoặc không khớp khóa được coi là miss.
    let cached = cache
        .get(&key)
        .and_then(|bytes| MaskSet::from_bytes(&bytes).ok())
        .filter(|set| set.models == models && set.global.contains_key(&task.class()));
    check_cancel(cancel)?;
    if let Some(masks) = cached {
        return Ok(SceneSegOutput {
            key,
            masks,
            cache_hit: true,
        });
    }

    let span = debug_span!(
        "node",
        id = node.id.0,
        level = 0u8,
        cache = "miss",
        model = field::Empty,
        ms = field::Empty
    );
    if let Some(model) = model_refs.first() {
        span.record("model", model);
    }
    let start = Instant::now();
    let result = span.in_scope(|| pipeline.run(source, faces, task, cancel));
    span.record("ms", start.elapsed().as_secs_f64() * 1e3);
    let masks = result?;
    check_cancel(cancel)?;
    cache.put(key, &masks.to_bytes());
    Ok(SceneSegOutput {
        key,
        masks,
        cache_hit: false,
    })
}
