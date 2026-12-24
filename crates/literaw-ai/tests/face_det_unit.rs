// TC-UNIT-FACE-002: anchors SSD, decode BlazeFace short-range, weighted NMS (SPEC-M03 plan §2.3).
use literaw_ai::face::{
    Detection, Keypoints6, PointN, RectN, decode_blazeface, ssd_anchors_short_range, weighted_nms,
};
use proptest::prelude::*;

/// 896 × (cx, cy) f32 LE, sinh theo `SsdAnchorsCalculator::GenerateAnchors` + tham số
/// `face_detection_short_range.pbtxt` (MediaPipe 79bd85e), trùng `anchors()` của
/// `spikes/ai-bench/scripts/parity.py` (F03).
const REFERENCE: &[u8] = include_bytes!("../../../testdata/face/anchors_128.bin");

const EPS: f32 = 1e-6;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

/// Mọi keypoint nằm ở góc trên-trái hộp, đủ để kiểm chúng được gộp cùng trọng số với hộp.
fn det(score: f32, x: f32, y: f32, w: f32, h: f32) -> Detection {
    Detection {
        bbox: RectN { x, y, w, h },
        score,
        keypoints: Keypoints6([PointN { x, y }; 6]),
    }
}

fn decode_one(reg: &[f32; 16], logit: f32, thr: f32) -> Option<Detection> {
    let anchor = PointN { x: 0.5, y: 0.25 };
    let mut out = decode_blazeface(reg, &[logit], &[anchor], 128, thr);
    assert!(out.len() <= 1);
    out.pop()
}

// TC-UNIT-FACE-002
#[test]
fn anchors_match_reference() {
    let anchors = ssd_anchors_short_range();
    assert_eq!(anchors.len(), 896);
    assert_eq!(REFERENCE.len(), 896 * 8);
    for (i, (a, r)) in anchors.iter().zip(REFERENCE.chunks_exact(8)).enumerate() {
        let x = f32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        let y = f32::from_le_bytes([r[4], r[5], r[6], r[7]]);
        assert!(close(a.x, x) && close(a.y, y), "anchor {i}");
    }
}

// TC-UNIT-FACE-002
#[test]
fn decode_box_and_keypoints_relative_to_anchor() {
    let mut reg = [0.0; 16];
    // Tâm lệch (+12,8; −6,4) px, hộp 25,6 × 12,8 px trên đầu vào 128.
    reg[..4].copy_from_slice(&[12.8, -6.4, 25.6, 12.8]);
    for k in 0..6_u8 {
        let i = 4 + 2 * usize::from(k);
        reg[i] = 1.28 * f32::from(k);
        reg[i + 1] = -1.28 * f32::from(k);
    }
    let d = decode_one(&reg, 0.0, 0.5).expect("sigmoid(0) = 0,5 vẫn đạt ngưỡng 0,5");
    assert!(close(d.score, 0.5));
    assert!(close(d.bbox.x, 0.5) && close(d.bbox.y, 0.15));
    assert!(close(d.bbox.w, 0.2) && close(d.bbox.h, 0.1));
    for (k, p) in (0..6_u8).zip(d.keypoints.0) {
        let off = 0.01 * f32::from(k);
        assert!(close(p.x, 0.5 + off) && close(p.y, 0.25 - off), "kp {k}");
    }
}

// TC-UNIT-FACE-002
#[test]
fn decode_score_clamp_and_rejects() {
    let mut reg = [0.0; 16];
    reg[2] = 12.8;
    reg[3] = 12.8;
    for (logit, want) in [
        (1e30, Some(1.0)),
        (f32::INFINITY, Some(1.0)),
        (2.0, Some(0.880_797)),
        (-0.01, None),
        (-1e30, None),
        (f32::NAN, None),
    ] {
        let got = decode_one(&reg, logit, 0.5).map(|d| d.score);
        assert_eq!(got.is_some(), want.is_some(), "logit {logit}");
        assert!(got.zip(want).is_none_or(|(g, w)| close(g, w)));
    }
    for (i, bad) in [(2, -1.0), (3, -1.0), (0, f32::NAN), (9, f32::INFINITY)] {
        let mut r = reg;
        r[i] = bad;
        assert!(decode_one(&r, 5.0, 0.5).is_none(), "reg[{i}] = {bad}");
    }
}

// TC-UNIT-FACE-002
#[test]
fn decode_pairs_each_row_with_its_anchor() {
    let anchors = ssd_anchors_short_range();
    let mut reg = vec![0.0; 896 * 16];
    let mut scores = vec![-10.0; 896];
    for i in [3, 700] {
        reg[i * 16 + 2] = 12.8;
        reg[i * 16 + 3] = 12.8;
        scores[i] = 10.0;
    }
    let out = decode_blazeface(&reg, &scores, &anchors, 128, 0.5);
    assert_eq!(out.len(), 2);
    for (d, i) in out.iter().zip([3, 700]) {
        assert_eq!(d.keypoints.0[0], anchors[i]);
    }
}

// TC-UNIT-FACE-002
#[test]
fn nms_averages_cluster_by_score() {
    // IoU(a, b) = 0,18 / 0,22 ≈ 0,82; c đứng riêng.
    let a = det(0.9, 0.10, 0.10, 0.20, 1.0);
    let b = det(0.6, 0.12, 0.10, 0.20, 1.0);
    let c = det(0.7, 0.70, 0.10, 0.20, 1.0);
    let out = weighted_nms(vec![b, c, a], 0.3);
    assert_eq!(out.len(), 2);
    let x = (0.9 * 0.10 + 0.6 * 0.12) / 1.5;
    assert!(close(out[0].score, 0.9));
    assert!(close(out[0].bbox.x, x) && close(out[0].bbox.w, 0.2));
    assert!(out[0].keypoints.0.iter().all(|p| close(p.x, x)));
    assert!(out[1] == c, "hộp đứng riêng giữ nguyên từng bit");
}

// TC-UNIT-FACE-002
#[test]
fn nms_clusters_against_strongest_box_only() {
    // Chuỗi a–b–c: b chồng cả hai, a và c chồng nhau 0,2 / 1,8 ≈ 0,11 < 0,3.
    let a = det(0.9, 0.0, 0.0, 1.0, 1.0);
    let b = det(0.8, 0.4, 0.0, 1.0, 1.0);
    let c = det(0.7, 0.8, 0.0, 1.0, 1.0);
    let out = weighted_nms(vec![a, b, c], 0.3);
    assert_eq!(out.len(), 2);
    assert!(out[1] == c);
    // Dưới ngưỡng thì không gộp: IoU(a, b) = 0,6 / 1,4 ≈ 0,43.
    assert_eq!(weighted_nms(vec![a, b, c], 0.5).len(), 3);
}

// TC-UNIT-FACE-002
#[test]
fn nms_edge_cases() {
    assert!(weighted_nms(Vec::new(), 0.3).is_empty());
    // Hộp diện tích 0 không tự chồng chính nó nhưng vẫn phải được lấy ra và không chặn hộp sau.
    let flat = det(0.9, 0.5, 0.5, 0.0, 0.0);
    let ok = det(0.8, 0.1, 0.1, 0.2, 0.2);
    assert!(weighted_nms(vec![flat, ok], 0.3) == vec![flat, ok]);
    // Đồng điểm: thứ tự đầu vào quyết định.
    let (p, q) = (det(0.8, 0.1, 0.1, 0.2, 0.2), det(0.8, 0.6, 0.6, 0.2, 0.2));
    assert!(weighted_nms(vec![p, q], 0.3) == vec![p, q]);
    assert!(weighted_nms(vec![q, p], 0.3) == vec![q, p]);
    // Tổng trọng số 0 không sinh NaN.
    let zero = det(0.0, 0.1, 0.1, 0.2, 0.2);
    assert!(weighted_nms(vec![zero, zero], 0.3) == vec![zero]);
}

proptest! {
    // TC-UNIT-FACE-002: không tăng số hộp; score ra lấy từ đầu vào, giảm dần; chạy lại trùng bit.
    #[test]
    fn nms_invariants(
        raw in prop::collection::vec(
            (0.01_f32..1.0, 0.0_f32..1.0, 0.0_f32..1.0, 0.01_f32..0.5, 0.01_f32..0.5), 0..40),
        iou in 0.05_f32..0.95,
    ) {
        let dets: Vec<_> = raw.iter().map(|&(s, x, y, w, h)| det(s, x, y, w, h)).collect();
        let out = weighted_nms(dets.clone(), iou);
        prop_assert!(out.len() <= dets.len());
        prop_assert_eq!(out.is_empty(), dets.is_empty());
        prop_assert!(out.iter().all(|o| dets.iter().any(|d| d.score.to_bits() == o.score.to_bits())));
        prop_assert!(out.windows(2).all(|p| p[0].score >= p[1].score));
        prop_assert!(weighted_nms(dets, iou) == out);
    }

    // TC-UNIT-FACE-002: cụm tách rời → đúng một hộp mỗi cụm, score = max, hộp nằm trong bao của cụm.
    #[test]
    fn nms_one_box_per_cluster_with_max_score(
        clusters in prop::collection::vec(
            prop::collection::vec((0.5_f32..1.0, 0.0_f32..0.1, 0.0_f32..0.1), 1..6), 1..8),
    ) {
        let mut dets = Vec::new();
        for (i, c) in (0_u8..).zip(&clusters) {
            let ox = 10.0 * f32::from(i);
            dets.extend(c.iter().map(|&(s, dx, dy)| det(s, ox + dx, dy, 1.0, 1.0)));
        }
        let out = weighted_nms(dets, 0.3);
        prop_assert_eq!(out.len(), clusters.len());
        for (i, c) in (0_u8..).zip(&clusters) {
            let ox = 10.0 * f32::from(i);
            let max = c.iter().map(|m| m.0).fold(0.0, f32::max);
            let hit = out.iter().find(|o| (o.bbox.x - ox).abs() < 1.0);
            let ok = hit.is_some_and(|o| {
                o.score.to_bits() == max.to_bits()
                    && (-1e-4..=0.1001).contains(&(o.bbox.x - ox))
                    && (o.bbox.w - 1.0).abs() < 1e-4
            });
            prop_assert!(ok);
        }
    }
}
