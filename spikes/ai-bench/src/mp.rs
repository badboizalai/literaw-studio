//! MediaPipe pre/post-processing written once for every backend (clean-room from the public
//! MediaPipe graph/model-card parameters; see contracts/inference-backend.md section 3).
use image::{RgbImage, imageops, imageops::FilterType};

pub const DET_SIZE: usize = 128;
pub const LM_SIZE: usize = 256;
pub const SEL_SIZE: usize = 256;
pub const NUM_ANCHORS: usize = 896;
pub const NUM_LANDMARKS: usize = 478;

#[must_use]
pub fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x.clamp(-100.0, 100.0)).exp())
}

/// SSD anchors of the BlazeFace short-range detector: strides [8,16,16,16], 2 anchors/cell for the first layer and
/// 6 for the merged stride-16 layers, fixed anchor size (w = h = 1), centres at (cell + 0.5) / grid.
#[must_use]
pub fn anchors() -> Vec<[f32; 2]> {
    let mut a = Vec::with_capacity(NUM_ANCHORS);
    for (stride, per_cell) in [(8_usize, 2_usize), (16, 6)] {
        let n = DET_SIZE / stride;
        for y in 0..n {
            for x in 0..n {
                for _ in 0..per_cell {
                    a.push([(x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32]);
                }
            }
        }
    }
    a
}

/// Letterbox geometry in normalised model-input units.
#[derive(Debug, Clone, Copy)]
pub struct Letterbox {
    pub ox: f32,
    pub oy: f32,
    pub lw: f32,
    pub lh: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Norm {
    pub mean: f32,
    pub scale: f32,
}
/// Detector input range [-1, 1].
pub const NORM_DET: Norm = Norm {
    mean: 127.5,
    scale: 127.5,
};
/// Landmark / selfie input range [0, 1].
pub const NORM_UNIT: Norm = Norm {
    mean: 0.0,
    scale: 255.0,
};

/// Aspect-preserving resize into a black `size`x`size` canvas, returned as NHWC f32.
pub fn letterbox(img: &RgbImage, size: usize, norm: Norm) -> (Vec<f32>, Letterbox) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let s = size as f32 / w.max(h);
    let (nw, nh) = (
        (w * s).round().max(1.0) as u32,
        (h * s).round().max(1.0) as u32,
    );
    let resized = imageops::resize(img, nw, nh, FilterType::Triangle);
    let (ox, oy) = ((size as u32 - nw) / 2, (size as u32 - nh) / 2);
    let mut out = vec![(0.0 - norm.mean) / norm.scale; size * size * 3];
    for y in 0..nh {
        for x in 0..nw {
            let p = resized.get_pixel(x, y).0;
            let o = (((y + oy) as usize) * size + (x + ox) as usize) * 3;
            for c in 0..3 {
                out[o + c] = (f32::from(p[c]) - norm.mean) / norm.scale;
            }
        }
    }
    let sz = size as f32;
    (
        out,
        Letterbox {
            ox: ox as f32 / sz,
            oy: oy as f32 / sz,
            lw: nw as f32 / sz,
            lh: nh as f32 / sz,
        },
    )
}

/// Plain stretch resize to `size`x`size` (what the MediaPipe segmenter task does), NHWC f32 in [0,1].
pub fn stretch(img: &RgbImage, size: usize) -> Vec<f32> {
    let r = imageops::resize(img, size as u32, size as u32, FilterType::Triangle);
    r.as_raw().iter().map(|&v| f32::from(v) / 255.0).collect()
}

#[derive(Debug, Clone)]
pub struct Detection {
    pub score: f32,
    /// Normalised image coordinates (0..1).
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    /// 6 keypoints: right eye, left eye, nose, mouth, right ear, left ear.
    pub kps: [[f32; 2]; 6],
}

fn iou(a: &Detection, b: &Detection) -> f32 {
    let (ax0, ay0, ax1, ay1) = (
        a.cx - a.w / 2.0,
        a.cy - a.h / 2.0,
        a.cx + a.w / 2.0,
        a.cy + a.h / 2.0,
    );
    let (bx0, by0, bx1, by1) = (
        b.cx - b.w / 2.0,
        b.cy - b.h / 2.0,
        b.cx + b.w / 2.0,
        b.cy + b.h / 2.0,
    );
    let iw = (ax1.min(bx1) - ax0.max(bx0)).max(0.0);
    let ih = (ay1.min(by1) - ay0.max(by0)).max(0.0);
    let inter = iw * ih;
    let union = a.w * a.h + b.w * b.h - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// Greedy NMS (descending score), suppressing IoU > `thr`.
pub fn nms(mut dets: Vec<Detection>, thr: f32) -> Vec<Detection> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Detection> = Vec::new();
    for d in dets {
        if keep.iter().all(|k| iou(k, &d) <= thr) {
            keep.push(d);
        }
    }
    keep
}

/// Decode `[896,16]` regressors + `[896]` logits into detections in original-image normalised coordinates.
pub fn decode_detections(
    reg: &[f32],
    cls: &[f32],
    lb: &Letterbox,
    score_thr: f32,
) -> Vec<Detection> {
    let anc = anchors();
    let n = anc.len().min(cls.len()).min(reg.len() / 16);
    let sz = DET_SIZE as f32;
    let to_img = |x: f32, y: f32| ((x - lb.ox) / lb.lw, (y - lb.oy) / lb.lh);
    let mut out = Vec::new();
    for i in 0..n {
        let score = sigmoid(cls[i]);
        if score < score_thr {
            continue;
        }
        let r = &reg[i * 16..i * 16 + 16];
        let a = anc[i];
        let (cx, cy) = to_img(r[0] / sz + a[0], r[1] / sz + a[1]);
        let mut kps = [[0.0; 2]; 6];
        for (k, kp) in kps.iter_mut().enumerate() {
            let (x, y) = to_img(r[4 + 2 * k] / sz + a[0], r[5 + 2 * k] / sz + a[1]);
            *kp = [x, y];
        }
        out.push(Detection {
            score,
            cx,
            cy,
            w: r[2] / sz / lb.lw,
            h: r[3] / sz / lb.lh,
            kps,
        });
    }
    nms(out, 0.3)
}

/// Rotated square region of interest in image pixels.
#[derive(Debug, Clone, Copy)]
pub struct Roi {
    pub cx: f32,
    pub cy: f32,
    pub side: f32,
    pub rot: f32,
}

/// ROI for the landmark model: square, 1.5x the detection, rotated so the eye line is horizontal.
pub fn roi_from_detection(d: &Detection, img_w: f32, img_h: f32, scale: f32) -> Roi {
    let dx = (d.kps[1][0] - d.kps[0][0]) * img_w;
    let dy = (d.kps[1][1] - d.kps[0][1]) * img_h;
    let mut rot = -(-dy).atan2(dx);
    let tau = std::f32::consts::TAU;
    rot -= tau * ((rot + std::f32::consts::PI) / tau).floor();
    Roi {
        cx: d.cx * img_w,
        cy: d.cy * img_h,
        side: (d.w * img_w).max(d.h * img_h) * scale,
        rot,
    }
}

impl Roi {
    /// Crop-space (0..LM_SIZE, continuous) to image pixel coordinates.
    #[must_use]
    pub fn to_image(&self, u: f32, v: f32) -> (f32, f32) {
        let k = self.side / LM_SIZE as f32;
        let (s, c) = self.rot.sin_cos();
        let half = LM_SIZE as f32 / 2.0;
        (
            self.cx + k * (c * (u - half) - s * (v - half)),
            self.cy + k * (s * (u - half) + c * (v - half)),
        )
    }
}

/// Bilinear warp of the ROI into a `LM_SIZE`^2 NHWC f32 tensor in [0,1] (outside = black).
pub fn warp_roi(img: &RgbImage, roi: &Roi) -> Vec<f32> {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let mut out = vec![0.0_f32; LM_SIZE * LM_SIZE * 3];
    let px = |x: i32, y: i32, c: usize| -> f32 {
        if x < 0 || y < 0 || x >= w || y >= h {
            0.0
        } else {
            f32::from(img.get_pixel(x as u32, y as u32).0[c])
        }
    };
    for v in 0..LM_SIZE {
        for u in 0..LM_SIZE {
            let (sx, sy) = roi.to_image(u as f32 + 0.5, v as f32 + 0.5);
            let (fx, fy) = (sx - 0.5, sy - 0.5);
            let (x0, y0) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - x0, fy - y0);
            let (x0, y0) = (x0 as i32, y0 as i32);
            let o = (v * LM_SIZE + u) * 3;
            for c in 0..3 {
                let top = px(x0, y0, c) * (1.0 - tx) + px(x0 + 1, y0, c) * tx;
                let bot = px(x0, y0 + 1, c) * (1.0 - tx) + px(x0 + 1, y0 + 1, c) * tx;
                out[o + c] = (top * (1.0 - ty) + bot * ty) / 255.0;
            }
        }
    }
    out
}

/// Normalised mean landmark error: mean |a-b| over xy divided by the inter-ocular distance of `reference`.
/// Eye corner indices follow the 478-point mesh: 33/133 (one eye), 362/263 (other eye).
pub fn nme(a: &[f32], reference: &[f32]) -> Option<f32> {
    if a.len() < NUM_LANDMARKS * 3 || reference.len() < NUM_LANDMARKS * 3 {
        return None;
    }
    let p = |s: &[f32], i: usize| [s[i * 3], s[i * 3 + 1]];
    let mid = |s: &[f32], i: usize, j: usize| {
        let (u, v) = (p(s, i), p(s, j));
        [f32::midpoint(u[0], v[0]), f32::midpoint(u[1], v[1])]
    };
    let (e0, e1) = (mid(reference, 33, 133), mid(reference, 362, 263));
    let iod = ((e0[0] - e1[0]).powi(2) + (e0[1] - e1[1]).powi(2)).sqrt();
    if iod <= f32::EPSILON {
        return None;
    }
    let sum: f32 = (0..NUM_LANDMARKS)
        .map(|i| {
            let (u, v) = (p(a, i), p(reference, i));
            ((u[0] - v[0]).powi(2) + (u[1] - v[1]).powi(2)).sqrt()
        })
        .sum();
    Some(sum / NUM_LANDMARKS as f32 / iod)
}

/// Argmax over the channel axis of an NHWC `[n, n, classes]` tensor.
pub fn argmax_classes(t: &[f32], classes: usize) -> Vec<u8> {
    t.chunks_exact(classes)
        .map(|px| {
            let mut best = 0_usize;
            for (i, &v) in px.iter().enumerate() {
                if v > px[best] {
                    best = i;
                }
            }
            best as u8
        })
        .collect()
}

/// Per-class IoU between two label maps (1.0 when the class is absent from both).
pub fn iou_per_class(a: &[u8], b: &[u8], classes: usize) -> Vec<f32> {
    (0..classes as u8)
        .map(|c| {
            let (mut i, mut u) = (0_u32, 0_u32);
            for (x, y) in a.iter().zip(b) {
                let (xa, yb) = (*x == c, *y == c);
                i += u32::from(xa && yb);
                u += u32::from(xa || yb);
            }
            if u == 0 { 1.0 } else { i as f32 / u as f32 }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // TC-UNIT-SPKAI-001: anchor table
    #[test]
    fn anchor_table_matches_blazeface_short_range() {
        let a = anchors();
        assert_eq!(a.len(), NUM_ANCHORS);
        let eq =
            |x: [f32; 2], y: [f32; 2]| (x[0] - y[0]).abs() < 1e-6 && (x[1] - y[1]).abs() < 1e-6;
        assert!(eq(a[0], [0.5 / 16.0, 0.5 / 16.0]));
        assert!(eq(a[1], a[0])); // 2 anchors per cell on the stride-8 grid
        assert!(eq(a[2], [1.5 / 16.0, 0.5 / 16.0]));
        assert!(eq(a[512], [0.5 / 8.0, 0.5 / 8.0])); // first stride-16 anchor (6 per cell)
        assert!(eq(a[517], a[512]));
        assert!(eq(a[518], [1.5 / 8.0, 0.5 / 8.0]));
        assert!(eq(a[895], [7.5 / 8.0, 7.5 / 8.0]));
    }

    // TC-UNIT-SPKAI-001: NMS
    #[test]
    fn nms_suppresses_overlaps_keeps_best() {
        let d = |score, cx| Detection {
            score,
            cx,
            cy: 0.5,
            w: 0.2,
            h: 0.2,
            kps: [[0.0; 2]; 6],
        };
        let kept = nms(vec![d(0.7, 0.5), d(0.9, 0.52), d(0.8, 0.9)], 0.3);
        assert_eq!(kept.len(), 2);
        assert!((kept[0].score - 0.9).abs() < 1e-6 && (kept[1].score - 0.8).abs() < 1e-6);
    }

    #[test]
    fn decode_identity_anchor_box() {
        // One anchor with strong logit, zero regressors => box centred on the anchor, zero size.
        let mut reg = vec![0.0_f32; NUM_ANCHORS * 16];
        let mut cls = vec![-10.0_f32; NUM_ANCHORS];
        cls[0] = 10.0;
        reg[2] = 12.8; // w = 0.1 of the model input
        reg[3] = 12.8;
        let lb = Letterbox {
            ox: 0.0,
            oy: 0.0,
            lw: 1.0,
            lh: 1.0,
        };
        let d = decode_detections(&reg, &cls, &lb, 0.5);
        assert_eq!(d.len(), 1);
        assert!((d[0].cx - 0.5 / 16.0).abs() < 1e-6 && (d[0].w - 0.1).abs() < 1e-6);
    }

    #[test]
    fn roi_rotation_zero_for_level_eyes_and_roundtrip() {
        let mut d = Detection {
            score: 1.0,
            cx: 0.5,
            cy: 0.5,
            w: 0.2,
            h: 0.2,
            kps: [[0.0; 2]; 6],
        };
        d.kps[0] = [0.4, 0.5];
        d.kps[1] = [0.6, 0.5];
        let roi = roi_from_detection(&d, 1000.0, 1000.0, 1.5);
        assert!(roi.rot.abs() < 1e-6);
        assert!((roi.side - 300.0).abs() < 1e-3);
        let (x, y) = roi.to_image(128.0, 128.0);
        assert!((x - 500.0).abs() < 1e-3 && (y - 500.0).abs() < 1e-3);
    }

    #[test]
    fn argmax_and_iou() {
        let t = [0.1, 0.9, 0.8, 0.2, 0.3, 0.3];
        let m = argmax_classes(&t, 2);
        assert_eq!(m, vec![1, 0, 0]);
        let iou = iou_per_class(&m, &[1, 0, 1], 2);
        assert!((iou[1] - 0.5).abs() < 1e-6 && (iou[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn nme_zero_for_identical() {
        let mut l = vec![0.0_f32; NUM_LANDMARKS * 3];
        l[362 * 3] = 100.0; // separate the eyes so IOD > 0
        assert!(nme(&l, &l).is_some_and(|v| v.abs() < 1e-9));
    }
}
