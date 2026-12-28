//! CPU reference for the R01 face-scaled bands and canonical masked ROI.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use super::gauss::{fine_gaussian, normalized_gaussian};

/// Pore texture, fine blotches, medium blotches, and coarse shape in Oklab L.
#[derive(Debug)]
pub struct SkinBands {
    pub p: Vec<f32>,
    pub t: Vec<f32>,
    pub m: Vec<f32>,
    pub c: Vec<f32>,
}

/// Decompose a luminance plane at its current scale. Pass an effective
/// `fs_radius` of 1 outside Frequency Separation mode.
///
/// # Panics
/// Panics if the planes have incorrect lengths or the effective radii are invalid.
#[must_use]
pub fn decompose(
    luminance: &[f32],
    support: &[f32],
    width: u32,
    height: u32,
    face_width: f32,
    fs_radius: f32,
) -> SkinBands {
    let fine = || fine_gaussian(luminance, support, width, height, 0.006 * face_width);
    let middle = || {
        normalized_gaussian(
            luminance,
            support,
            width,
            height,
            0.016 * face_width * fs_radius,
        )
    };
    let coarse = || normalized_gaussian(luminance, support, width, height, 0.08 * face_width);
    let (mut t, mut m, c);
    if luminance.len() >= 256 * 256 {
        // The three blurs share inputs only. Run them concurrently for large ROIs.
        let (mut b0, mut b1) = (Vec::new(), Vec::new());
        c = std::thread::scope(|scope| {
            scope.spawn(|| b0 = fine());
            scope.spawn(|| b1 = middle());
            coarse()
        });
        (t, m) = (b0, b1);
    } else {
        (t, m, c) = (fine(), middle(), coarse());
    }

    let p = luminance.iter().zip(&t).map(|(&l, &b0)| l - b0).collect();
    for (b0, b1) in t.iter_mut().zip(&m) {
        *b0 -= b1;
    }
    for (b1, b2) in m.iter_mut().zip(&c) {
        *b1 -= b2;
    }
    SkinBands { p, t, m, c }
}

/// Support-weighted luminance and support on a canonical face grid.
#[derive(Debug)]
pub struct FaceRoi {
    pub x: u32,
    pub y: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub width: u32,
    pub height: u32,
    /// Canonical pixels per source pixel, identical along both axes.
    pub scale: f64,
    pub face_width: f32,
    pub luminance: Vec<f32>,
    pub support: Vec<f32>,
}

/// Crop to the support bounding box plus a 3σ_C margin and downsample so the
/// long edge is at most 1024 px. Returns `None` for empty support.
///
/// # Panics
/// Panics if the planes have incorrect lengths or face width is invalid.
#[must_use]
pub fn prepare_roi(
    luminance: &[f32],
    support: &[f32],
    width: u32,
    height: u32,
    face_width: f32,
) -> Option<FaceRoi> {
    assert_eq!(luminance.len(), width as usize * height as usize);
    assert_eq!(support.len(), luminance.len());
    assert!(face_width.is_finite() && face_width >= 0.0);
    let (mut x, mut y, mut right, mut bottom) = (width, height, 0, 0);
    for (row, weights) in support.chunks_exact((width as usize).max(1)).enumerate() {
        let has_support = |&s: &f32| s > 0.0;
        if let Some(first) = weights.iter().position(has_support) {
            let trailing = weights.iter().rev().position(has_support).unwrap_or(0);
            x = x.min(first as u32);
            y = y.min(row as u32);
            right = right.max(width - trailing as u32);
            bottom = row as u32 + 1;
        }
    }
    if right == 0 {
        return None;
    }
    let margin = (0.24 * f64::from(face_width)).ceil() as u32;
    x = x.saturating_sub(margin);
    y = y.saturating_sub(margin);
    let source_width = right.saturating_add(margin).min(width) - x;
    let source_height = bottom.saturating_add(margin).min(height) - y;
    let longest = source_width.max(source_height);
    let target = longest.min(1024);
    let scale = f64::from(target) / f64::from(longest);
    let scale_len = |n| (u64::from(n) * u64::from(target)).div_ceil(u64::from(longest)) as u32;
    let (w, h) = (scale_len(source_width), scale_len(source_height));
    let mut roi = FaceRoi {
        x,
        y,
        source_width,
        source_height,
        width: w,
        height: h,
        scale,
        face_width: (f64::from(face_width) * scale) as f32,
        luminance: Vec::with_capacity(w as usize * h as usize),
        support: Vec::with_capacity(w as usize * h as usize),
    };

    if longest <= 1024 {
        for row in y..y + h {
            let start = row as usize * width as usize + x as usize;
            roi.luminance
                .extend_from_slice(&luminance[start..start + w as usize]);
            roi.support
                .extend_from_slice(&support[start..start + w as usize]);
        }
        return Some(roi);
    }

    // Box integrate the premultiplied signal and support with the same weights.
    // The last destination pixel can have a partial footprint at the crop edge.
    for row in 0..h {
        let top = f64::from(row) / scale;
        let bottom = (f64::from(row + 1) / scale).min(f64::from(source_height));
        for col in 0..w {
            let left = f64::from(col) / scale;
            let right = (f64::from(col + 1) / scale).min(f64::from(source_width));
            let (mut num, mut den) = (0.0, 0.0);
            for sy in top as u32..bottom.ceil() as u32 {
                let dy = bottom.min(f64::from(sy + 1)) - top.max(f64::from(sy));
                for sx in left as u32..right.ceil() as u32 {
                    let index = (sy + y) as usize * width as usize + (sx + x) as usize;
                    if support[index] > 0.0 {
                        let dx = right.min(f64::from(sx + 1)) - left.max(f64::from(sx));
                        let weight = dx * dy * f64::from(support[index]);
                        num += weight * f64::from(luminance[index]);
                        den += weight;
                    }
                }
            }
            roi.luminance
                .push(if den > 0.0 { (num / den) as f32 } else { 0.0 });
            roi.support.push((den * scale * scale) as f32);
        }
    }
    Some(roi)
}
