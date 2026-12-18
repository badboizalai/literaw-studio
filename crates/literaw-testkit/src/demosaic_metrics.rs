//! Demosaic quality metrics (SPEC-P03 plan §7). Images are row-major.

// Sizes are tiny, so index/size to float casts are exact.
#![allow(clippy::cast_precision_loss, clippy::many_single_char_names)]

use std::f64::consts::TAU;

/// CPSNR in dB over RGB in [0,1], ignoring `border` pixels on every side.
///
/// # Panics
/// On size mismatch, or if the border leaves no pixel.
#[must_use]
pub fn cpsnr(gt: &[[f32; 3]], out: &[[f32; 3]], w: usize, h: usize, border: usize) -> f64 {
    assert!(gt.len() == w * h && out.len() == w * h);
    assert!(w > 2 * border && h > 2 * border);
    let mut sum = 0.0;
    for y in border..h - border {
        for i in y * w + border..y * w + w - border {
            for c in 0..3 {
                sum += f64::from(gt[i][c] - out[i][c]).powi(2);
            }
        }
    }
    let samples = (w - 2 * border) * (h - 2 * border) * 3;
    // MSE 0 gives +inf.
    10.0 * (samples as f64 / sum).log10()
}

/// Mean |a*| + |b*| over the masked pixels of a CIELAB image; 0 for an empty mask.
///
/// # Panics
/// If `lab` and `mask` differ in length.
#[must_use]
pub fn false_color(lab: &[[f32; 3]], mask: &[bool]) -> f64 {
    assert_eq!(lab.len(), mask.len());
    let (mut sum, mut n) = (0.0, 0u32);
    for (p, _) in lab.iter().zip(mask).filter(|(_, m)| **m) {
        sum += f64::from(p[1].abs()) + f64::from(p[2].abs());
        n += 1;
    }
    if n == 0 { 0.0 } else { sum / f64::from(n) }
}

/// Share of edge pixels whose R−G alternates with a 2 px period.
///
/// A pixel is a zipper if, horizontally or vertically, the four steps of R−G across
/// `p−2 ..= p+2` flip sign each time and all exceed 0.02. Edge pixels closer than 2 px
/// to the image border are not counted.
///
/// # Panics
/// On size mismatch.
#[must_use]
pub fn zipper(rgb: &[[f32; 3]], w: usize, h: usize, edge_mask: &[bool]) -> f64 {
    assert!(rgb.len() == w * h && edge_mask.len() == w * h);
    let alternates = |i: usize, stride: usize| {
        let c = |k: usize| {
            let p = rgb[i + k * stride - 2 * stride];
            p[0] - p[1]
        };
        let d: [f32; 4] = std::array::from_fn(|k| c(k + 1) - c(k));
        d.iter().all(|v| v.abs() > 0.02) && d.windows(2).all(|p| p[0] * p[1] < 0.0)
    };
    let (mut hit, mut n) = (0u32, 0u32);
    for y in 2..h.saturating_sub(2) {
        for x in 2..w.saturating_sub(2) {
            let i = y * w + x;
            if edge_mask[i] {
                n += 1;
                hit += u32::from(alternates(i, 1) || alternates(i, w));
            }
        }
    }
    if n == 0 {
        0.0
    } else {
        f64::from(hit) / f64::from(n)
    }
}

/// Spectral energy at 1/6 and 1/3 cyc/px relative to the neighbouring rings.
///
/// `g` is a flat region (green channel); its top-left square of side ≤ 256 is analysed.
/// For each frequency the mean power of a thin radial ring is divided by the mean power
/// of the rings just inside and outside it, and the worse of the two is returned.
/// White noise gives ≈ 1, a perfectly flat region 0.
///
/// # Panics
/// On size mismatch, or if the region is smaller than 32 × 32.
#[must_use]
pub fn maze_ratio(g: &[f32], w: usize, h: usize) -> f64 {
    assert_eq!(g.len(), w * h);
    let n = w.min(h).min(256);
    assert!(n >= 32, "region too small for a spectrum");
    let pixels = || (0..n).flat_map(|y| &g[y * w..y * w + n]);
    let mean = pixels().map(|&v| f64::from(v)).sum::<f64>() / (n * n) as f64;
    let data: Vec<(f64, f64)> = pixels().map(|&v| (f64::from(v) - mean, 0.0)).collect();
    // Rows, then columns (transposed output, which the radial rings do not care about).
    let spectrum = dft_columns(&dft_columns(&data, n), n);

    // (ring power, ring bins, noise power, noise bins) per target frequency.
    let mut acc = [(0.0, 0u32, 0.0, 0u32); 2];
    let signed = |k: usize| {
        if k <= n / 2 {
            k as f64
        } else {
            k as f64 - n as f64
        }
    };
    for (i, (re, im)) in spectrum.iter().enumerate() {
        let radius = signed(i % n).hypot(signed(i / n));
        let power = re * re + im * im;
        for (a, f) in acc.iter_mut().zip([1.0 / 6.0, 1.0 / 3.0]) {
            let off = (radius - f * n as f64).abs();
            if off <= 1.0 {
                a.0 += power;
                a.1 += 1;
            } else if off > 2.0 && off <= n as f64 / 24.0 + 2.0 {
                a.2 += power;
                a.3 += 1;
            }
        }
    }
    acc.iter()
        .map(|&(s, sn, e, en)| {
            if s == 0.0 {
                0.0
            } else {
                (s / f64::from(sn)) / (e / f64::from(en))
            }
        })
        .fold(0.0, f64::max)
}

/// Naive DFT of every column of an `n × n` image, returned transposed.
/// shortcut: O(n³), fine for n ≤ 256 in tests; use an FFT if regions grow.
fn dft_columns(data: &[(f64, f64)], n: usize) -> Vec<(f64, f64)> {
    let twiddle: Vec<(f64, f64)> = (0..n)
        .map(|k| {
            let (sin, cos) = (-TAU * k as f64 / n as f64).sin_cos();
            (cos, sin)
        })
        .collect();
    let mut out = Vec::with_capacity(n * n);
    for x in 0..n {
        for k in 0..n {
            let (mut re, mut im) = (0.0, 0.0);
            for y in 0..n {
                let (a, b) = data[y * n + x];
                let (c, s) = twiddle[k * y % n];
                re += a * c - b * s;
                im += a * s + b * c;
            }
            out.push((re, im));
        }
    }
    out
}
