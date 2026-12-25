//! Hợp nhất xác suất đa ROI, warp ngược bilinear và tính trọng số feather (SPEC-M04 REQ-M04-02,
//! plan §2.3, `contracts/parsing_types.rs`).
#![forbid(unsafe_code)]

use tokio_util::sync::CancellationToken;

use super::{ParseError, smoothstep};
use crate::face::{Affine2, AnalysisSpace, PointN};

/// Ranh giới vùng trong của ROI có trọng số = 1 (80% cạnh từ tâm, plan §2.3).
pub const ROI_WEIGHT_INNER: f32 = 0.8;

/// Trọng số feather theo khoảng cách Chebyshev chuẩn hóa `r_inf` từ tâm ROI (0 ở tâm, 1 ở biên):
/// `smoothstep(1.0, 0.8, r_inf)` — bằng 1 trong 80% bên trong, giảm mượt về 0 ở biên (plan §2.3).
#[inline]
#[must_use]
pub fn roi_weight(r_inf: f32) -> f32 {
    if !r_inf.is_finite() {
        return 0.0;
    }
    smoothstep(1.0, ROI_WEIGHT_INNER, r_inf.abs())
}

/// Kích thước lưới mask toàn cục: giữ tỉ lệ `space`, cạnh dài = `min(cạnh gốc, max_long_edge)`
/// (REQ-M04-07, plan §2.3).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // kết quả ≤ cạnh ảnh gốc (u32)
pub fn mask_dimensions(space: &AnalysisSpace, max_long_edge: u32) -> (u32, u32) {
    let (w, h) = (space.width_px_full, space.height_px_full);
    if w == 0 || h == 0 {
        return (0, 0);
    }
    let long_full = w.max(h);
    let target_long = max_long_edge.clamp(1, long_full);
    if target_long == long_full {
        return (w, h);
    }
    let k = f64::from(target_long) / f64::from(long_full);
    let mw = ((f64::from(w) * k).round() as u32).max(1);
    let mh = ((f64::from(h) * k).round() as u32).max(1);
    (mw, mh)
}

/// Nghịch đảo giải tích ma trận [`Affine2`] (tính trong `f64` để giữ sai số < 1e-4 px ở 61MP).
/// Trả `None` khi ma trận suy biến.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // f64 → f32 cho thành phần affine
pub fn invert_affine2(affine: &Affine2) -> Option<Affine2> {
    let m00 = f64::from(affine.m[0][0]);
    let m01 = f64::from(affine.m[0][1]);
    let tx = f64::from(affine.m[0][2]);
    let m10 = f64::from(affine.m[1][0]);
    let m11 = f64::from(affine.m[1][1]);
    let ty = f64::from(affine.m[1][2]);
    let det = m00 * m11 - m01 * m10;
    if !det.is_finite() || det.abs() <= 1e-18 {
        return None;
    }
    let inv = 1.0 / det;
    let ia = m11 * inv;
    let ib = -m01 * inv;
    let ic = -m10 * inv;
    let id = m00 * inv;
    let itx = -(ia * tx + ib * ty);
    let ity = -(ic * tx + id * ty);
    Some(Affine2 {
        m: [
            [ia as f32, ib as f32, itx as f32],
            [ic as f32, id as f32, ity as f32],
        ],
    })
}

#[inline]
fn sanitize_prob(v: f32) -> f64 {
    if v.is_finite() {
        f64::from(v.clamp(0.0, 1.0))
    } else {
        0.0
    }
}

/// Chuẩn hóa vector xác suất `acc` tại một pixel để `Σ_c = 1` và mọi phần tử `∈ [0, 1]`.
/// Nếu `acc` có tổng ≤ 0, thử rơi về `fallback_global`, và cuối cùng `[1, 0, …]` (background = 1).
#[allow(clippy::cast_possible_truncation)] // tỉ số trong [0, 1] → f32
fn normalize_pixel(acc: &mut [f64], fallback_global: &[f32], out: &mut [f32]) {
    let mut sum: f64 = acc.iter().sum();
    if sum <= 0.0 {
        for (slot, &g) in acc.iter_mut().zip(fallback_global.iter()) {
            *slot = sanitize_prob(g);
        }
        sum = acc.iter().sum();
    }
    if sum > 0.0 && sum.is_finite() {
        let inv = 1.0 / sum;
        for (dst, &val) in out.iter_mut().zip(acc.iter()) {
            *dst = (val * inv).clamp(0.0, 1.0) as f32;
        }
    } else {
        out.fill(0.0);
        if let Some(first) = out.first_mut() {
            *first = 1.0;
        }
    }
}

/// Hợp nhất xác suất lượt toàn ảnh và các lượt ROI đã warp về cùng lưới (NHWC `[pixel * c + ch]`):
/// `P[c] = (w_g · P_G[c] + Σ_i w_i · P_Ri[c]) / (w_g + Σ_i w_i)`, sau đó chuẩn hóa lại `Σ_c P[c] = 1`
/// (REQ-M04-02, plan §2.3, `contracts/parsing_types.rs`).
#[must_use]
pub fn fuse_probs(global: &[f32], rois: &[(&[f32], &[f32])], w_g: f32, c: usize) -> Vec<f32> {
    if c == 0 || global.len() < c {
        return Vec::new();
    }
    let n_px = global.len() / c;
    let w_g_eff = if w_g.is_finite() && w_g > 0.0 {
        f64::from(w_g)
    } else {
        0.0
    };

    let mut out = vec![0.0f32; n_px * c];
    let mut acc = vec![0.0f64; c];

    for p in 0..n_px {
        let base = p * c;
        let g_slice = &global[base..base + c];
        let mut w_sum = w_g_eff;
        for ch in 0..c {
            acc[ch] = w_g_eff * sanitize_prob(g_slice[ch]);
        }

        for &(roi_p, roi_w) in rois {
            let w_raw = roi_w.get(p).copied().unwrap_or(0.0);
            if !w_raw.is_finite() || w_raw <= 0.0 {
                continue;
            }
            if roi_p.len() < base + c {
                continue;
            }
            let w = f64::from(w_raw);
            w_sum += w;
            let r_slice = &roi_p[base..base + c];
            for ch in 0..c {
                acc[ch] += w * sanitize_prob(r_slice[ch]);
            }
        }

        if w_sum > 0.0 {
            let inv_w = 1.0 / w_sum;
            for val in &mut acc {
                *val *= inv_w;
            }
        }
        normalize_pixel(&mut acc, g_slice, &mut out[base..base + c]);
    }
    out
}

/// Lấy mẫu bilinear một pixel (tọa độ chỉ số pixel `sx ∈ [0, w-1]`, `sy ∈ [0, h-1]`) cho `c` kênh.
#[inline]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tọa độ đã kẹp trong [0, w-1] × [0, h-1]
fn sample_bilinear_interleaved(
    src: &[f32],
    w: u32,
    h: u32,
    c: usize,
    sx: f32,
    sy: f32,
    dst: &mut [f32],
) {
    let max_x = w - 1;
    let max_y = h - 1;
    let cx = sx.clamp(0.0, max_x as f32);
    let cy = sy.clamp(0.0, max_y as f32);
    let x0 = cx.floor() as u32;
    let y0 = cy.floor() as u32;
    let x1 = (x0 + 1).min(max_x);
    let y1 = (y0 + 1).min(max_y);
    let fx = cx - x0 as f32;
    let fy = cy - y0 as f32;
    let wx0 = 1.0 - fx;
    let wy0 = 1.0 - fy;

    let i00 = ((y0 * w + x0) as usize) * c;
    let i10 = ((y0 * w + x1) as usize) * c;
    let i01 = ((y1 * w + x0) as usize) * c;
    let i11 = ((y1 * w + x1) as usize) * c;

    for (ch, out) in dst.iter_mut().enumerate().take(c) {
        let top = src[i00 + ch] * wx0 + src[i10 + ch] * fx;
        let bot = src[i01 + ch] * wx0 + src[i11 + ch] * fx;
        let v = top * wy0 + bot * fy;
        *out = if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}

/// Phóng to song tuyến bản đồ xác suất NHWC `(src_w × src_h × channels)` lên `(dst_w × dst_h × channels)`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // kích thước lưới ≤ 8192
pub fn upsample_probs_bilinear(
    src: &[f32],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
) -> Vec<f32> {
    let dst_px = (dst_w as usize).saturating_mul(dst_h as usize);
    let src_expected = (src_w as usize)
        .saturating_mul(src_h as usize)
        .saturating_mul(channels);
    if dst_px == 0 || channels == 0 || src_w == 0 || src_h == 0 || src.len() != src_expected {
        return vec![0.0; dst_px.saturating_mul(channels)];
    }

    let mut out = vec![0.0f32; dst_px * channels];
    let sw = src_w as f32;
    let sh = src_h as f32;
    let dw = dst_w as f32;
    let dh = dst_h as f32;

    for dy in 0..dst_h {
        let sy = (dy as f32 + 0.5) * sh / dh - 0.5;
        for dx in 0..dst_w {
            let sx = (dx as f32 + 0.5) * sw / dw - 0.5;
            let base = ((dy * dst_w + dx) as usize) * channels;
            sample_bilinear_interleaved(
                src,
                src_w,
                src_h,
                channels,
                sx,
                sy,
                &mut out[base..base + channels],
            );
        }
    }
    out
}

/// Warp ngược bản đồ xác suất ROI `(roi_w × roi_h × channels)` về lưới mask `(dst_w × dst_h)`
/// bằng lấy mẫu bilinear trên xác suất (không argmax trước), kèm bản đồ trọng số `roi_weight`.
/// Trả `(warped_probs_nhwc, weight_map)`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // kích thước lưới ≤ 8192
pub fn warp_roi_probs_to_grid(
    roi_probs: &[f32],
    roi_w: u32,
    roi_h: u32,
    crop_to_analysis: &Affine2,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
) -> (Vec<f32>, Vec<f32>) {
    let dst_px = (dst_w as usize).saturating_mul(dst_h as usize);
    let mut warped = vec![0.0f32; dst_px.saturating_mul(channels)];
    let mut weights = vec![0.0f32; dst_px];

    let roi_expected = (roi_w as usize)
        .saturating_mul(roi_h as usize)
        .saturating_mul(channels);
    if dst_px == 0 || channels == 0 || roi_w == 0 || roi_h == 0 || roi_probs.len() != roi_expected {
        return (warped, weights);
    }
    let Some(analysis_to_crop) = invert_affine2(crop_to_analysis) else {
        return (warped, weights);
    };

    let inv_dst_x = 1.0 / dst_w as f32;
    let inv_dst_y = 1.0 / dst_h as f32;
    let roi_scale_x = 2.0 / roi_w as f32;
    let roi_scale_y = 2.0 / roi_h as f32;

    for my in 0..dst_h {
        let ny = (my as f32 + 0.5) * inv_dst_y;
        for mx in 0..dst_w {
            let nx = (mx as f32 + 0.5) * inv_dst_x;
            let uv = analysis_to_crop.apply(PointN { x: nx, y: ny });
            let rx = (uv.x * roi_scale_x - 1.0).abs();
            let ry = (uv.y * roi_scale_y - 1.0).abs();
            let w = roi_weight(rx.max(ry));
            if w <= 0.0 {
                continue;
            }
            let idx = (my * dst_w + mx) as usize;
            weights[idx] = w;
            let base = idx * channels;
            sample_bilinear_interleaved(
                roi_probs,
                roi_w,
                roi_h,
                channels,
                uv.x - 0.5,
                uv.y - 0.5,
                &mut warped[base..base + channels],
            );
        }
    }
    (warped, weights)
}

/// Đầu vào một ROI mặt đã suy luận, dùng cho hợp nhất streaming (không cấp phát đệm toàn khung
/// cho từng ROI). Cố ý không có `Debug` (REQ-M04-18).
pub struct RoiWarpInput<'a> {
    pub probs: &'a [f32],
    pub size: u32,
    pub crop_to_analysis: Affine2,
}

struct PreparedRoi<'a> {
    probs: &'a [f32],
    size: u32,
    inv_half_size: f32,
    analysis_to_crop: Affine2,
    min_x: u32,
    max_x: u32,
    min_y: u32,
    max_y: u32,
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // tọa độ hộp bao đã kẹp trong [0, dst_w-1] × [0, dst_h-1]
fn prepare_roi<'a>(
    input: &RoiWarpInput<'a>,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
) -> Option<PreparedRoi<'a>> {
    if input.size == 0 || dst_w == 0 || dst_h == 0 {
        return None;
    }
    let expected = (input.size as usize)
        .checked_mul(input.size as usize)?
        .checked_mul(channels)?;
    if input.probs.len() != expected {
        return None;
    }
    let analysis_to_crop = invert_affine2(&input.crop_to_analysis)?;

    let s = input.size as f32;
    let corners = [
        PointN { x: 0.0, y: 0.0 },
        PointN { x: s, y: 0.0 },
        PointN { x: 0.0, y: s },
        PointN { x: s, y: s },
    ];
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for corner in corners {
        let p = input.crop_to_analysis.apply(corner);
        let px = p.x * dst_w as f32;
        let py = p.y * dst_h as f32;
        x0 = x0.min(px);
        y0 = y0.min(py);
        x1 = x1.max(px);
        y1 = y1.max(py);
    }
    if x1 < 0.0 || y1 < 0.0 || x0 >= dst_w as f32 || y0 >= dst_h as f32 {
        return None;
    }
    let min_x = x0.floor().max(0.0) as u32;
    let min_y = y0.floor().max(0.0) as u32;
    let max_x = (x1.ceil().max(0.0) as u32).min(dst_w - 1);
    let max_y = (y1.ceil().max(0.0) as u32).min(dst_h - 1);
    Some(PreparedRoi {
        probs: input.probs,
        size: input.size,
        inv_half_size: 2.0 / s,
        analysis_to_crop,
        min_x,
        max_x,
        min_y,
        max_y,
    })
}

/// Hợp nhất lượt toàn ảnh và danh sách ROI trực tiếp sang `channels` plane (`Vec<Vec<f32>>`, mỗi
/// plane dài `dst_w * dst_h`) mà không tạo bộ đệm toàn khung cho từng ROI. Kiểm tra `cancel` mỗi
/// hàng để đảm bảo hủy nhanh.
///
/// # Errors
/// [`ParseError::Cancelled`] khi `cancel` được kích hoạt.
#[allow(clippy::too_many_arguments, clippy::cast_precision_loss)] // kích thước lưới ≤ 8192
pub fn fuse_probs_streaming_planar(
    global: &[f32],
    global_w: u32,
    global_h: u32,
    rois: &[RoiWarpInput<'_>],
    dst_w: u32,
    dst_h: u32,
    w_g: f32,
    channels: usize,
    cancel: &CancellationToken,
) -> Result<Vec<Vec<f32>>, ParseError> {
    if cancel.is_cancelled() {
        return Err(ParseError::Cancelled);
    }
    let dst_px = (dst_w as usize).saturating_mul(dst_h as usize);
    let global_expected = (global_w as usize)
        .saturating_mul(global_h as usize)
        .saturating_mul(channels);
    if dst_px == 0
        || channels == 0
        || global_w == 0
        || global_h == 0
        || global.len() != global_expected
    {
        return Ok(vec![vec![0.0; dst_px]; channels]);
    }

    let prepared: Vec<PreparedRoi<'_>> = rois
        .iter()
        .filter_map(|r| prepare_roi(r, dst_w, dst_h, channels))
        .collect();

    let w_g_eff = if w_g.is_finite() && w_g > 0.0 {
        f64::from(w_g)
    } else {
        0.0
    };
    let gw = global_w as f32;
    let gh = global_h as f32;
    let dw = dst_w as f32;
    let dh = dst_h as f32;
    let inv_dst_x = 1.0 / dw;
    let inv_dst_y = 1.0 / dh;

    let mut planes: Vec<Vec<f32>> = (0..channels).map(|_| vec![0.0f32; dst_px]).collect();
    let mut g_sample = vec![0.0f32; channels];
    let mut r_sample = vec![0.0f32; channels];
    let mut acc = vec![0.0f64; channels];
    let mut norm_out = vec![0.0f32; channels];

    for my in 0..dst_h {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        let ny = (my as f32 + 0.5) * inv_dst_y;
        let gsy = (my as f32 + 0.5) * gh / dh - 0.5;

        for mx in 0..dst_w {
            let nx = (mx as f32 + 0.5) * inv_dst_x;
            let gsx = (mx as f32 + 0.5) * gw / dw - 0.5;
            sample_bilinear_interleaved(
                global,
                global_w,
                global_h,
                channels,
                gsx,
                gsy,
                &mut g_sample,
            );

            let mut w_sum = w_g_eff;
            for ch in 0..channels {
                acc[ch] = w_g_eff * sanitize_prob(g_sample[ch]);
            }

            for roi in &prepared {
                if mx < roi.min_x || mx > roi.max_x || my < roi.min_y || my > roi.max_y {
                    continue;
                }
                let uv = roi.analysis_to_crop.apply(PointN { x: nx, y: ny });
                let rx = (uv.x * roi.inv_half_size - 1.0).abs();
                let ry = (uv.y * roi.inv_half_size - 1.0).abs();
                let w_raw = roi_weight(rx.max(ry));
                if w_raw <= 0.0 {
                    continue;
                }
                sample_bilinear_interleaved(
                    roi.probs,
                    roi.size,
                    roi.size,
                    channels,
                    uv.x - 0.5,
                    uv.y - 0.5,
                    &mut r_sample,
                );
                let w = f64::from(w_raw);
                w_sum += w;
                for ch in 0..channels {
                    acc[ch] += w * sanitize_prob(r_sample[ch]);
                }
            }

            if w_sum > 0.0 {
                let recip_weight = 1.0 / w_sum;
                for val in &mut acc {
                    *val *= recip_weight;
                }
            }
            normalize_pixel(&mut acc, &g_sample, &mut norm_out);

            let idx = (my * dst_w + mx) as usize;
            for ch in 0..channels {
                planes[ch][idx] = norm_out[ch];
            }
        }
    }

    Ok(planes)
}
