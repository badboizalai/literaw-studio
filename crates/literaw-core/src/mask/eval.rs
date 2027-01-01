//! SPEC-M01 T-M01-17 — α của mask trong tài liệu cho N14, chung cho preview và export
//! (REQ-M01-10..13, REQ-M01-19).

use std::collections::HashMap;
use std::iter::once;
use std::sync::{Arc, Mutex, PoisonError};

use literaw_color::oklab::OklabWork;
use tokio_util::sync::CancellationToken;

use super::analytic::eval_analytic;
use super::cache::MaskCache;
use super::coord::RenderRegion;
use super::feather::FeatherPlan;
use super::refine::{JointBilateral, ParallelBilateral, filter};
use super::stroke::GuideSource;
use crate::analysis::mask_refine::{FaceId, MaskClass, MaskRefine, MaskSet};
use crate::geom::GeomMap;
use crate::graph::ExecError;
use crate::graph::develop::FeatureAnalysis;
use crate::ops::pyramid::Plane;
use crate::params::mask::{AiRef, CombineOp, Mask, MaskError, Shape, Stroke, combine};

/// Nét của lần render trước theo (thành phần, level), để chỉ vẽ lại vùng bẩn (REQ-M01-19).
pub(crate) type LastStrokes = Mutex<HashMap<(String, u8), Vec<Stroke>>>;

/// Dữ liệu ngoài tài liệu mà α cần. `map` ở kích thước L0.
pub(crate) struct MaskEvaluator<'a> {
    pub map: &'a GeomMap,
    pub guide: &'a dyn GuideSource,
    pub ai: Option<&'a FeatureAnalysis>,
    pub scene_masks: &'a HashMap<String, Arc<MaskSet>>,
    pub cache: MaskCache<'a>,
    pub last_strokes: &'a LastStrokes,
    pub work: OklabWork,
    pub cancel: &'a CancellationToken,
}

impl MaskEvaluator<'_> {
    /// α sau kết hợp → contrast → smooth → feather trên `region`; chưa `invert`/`opacity`.
    /// `pixels` là đầu vào N14 của đúng `region`, chỉ đọc khi [`reads_pixels`].
    pub fn filtered(
        &self,
        mask: &Mask,
        region: RenderRegion,
        pixels: &[[f32; 3]],
    ) -> Result<Arc<[f32]>, ExecError> {
        let o_long = self.map.src_size.0.max(self.map.src_size.1);
        let render = || {
            let alpha = Plane {
                w: region.w as usize,
                h: region.h as usize,
                data: self.combined(mask, region, pixels)?,
            };
            let guide = if mask.refine.smooth > 0.0 {
                self.guide.oklab(region)?
            } else {
                Vec::new()
            };
            let smoother = ParallelBilateral(JointBilateral::at_level(o_long, region.level));
            let sigma = FeatherPlan::for_render(mask.feather, o_long, region.level).sigma_px;
            Ok(Some(filter(&alpha, &guide, mask, &smoother, sigma).data))
        };
        self.cache
            .plane(shapes(mask), self.geometry_hash(mask)?, region, render)
            .map_err(|e| self.error(&e))?
            .ok_or_else(|| ExecError::Other("N14 mask has no alpha".into()))
    }

    fn error(&self, e: &MaskError) -> ExecError {
        if self.cancel.is_cancelled() {
            ExecError::Cancelled
        } else {
            ExecError::Other(e.to_string())
        }
    }

    fn geometry_hash(&self, mask: &Mask) -> Result<[u8; 32], ExecError> {
        let mut h = blake3::Hasher::new();
        h.update(b"n14-alpha-v1");
        serde_json::to_writer(
            &mut h,
            &(&mask.base, &mask.components, mask.refine, mask.feather),
        )
        .map_err(|e| ExecError::Other(e.to_string()))?;
        if let Some(analysis) = self.ai.filter(|_| shapes(mask).any(is_ai)) {
            h.update(&analysis.key);
        }
        for ai in shapes(mask).filter_map(|shape| match shape {
            Shape::Ai { ai, .. } => Some(ai),
            _ => None,
        }) {
            h.update(&[u8::from(scene_plane(self.scene_masks, ai).is_some())]);
        }
        Ok(*h.finalize().as_bytes())
    }

    /// Plane AI vắng có α = 0 sau `invert` của thành phần, nên không phủ toàn ảnh (REQ-M01-13).
    fn combined(
        &self,
        mask: &Mask,
        region: RenderRegion,
        pixels: &[[f32; 3]],
    ) -> Result<Vec<f32>, MaskError> {
        let mut alpha = self
            .component(&mask.id, &mask.base, region, pixels)?
            .unwrap_or_else(|| vec![0.0; region.w as usize * region.h as usize]);
        for c in &mask.components {
            let id = format!("{}/{}", mask.id, c.cid);
            let Some(plane) = self.component(&id, &c.shape, region, pixels)? else {
                if c.op == CombineOp::Intersect {
                    alpha.fill(0.0);
                }
                continue;
            };
            let opacity = f32::from(c.opacity) / 100.0;
            for (a, b) in alpha.iter_mut().zip(plane) {
                let b = if c.invert { 1.0 - b } else { b };
                *a = combine(c.op, *a, b * opacity);
            }
        }
        Ok(alpha)
    }

    /// `None`: plane AI chưa có.
    fn component(
        &self,
        id: &str,
        shape: &Shape,
        region: RenderRegion,
        pixels: &[[f32; 3]],
    ) -> Result<Option<Vec<f32>>, MaskError> {
        match shape {
            Shape::Brush { strokes, raster } => {
                let slot = (id.to_owned(), region.level);
                let previous = self.last().get(&slot).cloned();
                let alpha = self.cache.brush(
                    strokes,
                    raster.as_ref(),
                    region,
                    self.map,
                    Some(self.guide),
                    previous.as_deref(),
                )?;
                if previous.as_ref() != Some(strokes) {
                    self.last().insert(slot, strokes.clone());
                }
                Ok(Some(
                    alpha.iter().map(|&a| f32::from(a) / 65535.0).collect(),
                ))
            }
            Shape::Ai { ai, face_ref } => self.ai_alpha(ai, face_ref.as_ref(), region),
            _ => Ok(eval_analytic(shape, region, self.map, pixels, &self.work)),
        }
    }

    fn last(&self) -> std::sync::MutexGuard<'_, HashMap<(String, u8), Vec<Stroke>>> {
        self.last_strokes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn ai_alpha(
        &self,
        ai: &AiRef,
        face_ref: Option<&serde_json::Value>,
        region: RenderRegion,
    ) -> Result<Option<Vec<f32>>, MaskError> {
        if let Some((set, class)) = scene_plane(self.scene_masks, ai) {
            let refine = MaskRefine::new(self.map, self.map.src_size.into(), self.guide);
            let plane = refine
                .mask_at(set, class, None, region, self.cancel)
                .map_err(|e| MaskError::InvalidArg {
                    path: "ai".into(),
                    reason: e.to_string(),
                    max: None,
                })?;
            return Ok(Some(
                plane.into_iter().map(|a| f32::from(a) / 255.0).collect(),
            ));
        }
        let Some(analysis) = self.ai else {
            return Ok(None);
        };
        let face = face_id(face_ref);
        let classes = available(analysis, ai, face);
        if classes.is_empty() {
            return Ok(None);
        }
        let mut alpha = vec![0u8; region.w as usize * region.h as usize];
        for class in classes {
            let (_, plane) = analysis
                .mask_at(class, face.as_ref(), region, self.cancel)
                .map_err(|e| MaskError::InvalidArg {
                    path: "ai".into(),
                    reason: e.to_string(),
                    max: None,
                })?;
            for (a, b) in alpha.iter_mut().zip(plane) {
                *a = (*a).max(b);
            }
        }
        Ok(Some(
            alpha.into_iter().map(|a| f32::from(a) / 255.0).collect(),
        ))
    }
}

fn shapes(mask: &Mask) -> impl Iterator<Item = &Shape> {
    once(&mask.base).chain(mask.components.iter().map(|c| &c.shape))
}

fn is_ai(shape: &Shape) -> bool {
    matches!(shape, Shape::Ai { .. })
}

/// Mask có thành phần lấy plane từ phân tích AI.
pub(crate) fn uses_ai(mask: &Mask) -> bool {
    shapes(mask).any(is_ai)
}

/// Mask đọc màu của ảnh đầu vào N14.
pub(crate) fn reads_pixels(mask: &Mask) -> bool {
    shapes(mask).any(|s| matches!(s, Shape::Luminance { .. } | Shape::Color { .. }))
}

/// Ít nhất một thành phần `ai` chưa có plane (đang tính, thiếu model hoặc không có mặt đó).
pub(crate) fn misses_ai_plane(
    mask: &Mask,
    analysis: Option<&FeatureAnalysis>,
    scene_masks: &HashMap<String, Arc<MaskSet>>,
) -> bool {
    shapes(mask).any(|shape| match shape {
        Shape::Ai { ai, face_ref } => {
            scene_plane(scene_masks, ai).is_none()
                && analysis.is_none_or(|a| available(a, ai, face_id(face_ref.as_ref())).is_empty())
        }
        _ => false,
    })
}

fn scene_plane<'a>(
    masks: &'a HashMap<String, Arc<MaskSet>>,
    ai: &AiRef,
) -> Option<(&'a MaskSet, MaskClass)> {
    let class = match ai.task.as_str() {
        "person" => MaskClass::Person,
        "subject" => MaskClass::Subject,
        "sky" => MaskClass::Sky,
        _ => return None,
    };
    if ai.classes.as_slice() != [class.as_snake_case()] {
        return None;
    }
    let set = masks.get(ai.maskset_hash.as_ref()?)?;
    let plane = set.global.get(&class)?;
    // An empty subject never defines a background. Its inverted mask stays ineffective.
    if class == MaskClass::Subject && plane.low_confidence && !plane.data.iter().any(|&a| a > 0) {
        return None;
    }
    Some((set, class))
}

fn face_id(face_ref: Option<&serde_json::Value>) -> Option<FaceId> {
    let id = face_ref?["faceId"].as_str()?;
    u64::from_str_radix(id, 16).ok().map(FaceId)
}

/// Các lớp của `ai` có trong kết quả phân tích. `MaskSet` chỉ chứa lớp của M04; chủ thể và bầu trời
/// (M05) chưa có nguồn plane nên trả rỗng.
fn available(analysis: &FeatureAnalysis, ai: &AiRef, face: Option<FaceId>) -> Vec<MaskClass> {
    if !matches!(ai.task.as_str(), "face_parts" | "person" | "person_seg") {
        return Vec::new();
    }
    (1..=u8::MAX)
        .map_while(MaskClass::from_u8)
        .filter(|class| {
            ai.classes.iter().any(|name| name == class.as_snake_case())
                && analysis.masks.plane(*class, face.as_ref()).is_some()
        })
        .collect()
}
