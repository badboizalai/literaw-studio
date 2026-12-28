//! SPEC-M05 T-M05-04 — `classic_focus_saliency` theo contracts/sky-classic.md §1, §3–4.

use std::cmp::Reverse;

use literaw_ai::{
    face::AnalysisImage,
    parsing::{MaskPlane, MaskSource, ParseError, mask_dimensions, upsample_prob_bilinear},
    runtime::AiError,
};
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;

use super::{check_cancel, components};
use crate::{
    analysis::parsing::{alpha_to_u8, global_to_analysis, srgb8_to_oklab},
    graph::ANALYSIS_LONG_EDGE,
    mask::{
        feather::blur,
        refine::{joint_bilateral_multi, joint_bilateral_quarter},
    },
    ops::pyramid::Plane,
};

/// Tạo plane gợi ý R8 trong khung O từ ảnh A01 sRGB8.
/// Độ tin cậy là độ tách Otsu, chặn ở 0,6.
///
/// # Errors
/// Trả lỗi hủy hoặc lỗi kích thước A01/mask không hợp lệ.
#[allow(clippy::cast_precision_loss)] // Cạnh ảnh analysis ≤ 2048.
pub fn classic_focus_saliency(
    image: &AnalysisImage,
    cancel: &CancellationToken,
) -> Result<MaskPlane, ParseError> {
    check_cancel(cancel)?;
    let (w, h) = (image.w as usize, image.h as usize);
    let (mask_w, mask_h) = mask_dimensions(&image.space, 4096);
    if w == 0
        || h == 0
        || image.w.max(image.h) > ANALYSIS_LONG_EDGE
        || mask_w == 0
        || mask_h == 0
        || image.rgb8.len() != w * h * 3
    {
        return Err(AiError::Runtime("invalid saliency image dimensions".into()).into());
    }

    let guide: Vec<_> = image
        .rgb8
        .par_chunks_exact(3)
        .map(|rgb| srgb8_to_oklab([rgb[0], rgb[1], rgb[2]]))
        .collect();
    let (half_w, half_h) = (image.w.div_ceil(2), image.h.div_ceil(2));
    let half = downsample(&guide, w, h);
    let scores = scores(&half, half_w as usize, half_h as usize, cancel)?;
    let (selected, confidence) = select_region(&scores, half_w as usize, half_h as usize, cancel)?;

    let data = if confidence > 0.0 {
        let mut alpha = upsample_prob_bilinear(&selected, half_w, half_h, image.w, image.h);
        // Tinh biên ở lưới guide A01, với σ tương ứng theo độ phân giải lưới.
        let sigma = 12.0 * image.w.max(image.h) as f32 / ANALYSIS_LONG_EDGE as f32;
        if sigma >= 4.0 {
            joint_bilateral_quarter(&mut [(&mut alpha, 2.0 * sigma)], &guide, image.w, image.h);
        } else {
            joint_bilateral_multi(&mut [&mut alpha], &guide, image.w, image.h, sigma);
        }
        check_cancel(cancel)?;
        drop(guide);
        if (mask_w, mask_h) != (image.w, image.h) {
            alpha = upsample_prob_bilinear(&alpha, image.w, image.h, mask_w, mask_h);
        }
        alpha.into_iter().map(alpha_to_u8).collect::<Vec<_>>()
    } else {
        vec![0; mask_w as usize * mask_h as usize]
    };

    check_cancel(cancel)?;
    Ok(MaskPlane::new(
        mask_w,
        mask_h,
        global_to_analysis(mask_w, mask_h),
        data.into(),
        confidence,
        MaskSource::Classic,
    ))
}

fn downsample(guide: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
    let half_w = w.div_ceil(2);
    let mut half = vec![[0.0; 3]; half_w * h.div_ceil(2)];
    half.par_chunks_mut(half_w)
        .enumerate()
        .for_each(|(y, row)| {
            let top = 2 * y * w;
            let bottom = (2 * y + 1).min(h - 1) * w;
            for (x, lab) in row.iter_mut().enumerate() {
                let left = 2 * x;
                let right = (left + 1).min(w - 1);
                *lab = std::array::from_fn(|c| {
                    0.25 * (guide[top + left][c]
                        + guide[top + right][c]
                        + guide[bottom + left][c]
                        + guide[bottom + right][c])
                });
            }
        });
    half
}

#[allow(clippy::cast_precision_loss)] // Lưới ≤ 1024².
fn scores(
    lab: &[[f32; 3]],
    w: usize,
    h: usize,
    cancel: &CancellationToken,
) -> Result<Vec<f32>, ParseError> {
    let lightness = Plane {
        w,
        h,
        data: lab.iter().map(|p| p[0]).collect(),
    };
    let mut noise = laplacian(&lightness);
    // Median bằng 0 vẫn có thể xảy ra khi nền mịn nhưng có chủ thể sắc nét.
    let sigma_n = (1.4826 * median(&mut noise)).max(f32::EPSILON);
    drop(noise);
    let mut focus = vec![0.0f32; lab.len()];
    for sigma in [1.0, 2.0, 4.0] {
        check_cancel(cancel)?;
        let blurred = blur(&lightness, sigma);
        for (energy, response) in focus.iter_mut().zip(laplacian(&blurred)) {
            *energy = (*energy).max(response / sigma_n);
        }
    }
    let mut focus = box_average(&focus, w, h);
    let focus_p99 = p99(&focus);
    let background = border_color(lab, w, h);
    let contrast: Vec<_> = lab
        .par_chunks(w)
        .flat_map_iter(|row| {
            row.iter().map(|p| {
                ((p[0] - background[0]).powi(2)
                    + (p[1] - background[1]).powi(2)
                    + (p[2] - background[2]).powi(2))
                .sqrt()
            })
        })
        .collect();
    let contrast_p99 = p99(&contrast);
    let focus_scale = if focus_p99 > 0.0 {
        focus_p99.recip()
    } else {
        0.0
    };
    let contrast_scale = if contrast_p99 > 0.0 {
        contrast_p99.recip()
    } else {
        0.0
    };

    focus
        .par_chunks_mut(w)
        .zip(contrast.par_chunks(w))
        .enumerate()
        .for_each(|(y, (row, colors))| {
            let dy = (y as f32 + 0.5) / h as f32 - 0.5;
            for (x, (score, &distance)) in row.iter_mut().zip(colors).enumerate() {
                let dx = (x as f32 + 0.5) / w as f32 - 0.5;
                let center = (-8.0 * (dx * dx + dy * dy)).exp();
                *score = 0.5 * (*score * focus_scale).min(1.0)
                    + 0.3 * distance * contrast_scale
                    + 0.2 * center;
            }
        });
    check_cancel(cancel)?;
    Ok(focus)
}

fn laplacian(lightness: &Plane) -> Vec<f32> {
    let (w, h) = (lightness.w, lightness.h);
    let mut out = vec![0.0; lightness.data.len()];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let up = y.saturating_sub(1);
        let down = (y + 1).min(h - 1);
        for (x, energy) in row.iter_mut().enumerate() {
            let center = lightness.at(x, y);
            *energy = ((lightness.at(x.saturating_sub(1), y) - center)
                + (lightness.at((x + 1).min(w - 1), y) - center)
                + (lightness.at(x, up) - center)
                + (lightness.at(x, down) - center))
                .abs();
        }
    });
    out
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // Tổng f64 theo hàng; đầu ra f32.
fn box_average(data: &[f32], w: usize, h: usize) -> Vec<f32> {
    let stride = w + 1;
    let mut sums = vec![0.0f64; stride * (h + 1)];
    for (y, row) in data.chunks_exact(w).enumerate() {
        let mut sum = 0.0;
        for (x, &value) in row.iter().enumerate() {
            sum += f64::from(value);
            sums[(y + 1) * stride + x + 1] = sum + sums[y * stride + x + 1];
        }
    }
    let mut out = vec![0.0; data.len()];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let (top, bottom) = (y.saturating_sub(7), (y + 8).min(h));
        for (x, value) in row.iter_mut().enumerate() {
            let (left, right) = (x.saturating_sub(7), (x + 8).min(w));
            let sum = (sums[bottom * stride + right] - sums[bottom * stride + left])
                - (sums[top * stride + right] - sums[top * stride + left]);
            *value = (sum / ((right - left) * (bottom - top)) as f64) as f32;
        }
    });
    out
}

fn border_color(lab: &[[f32; 3]], w: usize, h: usize) -> [f32; 3] {
    let (dx, dy) = (w.div_ceil(20), h.div_ceil(20));
    let mut samples = [Vec::new(), Vec::new(), Vec::new()];
    for (y, row) in lab.chunks_exact(w).enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            if x < dx || x >= w - dx || y < dy || y >= h - dy {
                for (channel, &value) in samples.iter_mut().zip(pixel) {
                    channel.push(value);
                }
            }
        }
    }
    samples.each_mut().map(|channel| median(channel))
}

fn median(data: &mut [f32]) -> f32 {
    let even = data.len().is_multiple_of(2);
    let (below, &mut middle, _) = data.select_nth_unstable_by(data.len() / 2, f32::total_cmp);
    if even {
        middle.midpoint(below.iter().copied().fold(f32::NEG_INFINITY, f32::max))
    } else {
        middle
    }
}

fn p99(data: &[f32]) -> f32 {
    let mut samples = data.to_vec();
    let rank = (99 * samples.len()).div_ceil(100) - 1;
    *samples.select_nth_unstable_by(rank, f32::total_cmp).1
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn select_region(
    scores: &[f32],
    w: usize,
    h: usize,
    cancel: &CancellationToken,
) -> Result<(Vec<f32>, f32), ParseError> {
    let max = scores.iter().copied().fold(0.0, f32::max);
    let mut histogram = [0u32; 256];
    let bins: Vec<_> = scores
        .iter()
        .map(|&score| {
            let bin = (255.0 * (score / max)).round() as u8;
            histogram[usize::from(bin)] += 1;
            bin
        })
        .collect();
    let (threshold, confidence) = otsu(&histogram);
    if confidence <= 0.0 {
        return Ok((vec![0.0; scores.len()], 0.0));
    }

    let foreground: Vec<_> = bins.into_iter().map(|bin| bin > threshold).collect();
    let (labels, areas) = components(&foreground, w, true, cancel)?;
    let mut centers = vec![[0u64; 2]; areas.len()];
    for (i, &label) in labels.iter().enumerate() {
        centers[label][0] += (2 * (i % w) + 1) as u64;
        centers[label][1] += (2 * (i / w) + 1) as u64;
    }
    let main = (1..areas.len())
        .filter(|&label| {
            let [sum_x, sum_y] = centers[label];
            let area = areas[label] as u64;
            // Tâm pixel, chuẩn hóa, nằm trong [10%, 90%] theo cả hai trục.
            (2 * w as u64 * area..=18 * w as u64 * area).contains(&(10 * sum_x))
                && (2 * h as u64 * area..=18 * h as u64 * area).contains(&(10 * sum_y))
        })
        .max_by_key(|&label| (areas[label], Reverse(label)));
    let Some(main) = main else {
        return Ok((vec![0.0; scores.len()], 0.0));
    };

    let region = fill_holes(&labels, main, areas[main], w, cancel)?;
    Ok((region, confidence))
}

fn fill_holes(
    labels: &[usize],
    main: usize,
    area: usize,
    w: usize,
    cancel: &CancellationToken,
) -> Result<Vec<f32>, ParseError> {
    let background: Vec<_> = labels.iter().map(|&label| label != main).collect();
    // Nền dùng liên thông 4 hướng, đối ngẫu với tiền cảnh 8 hướng.
    let (holes, sizes) = components(&background, w, false, cancel)?;
    let mut fill: Vec<_> = sizes.iter().map(|size| 50 * size < area).collect();
    let len = labels.len();
    for (i, &hole) in holes.iter().enumerate() {
        let x = i % w;
        if i < w || i >= len - w || x == 0 || x == w - 1 {
            fill[hole] = false;
        }
    }
    Ok(holes
        .into_iter()
        .map(|hole| f32::from(hole == 0 || fill[hole]))
        .collect())
}

#[allow(clippy::cast_possible_truncation)] // 256 bins; confidence bị chặn ở 0,6.
fn otsu(histogram: &[u32; 256]) -> (u8, f32) {
    let stats = histogram.iter().zip(0u8..=255);
    let total = f64::from(histogram.iter().sum::<u32>());
    let sum: f64 = stats
        .clone()
        .map(|(&n, i)| f64::from(n) * f64::from(i))
        .sum();
    let mean = sum / total;
    let variance: f64 = stats
        .clone()
        .map(|(&n, i)| f64::from(n) * (f64::from(i) - mean).powi(2))
        .sum();

    let (mut count, mut first_sum) = (0.0, 0.0);
    let (mut threshold, mut best) = (0, 0.0);
    for (&n, bin) in stats {
        count += f64::from(n);
        first_sum += f64::from(n) * f64::from(bin);
        if count > 0.0 && count < total {
            let between = (first_sum - count * mean).powi(2) * total / (count * (total - count));
            if between > best {
                (threshold, best) = (bin, between);
            }
        }
    }
    let confidence = if variance > 0.0 {
        (best / variance).min(0.6) as f32
    } else {
        0.0
    };
    (threshold, confidence)
}
