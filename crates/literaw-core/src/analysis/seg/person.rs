//! SPEC-M05 T-M05-02 — hợp nhất lượt toàn ảnh và ROI thân của Selfie Segmenter.
#![forbid(unsafe_code)]

use std::{collections::BTreeMap, sync::Arc};

use literaw_ai::{
    face::{AnalysisSource, AnalysisSpace, Face, FaceSet, RectN, Roi},
    parsing::{
        Capability, MaskClass, MaskPlane, MaskSet, MaskSource, ParseError, PersonSegmenter,
        RoiWarpInput, SEGMENTER_INPUT_SIZE, SelfieSegmenter, fuse_probs_streaming_planar,
        mask_dimensions,
    },
    registry::ModelRegistry,
    runtime::{AiError, Precision},
    service::{InferenceService, Priority},
};
use tokio_util::sync::CancellationToken;

use crate::{
    analysis::parsing::{
        alpha_to_u8, faceset_hash, global_to_analysis, plane_confidence, scene_quality_factor,
    },
    graph::ANALYSIS_LONG_EDGE,
};

const INPUT_SIZE: u32 = SEGMENTER_INPUT_SIZE;
const MAX_BODY_ROIS: usize = 6;
const MASK_LONG_EDGE: u32 = 4096;
const GLOBAL_WEIGHT: f32 = 0.25;

/// Chạy Selfie Segmenter qua registry và dịch vụ suy luận M02 dùng chung.
///
/// # Errors
/// Trả lỗi gate/model của M02, lỗi nguồn ảnh hoặc lỗi hủy.
pub fn segment_person_from_registry(
    source: &dyn AnalysisSource,
    faces: Option<&FaceSet>,
    registry: &ModelRegistry,
    service: Arc<InferenceService>,
    priority: Priority,
    cancel: &CancellationToken,
) -> Result<MaskSet, ParseError> {
    check_cancel(cancel)?;
    let model = registry.resolve(SelfieSegmenter::MODEL_ID, Precision::Fp32)?;
    let segmenter = SelfieSegmenter::new(service, &model.entry, priority)?;
    segment_person(source, faces, &segmenter, &model.entry.version, cancel)
}

/// Tạo một plane Person toàn cục trong khung O bằng Segmenter đã được cấp cho tác vụ.
/// Lượt toàn ảnh được stretch về 256² bởi adapter; mặt có hình học hợp lệ cấp tối đa sáu ROI thân.
///
/// # Errors
/// Trả lỗi nguồn ảnh, suy luận hoặc hủy.
pub fn segment_person(
    source: &dyn AnalysisSource,
    faces: Option<&FaceSet>,
    segmenter: &dyn PersonSegmenter,
    model_version: &str,
    cancel: &CancellationToken,
) -> Result<MaskSet, ParseError> {
    check_cancel(cancel)?;
    let image = source.analysis_image(ANALYSIS_LONG_EDGE, cancel)?;
    let (mask_w, mask_h) = mask_dimensions(&image.space, MASK_LONG_EDGE);
    if mask_w == 0 || mask_h == 0 {
        return Err(AiError::Runtime("invalid person mask dimensions".into()).into());
    }
    let global = infer_binary_probs(segmenter, &image.rgb8, image.w, image.h, cancel)?;

    let mut rois: Vec<_> = faces
        .into_iter()
        .flat_map(|set| &set.faces)
        .filter_map(|face| body_roi(face, &image.space))
        .collect();
    // Sắp xếp ổn định giữ thứ tự M03 khi diện tích bằng nhau.
    rois.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    rois.truncate(MAX_BODY_ROIS);

    let mut passes = Vec::with_capacity(rois.len());
    for (_, roi) in rois {
        check_cancel(cancel)?;
        let affine = roi.crop_to_analysis(INPUT_SIZE, &image.space);
        let rgb8 = source.sample_affine(&affine, INPUT_SIZE, INPUT_SIZE, cancel)?;
        let probs = infer_binary_probs(segmenter, &rgb8, INPUT_SIZE, INPUT_SIZE, cancel)?;
        passes.push((affine, probs));
    }
    let warp_inputs: Vec<_> = passes
        .iter()
        .map(|(affine, probs)| RoiWarpInput {
            probs,
            size: INPUT_SIZE,
            crop_to_analysis: *affine,
        })
        .collect();
    let probabilities = fuse_probs_streaming_planar(
        &global,
        INPUT_SIZE,
        INPUT_SIZE,
        &warp_inputs,
        mask_w,
        mask_h,
        GLOBAL_WEIGHT,
        2,
        cancel,
    )?;
    let person = &probabilities[1];
    let data: Arc<[u8]> = person.iter().copied().map(alpha_to_u8).collect();
    // Với alpha >= 0.5, xác suất người cũng là xác suất lớn nhất trong hai lớp.
    let confidence = plane_confidence(&data, Some(person), faces.map_or(1.0, scene_quality_factor));
    let plane = MaskPlane::new(
        mask_w,
        mask_h,
        global_to_analysis(mask_w, mask_h),
        data,
        confidence,
        MaskSource::Segmenter,
    );
    check_cancel(cancel)?;
    Ok(MaskSet {
        capability: Capability::Reduced,
        faceset_hash: faces.map_or([0; 32], faceset_hash),
        mask_w,
        mask_h,
        global: BTreeMap::from([(MaskClass::Person, plane)]),
        faces: Vec::new(),
        face_owner: None,
        models: vec![format!("{}@{model_version}", segmenter.model_id())],
        impl_version: 1,
    })
}

#[allow(clippy::cast_precision_loss)] // kích thước ảnh gốc trong khung O
fn body_roi(face: &Face, space: &AnalysisSpace) -> Option<(f32, Roi)> {
    let RectN { x, y, w, h } = face.bbox;
    let area = w * h;
    let face_h = face.face_h_px;
    let angle = -face.pose.roll_deg.to_radians();
    if ![x, y, area, face_h, angle].into_iter().all(f32::is_finite)
        || w <= 0.0
        || h <= 0.0
        || face_h <= 0.0
    {
        return None;
    }

    let width = space.width_px_full as f32;
    let height = space.height_px_full as f32;
    let (sin, cos) = angle.sin_cos();
    let extent_scale = sin.abs() + cos.abs();
    // Kẹp hộp bao của hình vuông xoay. Giữ nguyên cạnh 8·face_h nếu có thể tịnh tiến vừa khung.
    let short_edge = width.min(height);
    let side = (8.0 * face_h).min(short_edge / extent_scale);
    let extent = (0.5 * side * extent_scale).min(0.5 * short_edge);
    let shift = 2.5 * face_h;
    let cx = (x + 0.5 * w) * width - shift * sin;
    let cy = (y + 0.5 * h) * height + shift * cos;
    let center = [
        cx.clamp(extent, width - extent),
        cy.clamp(extent, height - extent),
    ];
    Some((
        area,
        Roi {
            center,
            side,
            angle,
        },
    ))
}

fn infer_binary_probs(
    segmenter: &dyn PersonSegmenter,
    rgb8: &[u8],
    w: u32,
    h: u32,
    cancel: &CancellationToken,
) -> Result<Vec<f32>, ParseError> {
    check_cancel(cancel)?;
    let person = segmenter.infer(rgb8, w, h, cancel)?;
    if person.len() != (INPUT_SIZE * INPUT_SIZE) as usize {
        return Err(AiError::Runtime("invalid person probability dimensions".into()).into());
    }
    // M04 chuẩn hóa tổng kênh sau hợp nhất, nên phải cung cấp cả nền và người.
    Ok(person.into_iter().flat_map(|p| [1.0 - p, p]).collect())
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), ParseError> {
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    Ok(())
}
