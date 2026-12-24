//! Weighted NMS kiểu MediaPipe `WEIGHTED` (SPEC-M03 plan §2.3).
#![forbid(unsafe_code)]

use super::{Detection, Keypoints6, PointN, RectN};

fn iou(a: &RectN, b: &RectN) -> f32 {
    let iw = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let ih = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if iw <= 0.0 || ih <= 0.0 {
        return 0.0;
    }
    let inter = iw * ih;
    inter / (a.w * a.h + b.w * b.h - inter)
}

/// Trung bình hộp + keypoint theo trọng số score; score giữ của `seed` (lớn nhất cụm).
fn merge(seed: Detection, others: &[Detection]) -> Detection {
    // Hộp đứng riêng giữ nguyên từng bit; score 0 (logit ≤ −89) sẽ chia cho 0.
    if others.is_empty() || seed.score <= 0.0 {
        return seed;
    }
    let all = || std::iter::once(&seed).chain(others);
    let total: f32 = all().map(|d| d.score).sum();
    let mean =
        |get: &dyn Fn(&Detection) -> f32| all().map(|d| d.score * get(d)).sum::<f32>() / total;
    Detection {
        bbox: RectN {
            x: mean(&|d| d.bbox.x),
            y: mean(&|d| d.bbox.y),
            w: mean(&|d| d.bbox.w),
            h: mean(&|d| d.bbox.h),
        },
        score: seed.score,
        keypoints: Keypoints6(std::array::from_fn(|k| PointN {
            x: mean(&|d| d.keypoints.0[k].x),
            y: mean(&|d| d.keypoints.0[k].y),
        })),
    }
}

/// Gộp mỗi cụm `IoU >= iou_thr` so với hộp mạnh nhất còn lại. Kết quả giảm dần theo score; đồng
/// điểm thì theo thứ tự đầu vào (sort ổn định), nên cùng đầu vào luôn cho cùng kết quả từng bit.
#[must_use]
pub fn weighted_nms(mut dets: Vec<Detection>, iou_thr: f32) -> Vec<Detection> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out = Vec::new();
    while !dets.is_empty() {
        let seed = dets.remove(0);
        let (cluster, rest): (Vec<_>, Vec<_>) = dets
            .into_iter()
            .partition(|d| iou(&seed.bbox, &d.bbox) >= iou_thr);
        out.push(merge(seed, &cluster));
        dets = rest;
    }
    out
}
