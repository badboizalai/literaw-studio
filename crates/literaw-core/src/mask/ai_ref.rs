//! SPEC-M01 T-M01-07 — Thành phần `ai` qua `MaskSource` + trạng thái pending/unavailable
//! (REQ-M01-13, AC-M01-10, DEC-068).

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::iter::once;

use literaw_color::oklab::OklabWork;
use tokio_util::sync::CancellationToken;

use super::analytic::eval_analytic;
use super::coord::{CoordMap, RenderRegion};
use super::refine::contrast;
use super::stroke::{CpuStrokes, StrokeRasterizer};
use crate::analysis::mask_refine::{FaceId, MaskClass};
use crate::graph::develop::FeatureAnalysis;
use crate::params::mask::{AiRef, CombineOp, Mask, MaskError, Shape, combine};

/// Giá trị `kind` của sự kiện `job://done` kích hoạt vẽ lại thành phần `ai` (DEC-068).
pub const AI_MASK_JOB_KIND: &str = "ai.mask";

/// Trạng thái sẵn sàng của phần AI trong một mask (REQ-M01-13, `dev://mask-state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiMaskState {
    #[default]
    Ok,
    Pending,
    Unavailable,
}

impl AiMaskState {
    #[must_use]
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ok)
    }

    #[must_use]
    pub const fn is_missing(self) -> bool {
        !self.is_ready()
    }

    /// Chuỗi wire khớp `dev://mask-state` (`contracts/ipc-mask.md` §2).
    #[must_use]
    pub const fn as_wire_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Pending => "ai_pending",
            Self::Unavailable => "ai_unavailable",
        }
    }

    /// Gộp trạng thái của nhiều thành phần `ai` trong cùng một mask.
    #[must_use]
    pub const fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unavailable, _) | (_, Self::Unavailable) => Self::Unavailable,
            (Self::Pending, _) | (_, Self::Pending) => Self::Pending,
            (Self::Ok, Self::Ok) => Self::Ok,
        }
    }
}

/// Cầu nối plane AI (M04/M05 `mask_at`). `None` = chưa sẵn sàng, không chặn render (REQ-M01-13).
pub trait MaskSource: Send + Sync {
    /// Lấy plane α R8 (0..=255) cho thành phần `ai` trên `region`.
    /// Trả `Ok(None)` khi plane đang tính, cache trống hoặc model vắng.
    ///
    /// # Errors
    /// Trả lỗi nếu tham số hoặc nguồn plane bị hỏng/hủy.
    fn mask_at(
        &self,
        ai: &AiRef,
        face_ref: Option<&serde_json::Value>,
        region: RenderRegion,
    ) -> Result<Option<Vec<u8>>, MaskError>;

    /// Trạng thái báo cho UI khi `mask_at` trả `Ok(None)` (`Pending` hoặc `Unavailable`).
    fn absent_state(&self, _ai: &AiRef, _face_ref: Option<&serde_json::Value>) -> AiMaskState {
        AiMaskState::Unavailable
    }
}

/// Kết quả đánh giá một thành phần `ai`.
#[derive(Debug, Clone, PartialEq)]
pub struct AiComponentOut {
    pub alpha: Vec<f32>,
    pub state: AiMaskState,
}

/// Kết quả đánh giá một `Mask` có thể chứa thành phần `ai`.
#[derive(Debug, Clone, PartialEq)]
pub struct AiMaskOut {
    pub alpha: Vec<f32>,
    pub state: AiMaskState,
}

fn region_len(region: RenderRegion) -> Result<usize, MaskError> {
    let w = usize::try_from(region.w).map_err(|_| MaskError::Oom)?;
    let h = usize::try_from(region.h).map_err(|_| MaskError::Oom)?;
    w.checked_mul(h).ok_or(MaskError::Oom)
}

/// Đánh giá một thành phần `ai` qua [`MaskSource`]: plane vắng → `α = 0` + cờ, không chặn.
///
/// # Errors
/// Trả [`MaskError::Oom`] khi kích thước vùng tràn, [`MaskError::InvalidArg`] khi độ dài plane
/// không khớp `region.w * region.h`, hoặc lỗi từ `source`.
pub fn eval_ai_component(
    source: &dyn MaskSource,
    ai: &AiRef,
    face_ref: Option<&serde_json::Value>,
    region: RenderRegion,
) -> Result<AiComponentOut, MaskError> {
    let len = region_len(region)?;
    if let Some(bytes) = source.mask_at(ai, face_ref, region)? {
        if bytes.len() != len {
            return Err(MaskError::InvalidArg {
                path: "/ai".into(),
                reason: format!("expected {len} alpha bytes, got {}", bytes.len()),
                max: u64::try_from(len).ok(),
            });
        }
        let alpha = bytes.into_iter().map(|b| f32::from(b) / 255.0).collect();
        Ok(AiComponentOut {
            alpha,
            state: AiMaskState::Ok,
        })
    } else {
        let state = match source.absent_state(ai, face_ref) {
            AiMaskState::Ok => AiMaskState::Pending,
            other => other,
        };
        Ok(AiComponentOut {
            alpha: vec![0.0; len],
            state,
        })
    }
}

/// Kiểm tra mask có thành phần `ai` (ở gốc hoặc trong `components[]`) hay không.
#[must_use]
pub fn mask_uses_ai(mask: &Mask) -> bool {
    once(&mask.base)
        .chain(mask.components.iter().map(|c| &c.shape))
        .any(|s| matches!(s, Shape::Ai { .. }))
}

/// Đánh giá α cuối của một mask (kết hợp thành phần, `refine.contrast`, `invert`, `opacity`)
/// bằng [`MaskSource`] cho mọi thành phần `ai` (REQ-M01-13, AC-M01-10).
///
/// Khi có thành phần `ai` chưa sẵn sàng:
/// - Thành phần `ai` vắng cho `α = 0` kể cả khi thành phần đó bật `invert`.
/// - Nếu mask bật `invert` và thành phần `ai` vắng, mask trả `α = 0` để ảnh giữ nguyên như
///   không có mask đó (không đảo thành phủ toàn khung).
///
/// # Errors
/// Trả lỗi nếu tràn kích thước vùng, giải mã nét cọ thất bại, hoặc `source` trả lỗi.
pub fn eval_ai_mask(
    mask: &Mask,
    region: RenderRegion,
    map: &dyn CoordMap,
    n14_input: &[[f32; 3]],
    source: &dyn MaskSource,
) -> Result<AiMaskOut, MaskError> {
    let len = region_len(region)?;
    if !mask.enabled || mask.opacity == 0 {
        return Ok(AiMaskOut {
            alpha: vec![0.0; len],
            state: AiMaskState::Ok,
        });
    }

    let work = OklabWork::new().map_err(|e| MaskError::InvalidArg {
        path: "/color".into(),
        reason: e.to_string(),
        max: None,
    })?;

    let mut state = AiMaskState::Ok;
    let mut alpha = match eval_shape(&mask.base, region, map, n14_input, &work, source)? {
        ShapeEval::Ready(plane) => plane,
        ShapeEval::MissingAi(s) => {
            state = state.merge(s);
            vec![0.0; len]
        }
    };

    for c in &mask.components {
        match eval_shape(&c.shape, region, map, n14_input, &work, source)? {
            ShapeEval::Ready(plane) => {
                let opacity = f32::from(c.opacity) / 100.0;
                for (a, b) in alpha.iter_mut().zip(plane) {
                    let b = if c.invert { 1.0 - b } else { b };
                    *a = combine(c.op, *a, b * opacity);
                }
            }
            ShapeEval::MissingAi(s) => {
                state = state.merge(s);
                if c.op == CombineOp::Intersect {
                    alpha.fill(0.0);
                }
            }
        }
    }

    if state.is_missing() && mask.invert {
        alpha.fill(0.0);
        return Ok(AiMaskOut { alpha, state });
    }

    if mask.refine.contrast > 0.0 {
        for a in &mut alpha {
            *a = contrast(*a, mask.refine.contrast);
        }
    }

    let opacity = f32::from(mask.opacity) / 100.0;
    for a in &mut alpha {
        let v = if mask.invert { 1.0 - *a } else { *a };
        *a = (v * opacity).clamp(0.0, 1.0);
    }

    Ok(AiMaskOut { alpha, state })
}

enum ShapeEval {
    Ready(Vec<f32>),
    MissingAi(AiMaskState),
}

fn eval_shape(
    shape: &Shape,
    region: RenderRegion,
    map: &dyn CoordMap,
    n14_input: &[[f32; 3]],
    work: &OklabWork,
    source: &dyn MaskSource,
) -> Result<ShapeEval, MaskError> {
    match shape {
        Shape::Ai { ai, face_ref } => {
            let out = eval_ai_component(source, ai, face_ref.as_ref(), region)?;
            if out.state.is_ready() {
                Ok(ShapeEval::Ready(out.alpha))
            } else {
                Ok(ShapeEval::MissingAi(out.state))
            }
        }
        Shape::Brush { strokes, raster } => {
            let r16 = CpuStrokes {
                base: raster.as_ref(),
            }
            .rasterize(strokes, region, map, None)?;
            Ok(ShapeEval::Ready(
                r16.into_iter().map(|v| f32::from(v) / 65535.0).collect(),
            ))
        }
        _ => Ok(ShapeEval::Ready(
            eval_analytic(shape, region, map, n14_input, work)
                .unwrap_or_else(|| vec![0.0; region.w as usize * region.h as usize]),
        )),
    }
}

/// Bộ bọc [`FeatureAnalysis::mask_at`] (M04 A04, T-M04-09) thành [`MaskSource`].
pub struct FeatureAnalysisMaskSource<'a> {
    analysis: Option<&'a FeatureAnalysis>,
    cancel: &'a CancellationToken,
    absent: AiMaskState,
}

impl<'a> FeatureAnalysisMaskSource<'a> {
    #[must_use]
    pub const fn ready(analysis: &'a FeatureAnalysis, cancel: &'a CancellationToken) -> Self {
        Self {
            analysis: Some(analysis),
            cancel,
            absent: AiMaskState::Unavailable,
        }
    }

    #[must_use]
    pub const fn absent(state: AiMaskState, cancel: &'a CancellationToken) -> Self {
        Self {
            analysis: None,
            cancel,
            absent: state,
        }
    }

    #[must_use]
    pub const fn with_absent_state(mut self, state: AiMaskState) -> Self {
        self.absent = state;
        self
    }
}

impl MaskSource for FeatureAnalysisMaskSource<'_> {
    fn mask_at(
        &self,
        ai: &AiRef,
        face_ref: Option<&serde_json::Value>,
        region: RenderRegion,
    ) -> Result<Option<Vec<u8>>, MaskError> {
        let Some(analysis) = self.analysis else {
            return Ok(None);
        };
        if !matches!(
            ai.task.as_str(),
            "face_parts" | "person" | "person_seg" | "subject" | "sky"
        ) {
            return Ok(None);
        }
        let face = parse_face_id(face_ref);
        let classes: Vec<MaskClass> = (1..=u8::MAX)
            .map_while(MaskClass::from_u8)
            .filter(|class| {
                ai.classes.iter().any(|name| name == class.as_snake_case())
                    && analysis.masks.plane(*class, face.as_ref()).is_some()
            })
            .collect();
        if classes.is_empty() {
            return Ok(None);
        }

        let len = region_len(region)?;
        let mut combined = vec![0u8; len];
        for class in classes {
            let (_, plane) = analysis
                .mask_at(class, face.as_ref(), region, self.cancel)
                .map_err(|e| MaskError::InvalidArg {
                    path: "/ai".into(),
                    reason: e.to_string(),
                    max: None,
                })?;
            for (dst, src) in combined.iter_mut().zip(plane) {
                *dst = (*dst).max(src);
            }
        }
        Ok(Some(combined))
    }

    fn absent_state(&self, _ai: &AiRef, _face_ref: Option<&serde_json::Value>) -> AiMaskState {
        self.absent
    }
}

fn parse_face_id(face_ref: Option<&serde_json::Value>) -> Option<FaceId> {
    let id = face_ref?["faceId"].as_str()?;
    u64::from_str_radix(id, 16).ok().map(FaceId)
}

/// Theo dõi trạng thái AI của các mask và tín hiệu vẽ lại từ `job://done{kind:"ai.mask"}` (DEC-068).
#[derive(Debug, Default)]
pub struct AiMaskTracker {
    states: HashMap<String, AiMaskState>,
    revision: u64,
}

impl AiMaskTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub fn state(&self, mask_id: &str) -> AiMaskState {
        self.states.get(mask_id).copied().unwrap_or(AiMaskState::Ok)
    }

    /// Ghi nhận trạng thái mới của mask. Trả `Some(state)` khi trạng thái đổi để caller phát
    /// `dev://mask-state`.
    pub fn record_state(&mut self, mask_id: &str, state: AiMaskState) -> Option<AiMaskState> {
        let prev = self.state(mask_id);
        if prev == state {
            return None;
        }
        if state.is_ready() {
            self.states.remove(mask_id);
        } else {
            self.states.insert(mask_id.to_owned(), state);
        }
        Some(state)
    }

    /// Xử lý sự kiện `job://done`. Trả `true` và tăng `revision` khi `kind == "ai.mask"` (DEC-068).
    pub fn on_job_done(&mut self, kind: &str) -> bool {
        if kind != AI_MASK_JOB_KIND {
            return false;
        }
        self.revision = self.revision.saturating_add(1);
        true
    }

    /// Như [`Self::on_job_done`], nhưng chỉ yêu cầu vẽ lại nếu danh sách mask hiện có ít nhất một
    /// mask đang bật chứa thành phần `ai`.
    pub fn on_job_done_for_masks(&mut self, kind: &str, masks: &[Mask]) -> bool {
        if kind != AI_MASK_JOB_KIND {
            return false;
        }
        if !masks.iter().any(|m| m.enabled && mask_uses_ai(m)) {
            return false;
        }
        self.revision = self.revision.saturating_add(1);
        true
    }
}
