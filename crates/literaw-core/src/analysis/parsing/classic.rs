//! Skin cổ điển theo mẫu landmark (Mahalanobis Oklab), YCbCr dự phòng và ghép cấp Reduced
//! (`Segmenter × classic` — SPEC-M04 REQ-M04-09, REQ-M04-10, plan §2.7).
//!
//! Không có bất kỳ ngưỡng màu cố định nào ngoài nhánh YCbCr dự phòng khi `< 200` mẫu.
#![forbid(unsafe_code)]

use std::sync::OnceLock;

use literaw_ai::{
    face::{
        LANDMARK_COUNT, Point3N, RectN,
        regions::{FACE_OVAL, SKIN_PATCH_FOREHEAD, SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT},
    },
    parsing::{
        ClassicSkinModel, LOW_CONFIDENCE_THRESHOLD, ParseError, SEGMENTER_INPUT_SIZE,
        SkinColorModel, signed_distance_polygon, smoothstep, upsample_prob_bilinear,
    },
    runtime::AiError,
};
use literaw_color::{
    oklab::{linear_srgb_from_oklab, oklab_from_linear_srgb},
    transfer::Transfer,
};

/// Số mẫu Oklab hợp lệ tối thiểu để ước lượng (μ, Σ); ít hơn → nhánh YCbCr dự phòng.
pub const MIN_SKIN_SAMPLES: usize = 200;
/// Hệ số mềm Mahalanobis mặc định (`k = 2,5`, plan §2.7).
pub const DEFAULT_MAHALANOBIS_K: f32 = 2.5;
/// Hằng ổn định đường chéo `Σ = cov(a, b) + λI` (plan §2.7).
pub const SIGMA_REG_LAMBDA: f64 = 1e-5;
/// Ngưỡng định thức `det(Σ)` đánh dấu ánh sáng màu mạnh/hỗn hợp (`neon cast → low_confidence`).
pub const DET_SIGMA_LOW_CONFIDENCE: f32 = 2.5e-7;
/// Trần độ tin cậy của nhánh YCbCr cố định (REQ-M04-10).
pub const YCBCR_MAX_CONFIDENCE: f32 = 0.5;
/// Độ tin cậy nền của nhánh Mahalanobis Oklab khi `det(Σ)` ổn định.
const CLASSIC_BASE_CONFIDENCE: f32 = 0.78;
/// Độ tin cậy khi `det(Σ)` vượt ngưỡng (`< LOW_CONFIDENCE_THRESHOLD`).
const CLASSIC_HIGH_SPREAD_CONFIDENCE: f32 = 0.45;
/// Landmark cằm (`chin` trong `NME34`, `regions.rs`).
const CHIN_IDX: usize = 152;

/// Bảng tra 256 giá trị giải mã sRGB8 → linear sRGB (f64).
#[allow(clippy::cast_possible_truncation)] // i ∈ 0..256
fn srgb_decode_lut() -> &'static [f64; 256] {
    static LUT: OnceLock<[f64; 256]> = OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|i| Transfer::Srgb.decode(f64::from(i as u8) / 255.0)))
}

/// Chuyển một pixel sRGB8 `[r, g, b]` sang Oklab `[L, a, b]`.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // Oklab f64 → f32 cho xử lý ảnh
pub fn srgb8_to_oklab(rgb: [u8; 3]) -> [f32; 3] {
    let lut = srgb_decode_lut();
    let lin = [
        lut[usize::from(rgb[0])],
        lut[usize::from(rgb[1])],
        lut[usize::from(rgb[2])],
    ];
    let lab = oklab_from_linear_srgb(lin);
    [lab[0] as f32, lab[1] as f32, lab[2] as f32]
}

/// Chuyển buffer ảnh sRGB8 xen kẽ sang danh sách pixel Oklab `[L, a, b]`.
#[must_use]
pub fn srgb8_image_to_oklab(rgb8: &[u8]) -> Vec<[f32; 3]> {
    rgb8.chunks_exact(3)
        .map(|px| srgb8_to_oklab([px[0], px[1], px[2]]))
        .collect()
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tọa độ pixel ảnh ≤ 8192
fn poly_bounds(poly: &[[f32; 2]], w: u32, h: u32) -> (u32, u32, u32, u32) {
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for &[x, y] in poly {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let x0 = (min_x.floor().max(0.0) as u32).min(w);
    let x1 = (max_x.ceil().max(0.0) as u32).min(w);
    let y0 = (min_y.floor().max(0.0) as u32).min(h);
    let y1 = (max_y.ceil().max(0.0) as u32).min(h);
    (x0, x1, y0, y1)
}

/// Lấy mẫu pixel Oklab trong `skin_sample_patches` (2 má + trán) của một khuôn mặt (plan §2.7 bước 1).
#[must_use]
#[allow(clippy::cast_precision_loss)] // kích thước ảnh < 2^24
pub fn sample_skin_patches(
    oklab: &[[f32; 3]],
    w: u32,
    h: u32,
    landmarks: &[Point3N; LANDMARK_COUNT],
) -> Vec<[f32; 3]> {
    if w == 0 || h == 0 || oklab.len() != (w as usize).saturating_mul(h as usize) {
        return Vec::new();
    }
    let wf = w as f32;
    let hf = h as f32;
    let patches: [&[u16]; 3] = [SKIN_PATCH_LEFT, SKIN_PATCH_RIGHT, SKIN_PATCH_FOREHEAD];
    let mut out = Vec::new();

    for indices in patches {
        let poly: Vec<[f32; 2]> = indices
            .iter()
            .map(|&idx| {
                let p = landmarks[usize::from(idx)];
                [p.x * wf, p.y * hf]
            })
            .collect();
        let (x0, x1, y0, y1) = poly_bounds(&poly, w, h);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                if signed_distance_polygon(&poly, [px, py]) <= 0.0 {
                    let sample = oklab[(y * w + x) as usize];
                    if sample.iter().all(|v| v.is_finite()) {
                        out.push(sample);
                    }
                }
            }
        }
    }
    out
}

/// Mô hình màu da cổ điển Mahalanobis trên Oklab `(a, b)` + khoảng `L` (plan §2.7).
#[derive(Debug, Clone, Copy)]
pub struct OklabClassicSkin {
    pub k: f32,
}

impl Default for OklabClassicSkin {
    fn default() -> Self {
        Self {
            k: DEFAULT_MAHALANOBIS_K,
        }
    }
}

/// Kiểm tra cờ `low_confidence` theo `from_fixed_ycbcr` hoặc `det(Σ) > ngưỡng` (plan §2.7 bước 6).
#[must_use]
pub fn is_low_confidence(model: &SkinColorModel) -> bool {
    if model.from_fixed_ycbcr {
        return true;
    }
    let det =
        model.sigma_ab[0][0] * model.sigma_ab[1][1] - model.sigma_ab[0][1] * model.sigma_ab[1][0];
    !det.is_finite() || det > DET_SIGMA_LOW_CONFIDENCE
}

#[allow(clippy::cast_precision_loss)] // chỉ số trong dãy mẫu
fn percentile_sorted_l(sorted: &[[f32; 3]], p: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (p.clamp(0.0, 1.0) * (sorted.len() - 1) as f32).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let i = (idx as usize).min(sorted.len() - 1);
    sorted[i][0]
}

/// Ngưỡng YCbCr cố định theo Chai & Ngan (1999) — CHỈ dùng ở nhánh dự phòng khi `< 200` mẫu.
#[inline]
#[must_use]
fn ycbcr_is_skin_rgb8(r: f32, g: f32, b: f32) -> f32 {
    let cb = 128.0 - 0.168_736 * r - 0.331_264 * g + 0.5 * b;
    let cr = 128.0 + 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    if (77.0..=127.0).contains(&cb) && (133.0..=173.0).contains(&cr) {
        1.0
    } else {
        0.0
    }
}

/// YCbCr dự phòng trên ảnh sRGB8, giới hạn nghiêm ngặt trong hộp mặt `face_bbox` (plan §2.7 bước 5).
#[must_use]
#[allow(clippy::cast_precision_loss)] // tọa độ pixel ảnh < 2^24
pub fn ycbcr_skin_prob_in_bbox(rgb8: &[u8], w: u32, h: u32, face_bbox: RectN) -> Vec<f32> {
    let len = (w as usize).saturating_mul(h as usize);
    let mut out = vec![0.0f32; len];
    if w == 0 || h == 0 || rgb8.len() != len.saturating_mul(3) {
        return out;
    }
    let wf = w as f32;
    let hf = h as f32;
    let x_min = face_bbox.x * wf;
    let x_max = (face_bbox.x + face_bbox.w) * wf;
    let y_min = face_bbox.y * hf;
    let y_max = (face_bbox.y + face_bbox.h) * hf;

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let x0 = (x_min.floor().max(0.0) as u32).min(w);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let x1 = (x_max.ceil().max(0.0) as u32).min(w);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let y0 = (y_min.floor().max(0.0) as u32).min(h);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let y1 = (y_max.ceil().max(0.0) as u32).min(h);

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        if py < y_min || py > y_max {
            continue;
        }
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            if px < x_min || px > x_max {
                continue;
            }
            let idx = (y * w + x) as usize;
            let base = idx * 3;
            out[idx] = ycbcr_is_skin_rgb8(
                f32::from(rgb8[base]),
                f32::from(rgb8[base + 1]),
                f32::from(rgb8[base + 2]),
            );
        }
    }
    out
}

impl ClassicSkinModel for OklabClassicSkin {
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn fit(&self, oklab_samples: &[[f32; 3]]) -> Option<SkinColorModel> {
        let mut valid: Vec<[f32; 3]> = oklab_samples
            .iter()
            .copied()
            .filter(|s| s.iter().all(|v| v.is_finite()))
            .collect();
        if valid.len() < MIN_SKIN_SAMPLES {
            return None;
        }

        // Bước 1: loại 10% sáng nhất (bóng dầu/specular) và 10% tối nhất theo L.
        valid.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let trim = valid.len() / 10;
        let trimmed = &valid[trim..valid.len() - trim];
        let n = trimmed.len() as f64;

        // Bước 2: μ = mean(a, b), Σ = cov(a, b) + λI (λ = 1e-5).
        let (mut sum_a, mut sum_b) = (0.0f64, 0.0f64);
        for &s in trimmed {
            sum_a += f64::from(s[1]);
            sum_b += f64::from(s[2]);
        }
        let mu_a = sum_a / n;
        let mu_b = sum_b / n;

        let (mut saa, mut sab, mut sbb) = (0.0f64, 0.0f64, 0.0f64);
        for &s in trimmed {
            let da = f64::from(s[1]) - mu_a;
            let db = f64::from(s[2]) - mu_b;
            saa += da * da;
            sab += da * db;
            sbb += db * db;
        }
        let var_a = saa / n + SIGMA_REG_LAMBDA;
        let cross_ab = sab / n;
        let var_b = sbb / n + SIGMA_REG_LAMBDA;

        let p05 = percentile_sorted_l(trimmed, 0.05);
        let p95 = percentile_sorted_l(trimmed, 0.95);
        let l_lo = (p05 - 0.08).clamp(0.0, 1.0);
        let l_hi = (p95 + 0.08).clamp(l_lo, 1.0);

        Some(SkinColorModel {
            mu_ab: [mu_a as f32, mu_b as f32],
            sigma_ab: [
                [var_a as f32, cross_ab as f32],
                [cross_ab as f32, var_b as f32],
            ],
            l_lo,
            l_hi,
            k: self.k,
            from_fixed_ycbcr: false,
        })
    }

    #[allow(clippy::cast_possible_truncation)] // xác suất [0, 1] f64 → f32
    fn prob(&self, m: &SkinColorModel, oklab: &[[f32; 3]]) -> Vec<f32> {
        if m.from_fixed_ycbcr {
            return oklab
                .iter()
                .map(|&lab| {
                    if !lab.iter().all(|v| v.is_finite()) {
                        return 0.0;
                    }
                    let Ok(lin) = linear_srgb_from_oklab(lab.map(f64::from)) else {
                        return 0.0;
                    };
                    let r = (Transfer::Srgb.encode(lin[0]).clamp(0.0, 1.0) * 255.0) as f32;
                    let g = (Transfer::Srgb.encode(lin[1]).clamp(0.0, 1.0) * 255.0) as f32;
                    let b = (Transfer::Srgb.encode(lin[2]).clamp(0.0, 1.0) * 255.0) as f32;
                    ycbcr_is_skin_rgb8(r, g, b)
                })
                .collect();
        }

        let s00 = f64::from(m.sigma_ab[0][0]).max(SIGMA_REG_LAMBDA);
        let s01 = f64::from(m.sigma_ab[0][1]);
        let s11 = f64::from(m.sigma_ab[1][1]).max(SIGMA_REG_LAMBDA);
        let det = (s00 * s11 - s01 * s01).max(1e-12);
        let inv00 = s11 / det;
        let inv01 = -s01 / det;
        let inv11 = s00 / det;

        let k = f64::from(m.k.max(1e-3));
        let inv_2k2 = 0.5 / (k * k);
        let mu_a = f64::from(m.mu_ab[0]);
        let mu_b = f64::from(m.mu_ab[1]);

        oklab
            .iter()
            .map(|&[l, a, b]| {
                if !l.is_finite() || !a.is_finite() || !b.is_finite() {
                    return 0.0;
                }
                let da = f64::from(a) - mu_a;
                let db = f64::from(b) - mu_b;
                let d2 = (da * da * inv00 + 2.0 * da * db * inv01 + db * db * inv11).max(0.0);
                let p_color = (-d2 * inv_2k2).exp() as f32;
                let p_l = smoothstep(m.l_lo - 0.05, m.l_lo, l)
                    * (1.0 - smoothstep(m.l_hi, m.l_hi + 0.05, l));
                (p_color * p_l).clamp(0.0, 1.0)
            })
            .collect()
    }
}

/// Giới hạn không gian cho skin cổ điển: `face_oval ⊕ 0,1·face_w` ∪ vùng `neck` hình học
/// (cằm → cằm + `0,6·face_h`, rộng `1,1·face_w`, plan §2.7 bước 4 & Q10).
#[must_use]
#[allow(clippy::cast_precision_loss)] // kích thước ảnh < 2^24
pub fn spatial_face_neck_mask(landmarks: &[Point3N; LANDMARK_COUNT], w: u32, h: u32) -> Vec<f32> {
    let len = (w as usize).saturating_mul(h as usize);
    let mut mask = vec![0.0f32; len];
    if w == 0 || h == 0 {
        return mask;
    }
    let wf = w as f32;
    let hf = h as f32;

    let oval: Vec<[f32; 2]> = FACE_OVAL
        .iter()
        .map(|&i| {
            let p = landmarks[usize::from(i)];
            [p.x * wf, p.y * hf]
        })
        .collect();
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for &[x, y] in &oval {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let face_w = (max_x - min_x).max(1.0);
    let face_h = (max_y - min_y).max(1.0);
    let dilate = 0.10 * face_w;
    let feather = (0.02 * face_w).max(1.0);

    let chin = landmarks[CHIN_IDX];
    let chin_x = chin.x * wf;
    let chin_y = chin.y * hf;
    let neck_half_w = 0.55 * face_w;
    let neck_left = chin_x - neck_half_w;
    let neck_right = chin_x + neck_half_w;
    let neck_top = chin_y;
    let neck_bottom = chin_y + 0.60 * face_h;

    let x_lo = (min_x - dilate - feather).min(neck_left - feather);
    let x_hi = (max_x + dilate + feather).max(neck_right + feather);
    let y_lo = min_y - dilate - feather;
    let y_hi = (max_y + dilate + feather).max(neck_bottom + feather);

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let x0 = (x_lo.floor().max(0.0) as u32).min(w);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let x1 = (x_hi.ceil().max(0.0) as u32).min(w);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let y0 = (y_lo.floor().max(0.0) as u32).min(h);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let y1 = (y_hi.ceil().max(0.0) as u32).min(h);

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let sd_oval = signed_distance_polygon(&oval, [px, py]);
            let a_oval = smoothstep(dilate + feather, dilate - feather, sd_oval);

            // Khoảng cách có dấu tới hình chữ nhật cổ
            let dx = (px - neck_right).max(neck_left - px);
            let dy = (py - neck_bottom).max(neck_top - py);
            let sd_neck = if dx > 0.0 && dy > 0.0 {
                dx.hypot(dy)
            } else {
                dx.max(dy)
            };
            let a_neck = smoothstep(feather, -feather, sd_neck);
            mask[(y * w + x) as usize] = a_oval.max(a_neck);
        }
    }
    mask
}

/// Kết quả ước lượng skin cổ điển (cố ý không có `Debug` — REQ-M04-18).
#[derive(Clone)]
pub struct ClassicSkinEstimate {
    pub prob: Vec<f32>,
    pub model: SkinColorModel,
    pub confidence: f32,
    pub low_confidence: bool,
}

/// Ước lượng xác suất da cổ điển: ưu tiên Mahalanobis Oklab theo mẫu landmark; tự động rơi về
/// YCbCr cố định (`confidence ≤ 0,5`) chỉ khi `< 200` mẫu hợp lệ (REQ-M04-10, plan §2.7).
#[must_use]
pub fn estimate_classic_skin(
    rgb8: &[u8],
    oklab: &[[f32; 3]],
    w: u32,
    h: u32,
    oklab_samples: &[[f32; 3]],
    face_bbox: RectN,
    landmarks: Option<&[Point3N; LANDMARK_COUNT]>,
) -> ClassicSkinEstimate {
    let classic = OklabClassicSkin::default();
    if let Some(model) = classic.fit(oklab_samples) {
        let mut prob = classic.prob(&model, oklab);
        if let Some(lm) = landmarks {
            let spatial = spatial_face_neck_mask(lm, w, h);
            for (p, s) in prob.iter_mut().zip(spatial.iter()) {
                *p = (*p * *s).clamp(0.0, 1.0);
            }
        }
        let low = is_low_confidence(&model);
        let confidence = if low {
            CLASSIC_HIGH_SPREAD_CONFIDENCE
        } else {
            CLASSIC_BASE_CONFIDENCE
        };
        return ClassicSkinEstimate {
            prob,
            model,
            confidence,
            low_confidence: low || confidence < LOW_CONFIDENCE_THRESHOLD,
        };
    }

    // Nhánh YCbCr dự phòng khi không lấy đủ 200 mẫu (REQ-M04-10).
    let prob = ycbcr_skin_prob_in_bbox(rgb8, w, h, face_bbox);
    let model = SkinColorModel {
        mu_ab: [0.0, 0.0],
        sigma_ab: [[1.0, 0.0], [0.0, 1.0]],
        l_lo: 0.0,
        l_hi: 1.0,
        k: DEFAULT_MAHALANOBIS_K,
        from_fixed_ycbcr: true,
    };
    ClassicSkinEstimate {
        prob,
        model,
        confidence: YCBCR_MAX_CONFIDENCE,
        low_confidence: true,
    }
}

/// Đầu ra ghép cấp Reduced: `person` (từ Segmenter) và `skin = person × classic` dùng cho
/// `face_skin` / `body_skin` trước bước joint bilateral (plan §2.2 & §2.5).
/// Cố ý không có `Debug` (REQ-M04-18).
#[derive(Clone)]
pub struct ReducedSkinOutput {
    pub person: Vec<f32>,
    pub skin: Vec<f32>,
}

/// Ghép xác suất Segmenter 256² với bản đồ skin cổ điển ở độ phân giải mask `(w × h)`:
/// `skin = upsample(person_256) × classic_skin`.
///
/// # Errors
/// [`ParseError::Ai`] khi độ dài `person_prob_256` khác `256²` hoặc `classic_skin` khác `w * h`.
pub fn reduced_skin_probs(
    person_prob_256: &[f32],
    classic_skin: &[f32],
    w: u32,
    h: u32,
) -> Result<ReducedSkinOutput, ParseError> {
    let seg_len = (SEGMENTER_INPUT_SIZE as usize) * (SEGMENTER_INPUT_SIZE as usize);
    let dst_len = (w as usize)
        .checked_mul(h as usize)
        .ok_or_else(|| AiError::Runtime("reduced skin size overflow".into()))?;
    if person_prob_256.len() != seg_len || classic_skin.len() != dst_len {
        return Err(AiError::Runtime("reduced skin input size mismatch".into()).into());
    }

    let person = upsample_prob_bilinear(
        person_prob_256,
        SEGMENTER_INPUT_SIZE,
        SEGMENTER_INPUT_SIZE,
        w,
        h,
    );
    let skin = person
        .iter()
        .zip(classic_skin.iter())
        .map(|(&p, &c)| {
            let v = p * c;
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
        .collect();
    Ok(ReducedSkinOutput { person, skin })
}
