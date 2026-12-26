//! SPEC-M05 T-M05-03 — `classic_sky` CPU tham chiếu theo `contracts/sky-classic.md` §1, §2 & §4.
//!
//! Thuật toán clean-room (Shen & Wang 2013, Oklab Ottosson 2020, joint bilateral M01/M04):
//! 1. Đổi A01 sRGB8 → Oklab f32 và thu nhỏ ×1/2 (box 2×2) cho bước ước lượng biên/màu.
//! 2. Sobel trên L (×1/2), quét 30 ngưỡng `t ∈ [0,01; 0,30]`, chọn `t* = argmax J(t)` với `γ = 2`,
//!    làm mượt `b(x)` bằng median 9 cột.
//! 3. Kiểm tra sự hiện diện của trời (kể cả nhánh cảnh đêm `mean_L(ảnh) < 0,15`).
//! 4. Khớp GMM 3 thành phần (EM 10 vòng, k-means++ seed `0x5EED`, hiệp phương sai full có
//!    regularization) cho trời (`Ω_s` bỏ dải 3 px sát biên) và đất (`Ω_g`).
//! 5. Xác suất `P = σ(ℓ/2) · T(p) · S(p)` với kết cấu `std_L 5×5` và liên thông 4-hướng phục hồi
//!    lỗ trời giữa tán cây.
//! 6. Tinh biên joint bilateral M04 trên guide Oklab A01 (`σ_s = 8 px @2048`), nhị phân mềm
//!    `smoothstep(0,35, 0,65, P_refined)`.
//! 7. Độ tin cậy `conf = clamp(0,5·J_norm + 0,3·(1 − frac_bất_định) + 0,2·(1 − var_b/var_max), 0, 1)`.
//!
//! Mọi phép rút gọn (tổng, hiệp phương sai, EM, đếm) đều dùng `f64` theo thứ tự khối cố định để
//! bảo đảm bit-identical bất kể số luồng rayon (REQ-M05-12, TC-UNIT-SEG-001/003).
#![forbid(unsafe_code)]

use std::sync::Arc;

use literaw_ai::{
    face::AnalysisImage,
    parsing::{MaskPlane, MaskSource, ParseError, smoothstep},
    runtime::AiError,
};
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use crate::{
    analysis::parsing::{alpha_to_u8, global_to_analysis, srgb8_to_oklab},
    mask::refine::{joint_bilateral_multi, joint_bilateral_quarter},
};

/// Phiên bản hiện thực `classic_sky` (`A05.impl_version = 1`, `contracts/sky-classic.md`).
pub const CLASSIC_SKY_IMPL_VERSION: u32 = 1;

/// Số bước lưới ngưỡng gradient (`t_min = 0,01`, `t_max = 0,30`, 30 bước).
const THRESHOLD_STEPS: usize = 30;
const T_MIN: f32 = 0.01;
const T_MAX: f32 = 0.30;
const ANALYSIS_MAX_EDGE: u32 = 2048;
/// Trọng số phạt phương sai trời trong `J(t)` (`γ = 2`, contract §2.2).
const J_GAMMA: f64 = 2.0;
/// Giá trị tham chiếu chuẩn hóa `J_norm = J* / (J* + J_REF)` trong bước 7.
const J_NORM_REF: f64 = 20.0;
/// Số cột cửa sổ lọc trung vị cho đường biên `b(x)`.
const MEDIAN_WINDOW: usize = 9;
/// Dải biên bỏ khỏi tập mẫu trời `Ω_s` trước khi khớp GMM (px ở lưới ×1/2).
const SKY_BORDER_MARGIN: u32 = 3;
/// Seed k-means++ cố định theo contract §2.4.
const GMM_SEED: u64 = 0x5EED;
/// Số thành phần và số vòng EM của GMM (contract §2.4).
const GMM_COMPONENTS: usize = 3;
const GMM_EM_ITERS: usize = 10;
/// Hằng số regularization đường chéo cho hiệp phương sai Oklab full (`σ = 0,01`).
const GMM_COV_REG: f64 = 1e-4;
/// Trọng số tối thiểu của một thành phần GMM tránh suy biến.
const GMM_MIN_WEIGHT: f64 = 1e-4;
/// Kích thước khối cố định cho rút gọn `f64` (bảo đảm bit-identical bất kể số luồng).
const REDUCE_BLOCK: usize = 64;
const GMM_BLOCK: usize = 4096;
/// `3 · ln(2π)` dùng trong mật độ log-Gaussian 3D.
const THREE_LN_2PI: f64 = 5.513_631_024_363_966;

/// Chạy `classic_sky` trên ảnh analysis sRGB8 `(w × h)` (khung O, cạnh dài ≤ 2048).
///
/// # Errors
/// - [`ParseError::Cancelled`] nếu `cancel` được kích hoạt.
/// - [`ParseError::Ai`] nếu kích thước hoặc chiều dài buffer `rgb8` không hợp lệ.
pub fn classic_sky(
    rgb8: &[u8],
    w: u32,
    h: u32,
    cancel: &CancellationToken,
) -> Result<MaskPlane, ParseError> {
    check_cancel(cancel)?;
    if w == 0 || h == 0 || w.max(h) > ANALYSIS_MAX_EDGE {
        return Err(AiError::Runtime("invalid analysis image dimensions".into()).into());
    }
    if rgb8.len() != w as usize * h as usize * 3 {
        return Err(AiError::Runtime("invalid analysis image rgb8 buffer".into()).into());
    }
    if w < 4 || h < 4 {
        return Ok(empty_plane(w, h));
    }
    let oklab = srgb8_to_oklab_parallel(rgb8, w, h);
    classic_sky_with_oklab(&oklab, w, h, cancel)
}

/// Chạy `classic_sky` trực tiếp từ [`AnalysisImage`] của A01.
///
/// # Errors
/// Như [`classic_sky`].
pub fn classic_sky_from_analysis(
    img: &AnalysisImage,
    cancel: &CancellationToken,
) -> Result<MaskPlane, ParseError> {
    classic_sky(&img.rgb8, img.w, img.h, cancel)
}

#[allow(clippy::cast_precision_loss)] // kích thước ảnh ≤ 2048
fn classic_sky_with_oklab(
    oklab: &[[f32; 3]],
    w: u32,
    h: u32,
    cancel: &CancellationToken,
) -> Result<MaskPlane, ParseError> {
    check_cancel(cancel)?;

    // §1: thu nhỏ ×1/2 (box 2×2) cho bước 1–4.
    let (half, w2, h2) = box_down_2x2(oklab, w, h);
    check_cancel(cancel)?;

    // §2.1: Sobel trên L (×1/2).
    let grad = sobel_l(&half, w2, h2);
    check_cancel(cancel)?;

    // §2.2: Biên trời theo cột & tối ưu J(t) trên 30 ngưỡng + làm mượt median 9 cột.
    let Some((raw_boundary, best_j)) = find_best_boundary(&half, &grad, w2, h2) else {
        return Ok(empty_plane(w, h));
    };
    let boundary = median_smooth_9(&raw_boundary);
    check_cancel(cancel)?;

    // §2.3: Kiểm tra sự hiện diện của trời và phân nhánh cảnh đêm.
    let mean_b = mean_boundary(&boundary);
    if mean_b < 0.03 * f64::from(h2) {
        return Ok(empty_plane(w, h));
    }
    let stats = region_luma_stats(&half, w2, h2, &boundary);
    if stats.sky_count < 3 || stats.ground_count < 3 {
        return Ok(empty_plane(w, h));
    }
    let is_night = stats.mean_l_img < 0.15;
    if !is_night && stats.mean_l_sky < 0.25 {
        return Ok(empty_plane(w, h));
    }
    check_cancel(cancel)?;

    // §2.4: Khớp GMM 3 thành phần cho trời (bỏ dải 3 px sát biên) và đất trên lưới ×1/2.
    let gmms = if is_night {
        None
    } else {
        let (sky_samples, ground_samples) = collect_gmm_samples(&half, w2, h2, &boundary);
        if sky_samples.len() < GMM_COMPONENTS || ground_samples.len() < GMM_COMPONENTS {
            return Ok(empty_plane(w, h));
        }
        let gmm_sky = Gmm3::fit(&sky_samples, cancel)?;
        let gmm_ground = Gmm3::fit(&ground_samples, cancel)?;
        Some((gmm_sky, gmm_ground))
    };
    check_cancel(cancel)?;

    // §2.5: Xác suất P = σ(ℓ/2) · T(p) · S(p) ở độ phân giải A01 (W × H).
    let b_full = upsample_boundary(&boundary, w2, h2, w, h);
    let texture = texture_term_5x5(oklab, w, h);
    check_cancel(cancel)?;

    let p_raw = compute_p_raw(oklab, &texture, gmms.as_ref(), w);
    check_cancel(cancel)?;

    let mut prob = apply_spatial_prior(&p_raw, &b_full, w, h);
    check_cancel(cancel)?;

    // §2.6: Tinh biên joint bilateral M04 (guide Oklab A01, σ_s = 8 px @2048).
    let sigma_s = 8.0 * (w.max(h) as f32 / ANALYSIS_MAX_EDGE as f32);
    if sigma_s >= 4.0 {
        joint_bilateral_quarter(&mut [(&mut prob, 2.0 * sigma_s)], oklab, w, h);
    } else if sigma_s >= 0.1 {
        joint_bilateral_multi(&mut [&mut prob], oklab, w, h, sigma_s);
    }
    check_cancel(cancel)?;

    // Nhị phân mềm α = smoothstep(0,35, 0,65, P_refined) và thống kê độ bất định theo thứ tự cố định.
    let (alpha, uncertain_count, sky_or_uncertain_count, binary_sky_count) =
        binarize_and_count(&prob, w);
    if binary_sky_count == 0 {
        return Ok(empty_plane(w, h));
    }

    // §2.7: Độ tin cậy `conf = clamp(0,5·J_norm + 0,3·(1 − frac_bất_định) + 0,2·(1 − var_b/var_max), 0, 1)`.
    let j_norm = (best_j / (best_j + J_NORM_REF)).clamp(0.0, 1.0);
    let frac_uncertain = if sky_or_uncertain_count > 0 {
        (uncertain_count as f64) / (sky_or_uncertain_count as f64)
    } else {
        1.0
    };
    let var_b = boundary_variance(&boundary, mean_b);
    let var_max = (0.25 * f64::from(h2)).powi(2).max(1.0);
    let var_ratio = (var_b / var_max).clamp(0.0, 1.0);

    #[allow(clippy::cast_possible_truncation)] // đã kẹp [0, 1]
    let confidence = (0.5 * j_norm + 0.3 * (1.0 - frac_uncertain) + 0.2 * (1.0 - var_ratio))
        .clamp(0.0, 1.0) as f32;

    Ok(MaskPlane::new(
        w,
        h,
        global_to_analysis(w, h),
        Arc::from(alpha),
        confidence,
        MaskSource::Classic,
    ))
}

fn check_cancel(cancel: &CancellationToken) -> Result<(), ParseError> {
    if cancel.is_cancelled() {
        Err(ParseError::Cancelled)
    } else {
        Ok(())
    }
}

fn empty_plane(w: u32, h: u32) -> MaskPlane {
    MaskPlane::new(
        w,
        h,
        global_to_analysis(w, h),
        Arc::from(vec![0u8; (w as usize).saturating_mul(h as usize)]),
        0.0,
        MaskSource::Classic,
    )
}

fn srgb8_to_oklab_parallel(rgb8: &[u8], w: u32, h: u32) -> Vec<[f32; 3]> {
    let w = w as usize;
    let h = h as usize;
    let mut out = vec![[0.0f32; 3]; w * h];
    out.par_chunks_mut(w)
        .zip(rgb8.par_chunks(w * 3))
        .for_each(|(dst_row, src_row)| {
            for (dst, px) in dst_row.iter_mut().zip(src_row.chunks_exact(3)) {
                *dst = srgb8_to_oklab([px[0], px[1], px[2]]);
            }
        });
    out
}

/// Thu nhỏ ×1/2 bằng trung bình khối 2×2 (biên kẹp).
fn box_down_2x2(oklab: &[[f32; 3]], w: u32, h: u32) -> (Vec<[f32; 3]>, u32, u32) {
    let w2 = w.div_ceil(2);
    let h2 = h.div_ceil(2);
    let (wu, hu) = (w as usize, h as usize);
    let (w2u, h2u) = (w2 as usize, h2 as usize);
    let mut out = vec![[0.0f32; 3]; w2u * h2u];
    out.par_chunks_mut(w2u)
        .enumerate()
        .for_each(|(y2, dst_row)| {
            let y0 = 2 * y2;
            let y1 = (y0 + 1).min(hu - 1);
            let row0 = &oklab[y0 * wu..(y0 + 1) * wu];
            let row1 = &oklab[y1 * wu..(y1 + 1) * wu];
            for (x2, dst) in dst_row.iter_mut().enumerate() {
                let x0 = 2 * x2;
                let x1 = (x0 + 1).min(wu - 1);
                let p00 = row0[x0];
                let p10 = row0[x1];
                let p01 = row1[x0];
                let p11 = row1[x1];
                *dst = [
                    0.25 * (p00[0] + p10[0] + p01[0] + p11[0]),
                    0.25 * (p00[1] + p10[1] + p01[1] + p11[1]),
                    0.25 * (p00[2] + p10[2] + p01[2] + p11[2]),
                ];
            }
        });
    (out, w2, h2)
}

/// Sobel chuẩn hóa (`1/8`) trên kênh L ở lưới ×1/2 với biên kẹp (replicate).
fn sobel_l(half: &[[f32; 3]], w2: u32, h2: u32) -> Vec<f32> {
    let (wu, hu) = (w2 as usize, h2 as usize);
    let mut grad = vec![0.0f32; wu * hu];
    grad.par_chunks_mut(wu).enumerate().for_each(|(y, dst)| {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(hu - 1);
        let r0 = &half[ym * wu..(ym + 1) * wu];
        let r1 = &half[y * wu..(y + 1) * wu];
        let r2 = &half[yp * wu..(yp + 1) * wu];
        for (x, out) in dst.iter_mut().enumerate() {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(wu - 1);
            let l00 = r0[xm][0];
            let l01 = r0[x][0];
            let l02 = r0[xp][0];
            let l10 = r1[xm][0];
            let l12 = r1[xp][0];
            let l20 = r2[xm][0];
            let l21 = r2[x][0];
            let l22 = r2[xp][0];
            let gx = ((-l00 + l02) + 2.0 * (-l10 + l12) + (-l20 + l22)) * 0.125;
            let gy = ((-l00 - 2.0 * l01 - l02) + (l20 + 2.0 * l21 + l22)) * 0.125;
            *out = (gx * gx + gy * gy).sqrt();
        }
    });
    grad
}

/// Mômen bậc 1 và 2 có trọng số cho hiệp phương sai và EM.
#[derive(Clone, Copy, Default)]
struct LabMoments {
    weight: f64,
    sum: [f64; 3],
    // Tam giác trên: (L², La, Lb, a², ab, b²).
    products: [f64; 6],
}

impl LabMoments {
    #[inline]
    fn push(&mut self, sample: [f32; 3], weight: f64) {
        let [l, a, b] = sample.map(f64::from);
        let (wl, wa, wb) = (weight * l, weight * a, weight * b);
        self.weight += weight;
        self.sum[0] += wl;
        self.sum[1] += wa;
        self.sum[2] += wb;
        self.products[0] += wl * l;
        self.products[1] += wl * a;
        self.products[2] += wl * b;
        self.products[3] += wa * a;
        self.products[4] += wa * b;
        self.products[5] += wb * b;
    }

    fn merge(&mut self, other: Self) {
        self.weight += other.weight;
        for (sum, next) in self.sum.iter_mut().zip(other.sum) {
            *sum += next;
        }
        for (sum, next) in self.products.iter_mut().zip(other.products) {
            *sum += next;
        }
    }

    fn difference(self, other: Self) -> Self {
        Self {
            weight: self.weight - other.weight,
            sum: std::array::from_fn(|i| self.sum[i] - other.sum[i]),
            products: std::array::from_fn(|i| self.products[i] - other.products[i]),
        }
    }

    fn mean(self) -> [f64; 3] {
        self.sum.map(|s| s / self.weight)
    }

    fn covariance(self) -> [f64; 6] {
        let [l, a, b] = self.mean();
        let center = [l * l, l * a, l * b, a * a, a * b, b * b];
        std::array::from_fn(|i| self.products[i] / self.weight - center[i])
    }
}

/// Định thức và trị riêng lớn nhất `(det, λ1)` của ma trận đối xứng 3×3 bán xác định dương.
fn sym3_det_and_max_eig(s: [f64; 6]) -> (f64, f64) {
    let [s00, s01, s02, s11, s12, s22] = s;
    let det = (s00 * (s11 * s22 - s12 * s12) - s01 * (s01 * s22 - s12 * s02)
        + s02 * (s01 * s12 - s11 * s02))
        .max(0.0);

    let p1 = s01 * s01 + s02 * s02 + s12 * s12;
    if p1 <= 1e-30 {
        let l1 = s00.max(s11).max(s22).max(0.0);
        return (det, l1);
    }
    let q = (s00 + s11 + s22) / 3.0;
    let d00 = s00 - q;
    let d11 = s11 - q;
    let d22 = s22 - q;
    let p2 = d00 * d00 + d11 * d11 + d22 * d22 + 2.0 * p1;
    let p = (p2 / 6.0).sqrt();
    if p <= 1e-30 {
        return (det, q.max(0.0));
    }
    let inv_p = 1.0 / p;
    let b00 = d00 * inv_p;
    let b11 = d11 * inv_p;
    let b22 = d22 * inv_p;
    let b01 = s01 * inv_p;
    let b02 = s02 * inv_p;
    let b12 = s12 * inv_p;
    let det_b = b00 * (b11 * b22 - b12 * b12) - b01 * (b01 * b22 - b12 * b02)
        + b02 * (b01 * b12 - b11 * b02);
    let r = (0.5 * det_b).clamp(-1.0, 1.0);
    let phi = r.acos() / 3.0;
    let l1 = (q + 2.0 * p * phi.cos()).max(0.0);
    (det, l1)
}

/// Kết quả quét một cột cho tất cả 30 ngưỡng.
struct ColScan {
    b: [u32; THRESHOLD_STEPS],
    sky: [LabMoments; THRESHOLD_STEPS],
    ground: [LabMoments; THRESHOLD_STEPS],
}

/// Quét toàn bộ 30 ngưỡng `t_k`, tính `J(t_k)` với rút gọn khối cố định `f64`, trả `(b_t*, J*)`.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // ngưỡng và tọa độ cột
fn find_best_boundary(
    half: &[[f32; 3]],
    grad: &[f32],
    w2: u32,
    h2: u32,
) -> Option<(Vec<u32>, f64)> {
    let thresholds: [f32; THRESHOLD_STEPS] = std::array::from_fn(|k| {
        T_MIN + (k as f32) * ((T_MAX - T_MIN) / (THRESHOLD_STEPS - 1) as f32)
    });
    let wu = w2 as usize;
    let hu = h2 as usize;

    // Mỗi cột độc lập → chạy song song rayon, kết quả per-column bất biến theo số luồng.
    let cols: Vec<ColScan> = (0..wu)
        .into_par_iter()
        .map(|x| {
            let mut b = [h2; THRESHOLD_STEPS];
            let mut sky = [LabMoments::default(); THRESHOLD_STEPS];
            let mut running = LabMoments::default();
            let mut next_k = 0usize;
            for y in 0..hu {
                let idx = y * wu + x;
                let g = grad[idx];
                while next_k < THRESHOLD_STEPS && g > thresholds[next_k] {
                    b[next_k] = y as u32;
                    sky[next_k] = running;
                    next_k += 1;
                }
                running.push(half[idx], 1.0);
            }
            for k in next_k..THRESHOLD_STEPS {
                b[k] = h2;
                sky[k] = running;
            }
            let ground = std::array::from_fn(|k| running.difference(sky[k]));
            ColScan { b, sky, ground }
        })
        .collect();

    // Rút gọn theo khối cột cố định `REDUCE_BLOCK` bằng `f64` → bit-identical mọi số luồng.
    let mut best_k: Option<usize> = None;
    let mut best_j = f64::NEG_INFINITY;

    for k in 0..THRESHOLD_STEPS {
        let mut sky_total = LabMoments::default();
        let mut ground_total = LabMoments::default();
        for chunk in cols.chunks(REDUCE_BLOCK) {
            let mut blk_s = LabMoments::default();
            let mut blk_g = LabMoments::default();
            for col in chunk {
                blk_s.merge(col.sky[k]);
                blk_g.merge(col.ground[k]);
            }
            sky_total.merge(blk_s);
            ground_total.merge(blk_g);
        }
        if sky_total.weight < 2.0 || ground_total.weight < 2.0 {
            continue;
        }
        let (det_s, l1_s) = sym3_det_and_max_eig(sky_total.covariance());
        let (det_g, l1_g) = sym3_det_and_max_eig(ground_total.covariance());
        let denom = J_GAMMA * det_s + det_g + J_GAMMA * l1_s + l1_g;
        let j = 1.0 / (denom + 1e-12);
        // Hòa → giữ `t` nhỏ hơn (chỉ cập nhật khi `j > best_j`).
        if j > best_j {
            best_j = j;
            best_k = Some(k);
        }
    }

    let k = best_k?;
    let boundary = cols.iter().map(|c| c.b[k]).collect();
    Some((boundary, best_j))
}

/// Làm mượt `b(x)` bằng bộ lọc trung vị 9 cột (biên kẹp).
fn median_smooth_9(b: &[u32]) -> Vec<u32> {
    let n = b.len();
    if n == 0 {
        return Vec::new();
    }
    let half_w = MEDIAN_WINDOW / 2;
    let mut out = Vec::with_capacity(n);
    for x in 0..n {
        let mut win = [0u32; MEDIAN_WINDOW];
        for (i, slot) in win.iter_mut().enumerate() {
            let xi = (x + i).saturating_sub(half_w).min(n - 1);
            *slot = b[xi];
        }
        win.sort_unstable();
        out.push(win[half_w]);
    }
    out
}

#[allow(clippy::cast_precision_loss)]
fn mean_boundary(b: &[u32]) -> f64 {
    if b.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for chunk in b.chunks(REDUCE_BLOCK) {
        let mut blk = 0.0f64;
        for &v in chunk {
            blk += f64::from(v);
        }
        sum += blk;
    }
    sum / (b.len() as f64)
}

#[allow(clippy::cast_precision_loss)]
fn boundary_variance(b: &[u32], mean_b: f64) -> f64 {
    if b.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for chunk in b.chunks(REDUCE_BLOCK) {
        let mut blk = 0.0f64;
        for &v in chunk {
            let d = f64::from(v) - mean_b;
            blk += d * d;
        }
        sum += blk;
    }
    sum / (b.len() as f64)
}

struct RegionLumaStats {
    sky_count: u64,
    ground_count: u64,
    mean_l_sky: f64,
    mean_l_img: f64,
}

#[allow(clippy::cast_precision_loss)]
fn region_luma_stats(half: &[[f32; 3]], w2: u32, h2: u32, boundary: &[u32]) -> RegionLumaStats {
    let (wu, hu) = (w2 as usize, h2 as usize);
    let col_stats: Vec<(u64, f64, u64, f64)> = (0..wu)
        .into_par_iter()
        .map(|x| {
            let by = (boundary[x] as usize).min(hu);
            let mut s_sum = 0.0f64;
            let mut g_sum = 0.0f64;
            for y in 0..by {
                s_sum += f64::from(half[y * wu + x][0]);
            }
            for y in by..hu {
                g_sum += f64::from(half[y * wu + x][0]);
            }
            (by as u64, s_sum, (hu - by) as u64, g_sum)
        })
        .collect();

    let mut sky_count = 0u64;
    let mut ground_count = 0u64;
    let mut sky_l_sum = 0.0f64;
    let mut ground_l_sum = 0.0f64;
    for chunk in col_stats.chunks(REDUCE_BLOCK) {
        let (mut sc, mut sl, mut gc, mut gl) = (0u64, 0.0f64, 0u64, 0.0f64);
        for &(c_s, l_s, c_g, l_g) in chunk {
            sc += c_s;
            sl += l_s;
            gc += c_g;
            gl += l_g;
        }
        sky_count += sc;
        sky_l_sum += sl;
        ground_count += gc;
        ground_l_sum += gl;
    }
    let total = sky_count + ground_count;
    let mean_l_sky = if sky_count > 0 {
        sky_l_sum / (sky_count as f64)
    } else {
        0.0
    };
    let mean_l_img = if total > 0 {
        (sky_l_sum + ground_l_sum) / (total as f64)
    } else {
        0.0
    };
    RegionLumaStats {
        sky_count,
        ground_count,
        mean_l_sky,
        mean_l_img,
    }
}

/// Gom mẫu Oklab cho trời (`Ω_s` bỏ dải 3 px sát biên `b(x)`) và đất (`Ω_g`) theo thứ tự hàng cố định.
fn collect_gmm_samples(
    half: &[[f32; 3]],
    w2: u32,
    h2: u32,
    boundary: &[u32],
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let (wu, hu) = (w2 as usize, h2 as usize);
    let mut sky_eroded = Vec::new();
    let mut ground = Vec::new();
    for y in 0..hu {
        let row = &half[y * wu..(y + 1) * wu];
        #[allow(clippy::cast_possible_truncation)] // y < h2 ≤ 2048
        let y32 = y as u32;
        for (x, &lab) in row.iter().enumerate() {
            let bx = boundary[x];
            if y32 + SKY_BORDER_MARGIN < bx {
                sky_eroded.push(lab);
            } else if y32 >= bx {
                ground.push(lab);
            }
        }
    }
    (sky_eroded, ground)
}

/// PRNG SplitMix64 xác định cho k-means++ (seed `0x5EED`).
struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_precision_loss)]
    fn next_unit_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// Một thành phần Gaussian 3D ở dạng Cholesky `Σ = L · L^T` để đánh giá `log p` nhanh & ổn định.
#[derive(Clone, Copy)]
struct Gauss3 {
    mean: [f32; 3],
    /// Nghịch đảo đường chéo và phần dưới của Cholesky `L`.
    inv_l00: f32,
    l10: f32,
    inv_l11: f32,
    l20: f32,
    l21: f32,
    inv_l22: f32,
    /// `ln(w_k) - 0,5 · (3·ln(2π) + ln|Σ_k|)`.
    log_norm: f32,
}

impl Gauss3 {
    #[allow(clippy::cast_possible_truncation)] // Hiệp phương sai f64, đánh giá likelihood f32.
    fn from_params(weight: f64, mean: [f64; 3], cov: [f64; 6]) -> Self {
        let w = weight.max(GMM_MIN_WEIGHT);
        // Thêm regularization đường chéo bảo đảm SPD.
        let s00 = cov[0].max(0.0) + GMM_COV_REG;
        let s01 = cov[1];
        let s02 = cov[2];
        let s11 = cov[3].max(0.0) + GMM_COV_REG;
        let s12 = cov[4];
        let s22 = cov[5].max(0.0) + GMM_COV_REG;

        let l00 = s00.sqrt();
        let inv_l00 = 1.0 / l00;
        let l10 = s01 * inv_l00;
        let d11 = s11 - l10 * l10;
        let (l10, l11) = if d11 > 1e-12 {
            (l10, d11.sqrt())
        } else {
            (0.0, s11.sqrt())
        };
        let inv_l11 = 1.0 / l11;
        let l20 = s02 * inv_l00;
        let l21 = (s12 - l20 * l10) * inv_l11;
        let d22 = s22 - l20 * l20 - l21 * l21;
        let (l20, l21, l22) = if d22 > 1e-12 {
            (l20, l21, d22.sqrt())
        } else {
            (0.0, 0.0, s22.sqrt())
        };
        let inv_l22 = 1.0 / l22;

        let log_det = 2.0 * (l00.ln() + l11.ln() + l22.ln());
        let log_norm = w.ln() - 0.5 * (THREE_LN_2PI + log_det);

        Self {
            mean: mean.map(|v| v as f32),
            inv_l00: inv_l00 as f32,
            l10: l10 as f32,
            inv_l11: inv_l11 as f32,
            l20: l20 as f32,
            l21: l21 as f32,
            inv_l22: inv_l22 as f32,
            log_norm: log_norm as f32,
        }
    }

    #[inline]
    fn log_weighted_density(&self, x: [f32; 3]) -> f32 {
        let dx0 = x[0] - self.mean[0];
        let dx1 = x[1] - self.mean[1];
        let dx2 = x[2] - self.mean[2];
        let y0 = dx0 * self.inv_l00;
        let y1 = (dx1 - self.l10 * y0) * self.inv_l11;
        let y2 = (dx2 - self.l20 * y0 - self.l21 * y1) * self.inv_l22;
        self.log_norm - 0.5 * (y0 * y0 + y1 * y1 + y2 * y2)
    }
}

/// GMM 3 thành phần hiệp phương sai full trong Oklab (không `Debug` — REQ-M05-16).
struct Gmm3 {
    comps: [Gauss3; GMM_COMPONENTS],
}

impl Gmm3 {
    #[allow(clippy::cast_precision_loss)]
    fn fit(samples: &[[f32; 3]], cancel: &CancellationToken) -> Result<Self, ParseError> {
        let n = samples.len();
        debug_assert!(n >= GMM_COMPONENTS);

        // Khởi tạo tâm bằng k-means++ với seed cố định.
        let mut rng = SplitMix64::new(GMM_SEED);
        let mut centers = [[0.0f64; 3]; GMM_COMPONENTS];
        let first = usize::try_from(rng.next_u64() % (n as u64)).unwrap_or(0);
        centers[0] = samples[first].map(f64::from);

        let mut min_d2: Vec<f64> = samples
            .par_iter()
            .map(|&s| dist2_lab(s, centers[0]))
            .collect();

        for (k, center) in centers.iter_mut().enumerate().skip(1) {
            let total = sum_f64_blocked(&min_d2);
            let idx = if total <= 1e-18 {
                usize::try_from(rng.next_u64() % (n as u64)).unwrap_or(0)
            } else {
                let target = rng.next_unit_f64() * total;
                let mut acc = 0.0f64;
                let mut chosen = n - 1;
                for (i, &d) in min_d2.iter().enumerate() {
                    acc += d;
                    if acc >= target {
                        chosen = i;
                        break;
                    }
                }
                chosen
            };
            *center = samples[idx].map(f64::from);
            if k + 1 < GMM_COMPONENTS {
                let c = *center;
                min_d2
                    .par_iter_mut()
                    .zip(samples.par_iter())
                    .for_each(|(d, &s)| {
                        *d = (*d).min(dist2_lab(s, c));
                    });
            }
        }

        // Khởi tạo tham số GMM từ gán cứng vào tâm k-means++ (rút gọn khối cố định f64).
        let init_blocks: Vec<[LabMoments; GMM_COMPONENTS]> = samples
            .par_chunks(GMM_BLOCK)
            .map(|chunk| {
                let mut acc = [LabMoments::default(); GMM_COMPONENTS];
                for &s in chunk {
                    let mut best = 0usize;
                    let mut best_d = dist2_lab(s, centers[0]);
                    for (k, &c) in centers.iter().enumerate().skip(1) {
                        let d = dist2_lab(s, c);
                        if d < best_d {
                            best_d = d;
                            best = k;
                        }
                    }
                    acc[best].push(s, 1.0);
                }
                acc
            })
            .collect();
        // Chia sẻ độ phân tán của từng vùng để thành phần đất chứa vài mẫu trời
        // không trở nên quá hẹp. Luôn cộng thêm sàn đường chéo trong Cholesky.
        let mut region = LabMoments::default();
        for block in &init_blocks {
            for &component in block {
                region.merge(component);
            }
        }
        let reg = region.covariance().map(|v| 2.0 * v);
        let mut comps = m_step(&init_blocks, &centers, n as f64, reg);

        // 10 vòng EM song song theo khối cố định, rút gọn f64 theo thứ tự khối.
        for _ in 0..GMM_EM_ITERS {
            check_cancel(cancel)?;
            let prev_means = comps.map(|c| c.mean.map(f64::from));
            let blocks: Vec<[LabMoments; GMM_COMPONENTS]> = samples
                .par_chunks(GMM_BLOCK)
                .map(|chunk| {
                    let mut acc = [LabMoments::default(); GMM_COMPONENTS];
                    for &s in chunk {
                        let l0 = comps[0].log_weighted_density(s);
                        let l1 = comps[1].log_weighted_density(s);
                        let l2 = comps[2].log_weighted_density(s);
                        let m = l0.max(l1).max(l2);
                        let e0 = (l0 - m).exp();
                        let e1 = (l1 - m).exp();
                        let e2 = (l2 - m).exp();
                        let inv_sum = 1.0 / (e0 + e1 + e2);
                        acc[0].push(s, f64::from(e0 * inv_sum));
                        acc[1].push(s, f64::from(e1 * inv_sum));
                        acc[2].push(s, f64::from(e2 * inv_sum));
                    }
                    acc
                })
                .collect();
            comps = m_step(&blocks, &prev_means, n as f64, reg);
        }

        Ok(Self { comps })
    }

    #[inline]
    fn log_prob(&self, x: [f32; 3]) -> f32 {
        let l0 = self.comps[0].log_weighted_density(x);
        let l1 = self.comps[1].log_weighted_density(x);
        let l2 = self.comps[2].log_weighted_density(x);
        let m = l0.max(l1).max(l2);
        m + ((l0 - m).exp() + (l1 - m).exp() + (l2 - m).exp()).ln()
    }
}

fn m_step(
    blocks: &[[LabMoments; GMM_COMPONENTS]],
    fallback_means: &[[f64; 3]; GMM_COMPONENTS],
    n_f64: f64,
    reg: [f64; 6],
) -> [Gauss3; GMM_COMPONENTS] {
    let mut totals = [LabMoments::default(); GMM_COMPONENTS];
    for blk in blocks {
        for k in 0..GMM_COMPONENTS {
            totals[k].merge(blk[k]);
        }
    }
    let weights = totals.map(|t| (t.weight / n_f64).max(GMM_MIN_WEIGHT));
    let total_weight: f64 = weights.iter().sum();
    std::array::from_fn(|k| {
        let moments = totals[k];
        let weight = weights[k] / total_weight;
        let (mean, cov) = if moments.weight < 1.0 {
            (fallback_means[k], reg)
        } else {
            let cov = moments.covariance();
            (moments.mean(), std::array::from_fn(|i| cov[i] + reg[i]))
        };
        Gauss3::from_params(weight, mean, cov)
    })
}

#[inline]
fn dist2_lab(s: [f32; 3], c: [f64; 3]) -> f64 {
    let d0 = f64::from(s[0]) - c[0];
    let d1 = f64::from(s[1]) - c[1];
    let d2 = f64::from(s[2]) - c[2];
    d0 * d0 + d1 * d1 + d2 * d2
}

fn sum_f64_blocked(vals: &[f64]) -> f64 {
    let mut total = 0.0f64;
    for chunk in vals.chunks(GMM_BLOCK) {
        let mut blk = 0.0f64;
        for &v in chunk {
            blk += v;
        }
        total += blk;
    }
    total
}

/// Nội suy tuyến tính đường biên `b(x)` từ lưới ×1/2 lên lưới A01 `(w × h)`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn upsample_boundary(b: &[u32], w2: u32, h2: u32, w: u32, h: u32) -> Vec<u32> {
    let scale_x = w2 as f32 / w as f32;
    let scale_y = h as f32 / h2 as f32;
    let max_x = w2 - 1;
    (0..w)
        .map(|x| {
            let u = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, max_x as f32);
            let x0 = u.floor() as usize;
            let x1 = (x0 + 1).min(max_x as usize);
            let fx = u - x0 as f32;
            let by = b[x0] as f32 * (1.0 - fx) + b[x1] as f32 * fx;
            (by * scale_y).round().clamp(0.0, h as f32) as u32
        })
        .collect()
}

/// Thành phần kết cấu `T = 1 − smoothstep(0,02, 0,08, std_L 5×5)` bằng lọc tách hai lượt (biên kẹp).
fn texture_term_5x5(oklab: &[[f32; 3]], w: u32, h: u32) -> Vec<f32> {
    let (wu, hu) = (w as usize, h as usize);
    let mut horiz = vec![(0.0f64, 0.0f64); wu * hu];
    horiz
        .par_chunks_mut(wu)
        .zip(oklab.par_chunks(wu))
        .for_each(|(dst_row, src_row)| {
            for (x, dst) in dst_row.iter_mut().enumerate() {
                let mut sl = 0.0f64;
                let mut sl2 = 0.0f64;
                for dx in 0..5usize {
                    let xi = (x + dx).saturating_sub(2).min(wu - 1);
                    let l = f64::from(src_row[xi][0]);
                    sl += l;
                    sl2 += l * l;
                }
                *dst = (sl, sl2);
            }
        });

    let mut tex = vec![0.0f32; wu * hu];
    tex.par_chunks_mut(wu).enumerate().for_each(|(y, dst_row)| {
        let ys: [usize; 5] = std::array::from_fn(|dy| (y + dy).saturating_sub(2).min(hu - 1));
        for (x, dst) in dst_row.iter_mut().enumerate() {
            let mut sl = 0.0f64;
            let mut sl2 = 0.0f64;
            for &yi in &ys {
                let (hl, hl2) = horiz[yi * wu + x];
                sl += hl;
                sl2 += hl2;
            }
            let mean = sl / 25.0;
            let var = (sl2 / 25.0 - mean * mean).max(0.0);
            #[allow(clippy::cast_possible_truncation)] // std_L ∈ [0, 1]
            let std_l = var.sqrt() as f32;
            *dst = 1.0 - smoothstep(0.02, 0.08, std_l);
        }
    });
    tex
}

#[inline]
fn sigmoid_half(ll: f32) -> f32 {
    let z = (0.5 * ll).clamp(-40.0, 40.0);
    1.0 / (1.0 + (-z).exp())
}

/// `P_raw = σ(ℓ/2) · T(p)` (hoặc `T(p)` trong nhánh cảnh đêm).
fn compute_p_raw(
    oklab: &[[f32; 3]],
    texture: &[f32],
    gmms: Option<&(Gmm3, Gmm3)>,
    w: u32,
) -> Vec<f32> {
    let wu = w as usize;
    let mut p_raw = vec![0.0f32; oklab.len()];
    if let Some((gmm_s, gmm_g)) = gmms {
        p_raw
            .par_chunks_mut(wu)
            .zip(oklab.par_chunks(wu))
            .zip(texture.par_chunks(wu))
            .for_each(|((dst_row, lab_row), tex_row)| {
                for ((dst, &lab), &t) in dst_row.iter_mut().zip(lab_row).zip(tex_row) {
                    let ll = gmm_s.log_prob(lab) - gmm_g.log_prob(lab);
                    *dst = sigmoid_half(ll) * t;
                }
            });
    } else {
        p_raw.copy_from_slice(texture);
    }
    p_raw
}

/// Tiên nghiệm không gian `S(p)` theo §2.5:
/// - `S = 1` nếu `y < b(x)`
/// - `S = 0,6` nếu liên thông 4-hướng qua pixel có `P_raw ≥ 0,8` tới vùng `y < b(x)` ("lỗ trời")
/// - `S = 0,05` cho phần còn lại.
#[allow(clippy::cast_possible_truncation)] // idx < w * h ≤ 4096² < u32::MAX
fn apply_spatial_prior(p_raw: &[f32], b_full: &[u32], w: u32, h: u32) -> Vec<f32> {
    let (wu, hu) = (w as usize, h as usize);
    let mut connected = vec![false; wu * hu];
    let mut queue: Vec<u32> = Vec::new();

    let is_above = |x: usize, y: usize| (y as u32) < b_full[x];

    for y in 0..hu {
        for x in 0..wu {
            if is_above(x, y) {
                continue;
            }
            let idx = y * wu + x;
            if p_raw[idx] < 0.8 {
                continue;
            }
            let touches_above = (x > 0 && is_above(x - 1, y))
                || (x + 1 < wu && is_above(x + 1, y))
                || (y > 0 && is_above(x, y - 1))
                || (y + 1 < hu && is_above(x, y + 1));
            if touches_above {
                connected[idx] = true;
                queue.push(idx as u32);
            }
        }
    }

    let mut head = 0usize;
    while head < queue.len() {
        let cur = queue[head] as usize;
        head += 1;
        let x = cur % wu;
        let y = cur / wu;

        let mut try_visit = |nx: usize, ny: usize| {
            if is_above(nx, ny) {
                return;
            }
            let nidx = ny * wu + nx;
            if !connected[nidx] && p_raw[nidx] >= 0.8 {
                connected[nidx] = true;
                queue.push(nidx as u32);
            }
        };
        if x > 0 {
            try_visit(x - 1, y);
        }
        if x + 1 < wu {
            try_visit(x + 1, y);
        }
        if y > 0 {
            try_visit(x, y - 1);
        }
        if y + 1 < hu {
            try_visit(x, y + 1);
        }
    }

    let mut prob = vec![0.0f32; wu * hu];
    prob.par_chunks_mut(wu)
        .zip(p_raw.par_chunks(wu))
        .zip(connected.par_chunks(wu))
        .enumerate()
        .for_each(|(y, ((dst_row, raw_row), conn_row))| {
            let y32 = y as u32;
            for x in 0..wu {
                let s = if y32 < b_full[x] {
                    1.0
                } else if conn_row[x] {
                    0.6
                } else {
                    0.05
                };
                dst_row[x] = (raw_row[x] * s).clamp(0.0, 1.0);
            }
        });
    prob
}

/// Nhị phân mềm `α = smoothstep(0,35, 0,65, P_refined)` và đếm thống kê theo thứ tự hàng cố định.
fn binarize_and_count(prob: &[f32], w: u32) -> (Vec<u8>, u64, u64, u64) {
    let wu = w as usize;
    let mut alpha = vec![0u8; prob.len()];
    let row_counts: Vec<(u64, u64, u64)> = alpha
        .par_chunks_mut(wu)
        .zip(prob.par_chunks(wu))
        .map(|(dst_row, src_row)| {
            let mut uncertain = 0u64;
            let mut sky_or_uncertain = 0u64;
            let mut binary_sky = 0u64;
            for (dst, &p) in dst_row.iter_mut().zip(src_row) {
                if p > 0.35 {
                    sky_or_uncertain += 1;
                    if p < 0.65 {
                        uncertain += 1;
                    }
                }
                let a = smoothstep(0.35, 0.65, p);
                let q = alpha_to_u8(a);
                if q >= 128 {
                    binary_sky += 1;
                }
                *dst = q;
            }
            (uncertain, sky_or_uncertain, binary_sky)
        })
        .collect();

    let (mut uncertain, mut sky_or_uncertain, mut binary_sky) = (0u64, 0u64, 0u64);
    for (u, su, bs) in row_counts {
        uncertain += u;
        sky_or_uncertain += su;
        binary_sky += bs;
    }
    (alpha, uncertain, sky_or_uncertain, binary_sky)
}
