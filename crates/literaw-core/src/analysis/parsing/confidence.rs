//! Điểm tin cậy mỗi plane mask và hệ số phạt cờ chất lượng M03 (SPEC-M04 REQ-M04-08, plan §2.8).
#![forbid(unsafe_code)]

use literaw_ai::face::{Face, FaceQuality, FaceSet};

/// Hệ số phạt cho từng cờ chất lượng mức trung bình (`occluded_partial | cut_by_frame | low_light`).
pub const QUALITY_PENALTY_DEGRADED: f32 = 0.7;
/// Hệ số phạt cho khuôn mặt nghiêng (`profile`) hoặc quá nhỏ (`too_small`).
pub const QUALITY_PENALTY_PROFILE: f32 = 0.5;

/// Ngưỡng R8 tương ứng `α ≥ 0,05` (vùng hỗ trợ giãn của mask mềm làm mẫu số cho `u`).
const SUPPORT_MIN_U8: u8 = 13;
/// Biên dưới/trên R8 tương ứng `0,3 < α < 0,7` (biên bất định, plan §2.8).
const UNCERTAIN_LO_U8: u8 = 77;
const UNCERTAIN_HI_U8: u8 = 178;
/// Ngưỡng R8 tương ứng `α ≥ 0,5`.
const INTERIOR_MIN_U8: u8 = 128;

/// Hệ số chất lượng `q_face ∈ (0, 1]` từ các cờ [`FaceQuality`] của M03 (plan §2.8):
/// - sạch: `1.0`
/// - đơn cờ `occluded_partial` / `cut_by_frame` / `low_light`: `0.7`
/// - đơn cờ `profile`: `0.5`
/// - nhiều cờ đồng thời: tích các hệ số phạt (giảm đơn điệu theo số cờ).
#[must_use]
pub fn face_quality_factor(quality: &FaceQuality) -> f32 {
    let mut factor = 1.0f32;
    if quality.profile {
        factor *= QUALITY_PENALTY_PROFILE;
    }
    if quality.occluded_partial {
        factor *= QUALITY_PENALTY_DEGRADED;
    }
    if quality.cut_by_frame {
        factor *= QUALITY_PENALTY_DEGRADED;
    }
    if quality.low_light {
        factor *= QUALITY_PENALTY_DEGRADED;
    }
    if quality.too_small {
        factor *= QUALITY_PENALTY_PROFILE;
    }
    factor.clamp(0.0, 1.0)
}

/// Độ tin cậy plane polygon theo khuôn mặt: `conf = presence_M03 · q_face` (plan §2.8).
#[must_use]
pub fn polygon_confidence(face: &Face) -> f32 {
    let raw = face.presence.unwrap_or(face.score);
    let presence = if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    };
    (presence * face_quality_factor(&face.quality)).clamp(0.0, 1.0)
}

/// Hệ số chất lượng tổng hợp theo diện tích khuôn mặt cho plane `face_skin` toàn cục.
/// Với 1 mặt trả đúng `face_quality_factor(&face.quality)`; ảnh không mặt trả `1.0`.
#[must_use]
pub fn aggregate_face_quality(faces: &FaceSet) -> f32 {
    if faces.faces.is_empty() {
        return 1.0;
    }
    let mut weighted_sum = 0.0f64;
    let mut total_area = 0.0f64;
    for face in &faces.faces {
        let area = f64::from((face.bbox.w * face.bbox.h).max(1e-6));
        weighted_sum += area * f64::from(face_quality_factor(&face.quality));
        total_area += area;
    }
    #[allow(clippy::cast_possible_truncation)] // tỉ số trong [0, 1] → f32
    let q = (weighted_sum / total_area).clamp(0.0, 1.0) as f32;
    q
}

/// Hệ số chất lượng mức toàn cảnh (phạt khi ánh sáng toàn khung rất yếu theo cờ `low_light` M03).
#[must_use]
pub fn scene_quality_factor(faces: &FaceSet) -> f32 {
    if !faces.faces.is_empty() && faces.faces.iter().all(|f| f.quality.low_light) {
        QUALITY_PENALTY_DEGRADED
    } else {
        1.0
    }
}

/// Tính điểm tin cậy plane mask theo plan §2.8 & `contracts/parsing_types.rs`:
/// `conf = mean_{α ≥ 0,5}(max_c P[c]) · (1 − u) · q_face`,
/// trong đó `u` là tỉ lệ pixel có `0,3 < α < 0,7` trong vùng hỗ trợ giãn (`α ≥ 0,05`).
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // số pixel < 2^53; kết quả ∈ [0, 1]
pub fn plane_confidence(alpha: &[u8], maxprob: Option<&[f32]>, face_quality_factor: f32) -> f32 {
    if alpha.is_empty() || !face_quality_factor.is_finite() {
        return 0.0;
    }
    let q = f64::from(face_quality_factor.clamp(0.0, 1.0));
    if q <= 0.0 {
        return 0.0;
    }

    let valid_maxprob = maxprob.filter(|mp| mp.len() == alpha.len());
    let mut support_count = 0usize;
    let mut uncertain_count = 0usize;
    let mut interior_count = 0usize;
    let mut prob_sum = 0.0f64;

    for (i, &v) in alpha.iter().enumerate() {
        if v >= SUPPORT_MIN_U8 {
            support_count += 1;
            if (UNCERTAIN_LO_U8..=UNCERTAIN_HI_U8).contains(&v) {
                uncertain_count += 1;
            }
        }
        if v >= INTERIOR_MIN_U8 {
            interior_count += 1;
            if let Some(mp) = valid_maxprob {
                let p = mp[i];
                if p.is_finite() {
                    prob_sum += f64::from(p.clamp(0.0, 1.0));
                }
            }
        }
    }

    if support_count == 0 || interior_count == 0 {
        return 0.0;
    }
    let mean_maxprob = if valid_maxprob.is_some() {
        prob_sum / interior_count as f64
    } else {
        1.0
    };
    let u = uncertain_count as f64 / support_count as f64;
    (mean_maxprob * (1.0 - u) * q).clamp(0.0, 1.0) as f32
}
